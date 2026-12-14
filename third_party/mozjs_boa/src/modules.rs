/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): ES modules, on Boa's module records and Servo's load hook.
//!
//! A module record is an object of [`MODULE_CLASS`] standing for a Boa
//! `Module`; its `JSScript*` is a [`ScriptCell`] holding the module's private
//! value. Boa asks its [`Loader`] for each imported module; the loader calls
//! Servo's `ModuleLoadHook` and waits for Servo's `FinishLoading*` to fill the
//! slot named by the payload. A static import's payload is a plain object and
//! carries the graph's `hostDefined`; a dynamic import's is a promise, which is
//! how Servo tells them apart.
//!
//! Boa runs module loading as async jobs whose futures borrow the context, so
//! they are polled through a `'static` view of it, and only when no Boa frame
//! is live: from a microtask the executor queues, and when Servo finishes a
//! load.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context as TaskContext, Poll, Waker};

use boa_engine::builtins::promise::PromiseState;
use boa_engine::job::NativeAsyncJob;
use boa_engine::module::{ModuleLoader, ModuleRequest, Referrer};
use boa_engine::object::builtins::JsPromise;
use boa_engine::{js_string, Context, JsError, JsObject, JsResult, JsString, JsValue, Module, Source};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::{ObjectValue, UndefinedValue};

use crate::exc::{ok, take, throw};
use crate::realm::current_raw;
use crate::rt::cx;
use crate::script::ScriptCell;
use crate::val::{class, from_raw, obj, obj_ptr, obj_ptr_with, str_ptr};

pub static MODULE_CLASS: root::JSClass = class(c"Module");
pub static REQUEST_CLASS: root::JSClass = class(c"ModuleRequest");

type Slot = Rc<RefCell<Option<JsResult<Module>>>>;
type Task = Pin<Box<dyn Future<Output = JsResult<JsValue>>>>;

struct Record {
    module: Module,
    script: *mut root::JSScript,
}

struct Pending {
    slot: Slot,
    host_defined: Option<root::JS::Value>,
}

thread_local! {
    static RECORDS: RefCell<HashMap<usize, Record>> = RefCell::default();
    static BY_MODULE: RefCell<HashMap<Module, *mut root::JSObject>> = RefCell::default();
    static REQUESTS: RefCell<HashMap<usize, ModuleRequest>> = RefCell::default();
    static PENDING: RefCell<HashMap<usize, Pending>> = RefCell::default();
    /// The `hostDefined` of the static load each module is part of.
    static HOST_DEFINED: RefCell<HashMap<Module, root::JS::Value>> = RefCell::default();
    static LOAD_HOOK: Cell<root::JS::ModuleLoadHook> = const { Cell::new(None) };
    static META_HOOK: Cell<root::JS::ModuleMetadataHook> = const { Cell::new(None) };
    static JOBS: RefCell<Vec<NativeAsyncJob>> = RefCell::default();
    static TASKS: RefCell<Vec<Task>> = RefCell::default();
    static POLLING: Cell<bool> = const { Cell::new(false) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    static CONTEXT: OnceCell<&'static RefCell<&'static mut Context>> = const { OnceCell::new() };
}

/// The context as Boa's async jobs take it. The `Cx` is never freed, and the
/// view is only borrowed while polling, when nothing else uses the context.
fn context() -> &'static RefCell<&'static mut Context> {
    CONTEXT.with(|c| {
        *c.get_or_init(|| {
            let boa: &'static mut Context = unsafe { &mut *(&raw mut cx().boa) };
            Box::leak(Box::new(RefCell::new(boa)))
        })
    })
}

/// Queues one of Boa's async jobs, and a microtask to start it.
pub fn spawn(job: NativeAsyncJob) {
    JOBS.with_borrow_mut(|j| j.push(job));
    crate::jobs::enqueue_fn(Box::new(|_| {
        poll();
        Ok(JsValue::undefined())
    }));
}

/// Starts queued async jobs and polls every unfinished one until none moves.
pub fn poll() {
    if POLLING.replace(true) {
        AGAIN.set(true);
        return;
    }
    let mut task_cx = TaskContext::from_waker(Waker::noop());
    loop {
        AGAIN.set(false);
        for job in JOBS.with_borrow_mut(std::mem::take) {
            TASKS.with_borrow_mut(|t| t.push(Box::pin(job.call(context()))));
        }
        let mut tasks = TASKS.with_borrow_mut(std::mem::take);
        // An error settles the job's own promise; there is nothing to report here.
        tasks.retain_mut(|t| t.as_mut().poll(&mut task_cx).is_pending());
        TASKS.with_borrow_mut(|t| t.extend(tasks));
        if !AGAIN.get() && JOBS.with_borrow(Vec::is_empty) {
            break;
        }
    }
    POLLING.set(false);
}

struct Waiting(Slot);

impl Future for Waiting {
    type Output = JsResult<Module>;

    fn poll(self: Pin<&mut Self>, _cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        match self.0.borrow_mut().take() {
            Some(r) => Poll::Ready(r),
            None => Poll::Pending,
        }
    }
}

fn record(module: Module) -> *mut root::JSObject {
    if let Some(p) = BY_MODULE.with_borrow(|m| m.get(&module).copied()) {
        return p;
    }
    let p = obj_ptr_with(&JsObject::with_null_proto(), &raw const MODULE_CLASS, current_raw());
    let script = ScriptCell::new(None, p);
    BY_MODULE.with_borrow_mut(|m| m.insert(module.clone(), p));
    RECORDS.with_borrow_mut(|r| r.insert(p as usize, Record { module, script }));
    p
}

fn module_of(p: *mut root::JSObject) -> Option<Module> {
    RECORDS.with_borrow(|r| r.get(&(p as usize)).map(|r| r.module.clone()))
}

fn script_of(p: *mut root::JSObject) -> *mut root::JSScript {
    RECORDS.with_borrow(|r| r.get(&(p as usize)).map_or(std::ptr::null_mut(), |r| r.script))
}

fn handle<T>(p: &T) -> root::JS::Handle<T> {
    root::JS::Handle { ptr: p, _phantom_0: std::marker::PhantomData }
}

pub struct Loader;

impl ModuleLoader for Loader {
    fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        _context: &RefCell<&mut Context>,
    ) -> impl Future<Output = JsResult<Module>> {
        let slot: Slot = Rc::default();
        if let Err(e) = start_load(&referrer, request, &slot) {
            *slot.borrow_mut() = Some(Err(e));
        }
        Waiting(slot)
    }

    fn init_import_meta(self: Rc<Self>, import_meta: &JsObject, module: &Module, _context: &mut Context) {
        let Some(hook) = META_HOOK.with(Cell::get) else { return };
        let (m, meta) = (record(module.clone()), obj_ptr(import_meta));
        let c = (cx() as *mut crate::rt::Cx).cast();
        unsafe { hook(c, handle(&m), handle(&meta)) };
    }
}

fn start_load(referrer: &Referrer, request: ModuleRequest, slot: &Slot) -> JsResult<()> {
    let Some(hook) = LOAD_HOOK.with(Cell::get) else {
        return Err(boa_engine::JsNativeError::typ().with_message("modules are not supported here").into());
    };
    let referrer_module = match referrer {
        Referrer::Module(m) => Some(m.clone()),
        _ => None,
    };
    let script = referrer_module.clone().map_or(std::ptr::null_mut(), |m| script_of(record(m)));
    let host_defined = referrer_module.and_then(|m| HOST_DEFINED.with_borrow(|h| h.get(&m).copied()));
    let payload = match host_defined {
        Some(_) => JsObject::with_null_proto(),
        None => JsPromise::new_pending(&mut cx().boa).0.into(),
    };
    let payload = obj_ptr(&payload);
    let req = obj_ptr_with(&JsObject::with_null_proto(), &raw const REQUEST_CLASS, current_raw());
    REQUESTS.with_borrow_mut(|r| r.insert(req as usize, request));
    PENDING.with_borrow_mut(|p| p.insert(payload as usize, Pending { slot: slot.clone(), host_defined }));
    let hd = host_defined.unwrap_or_else(UndefinedValue);
    let pv = ObjectValue(payload);
    let c = (cx() as *mut crate::rt::Cx).cast();
    let col = root::JS::ColumnNumberOneOrigin { _base: 1 };
    if unsafe { hook(c, handle(&script), handle(&req), handle(&hd), handle(&pv), 0, col) } {
        Ok(())
    } else {
        PENDING.with_borrow_mut(|p| p.remove(&(payload as usize)));
        Err(take())
    }
}

/// FinishLoadingImportedModule: fills the payload's slot and moves the loads on.
fn finish(payload: root::JS::Handle<root::JS::Value>, result: JsResult<Module>) -> bool {
    let p = unsafe { &*payload.ptr };
    if !p.is_object() {
        return true;
    }
    let Some(pending) = PENDING.with_borrow_mut(|m| m.remove(&(p.to_object() as usize))) else { return true };
    if let (Ok(m), Some(hd)) = (&result, pending.host_defined) {
        HOST_DEFINED.with_borrow_mut(|h| {
            h.entry(m.clone()).or_insert(hd);
        });
    }
    *pending.slot.borrow_mut() = Some(result);
    poll();
    true
}

#[unsafe(export_name = "_ZN2JS27FinishLoadingImportedModuleEP9JSContextNS_6HandleIP8JSScriptEENS2_IP8JSObjectEENS2_INS_5ValueEEES8_b")]
pub unsafe extern "C" fn FinishLoadingImportedModule(
    _cx: *mut root::JSContext,
    _referrer: root::JS::Handle<*mut root::JSScript>,
    _request: root::JS::Handle<*mut root::JSObject>,
    payload: root::JS::Handle<root::JS::Value>,
    result: root::JS::Handle<*mut root::JSObject>,
    _use_promise: bool,
) -> bool {
    let m = module_of(unsafe { *result.ptr });
    finish(payload, m.ok_or_else(|| boa_engine::JsNativeError::typ().with_message("not a module record").into()))
}

#[unsafe(export_name = "_ZN2JS34FinishLoadingDynamicImportedModuleEP9JSContextNS_6HandleIP8JSScriptEENS2_IP8JSObjectEENS2_INS_5ValueEEES8_")]
pub unsafe extern "C" fn FinishLoadingDynamicImportedModule(
    c: *mut root::JSContext,
    referrer: root::JS::Handle<*mut root::JSScript>,
    request: root::JS::Handle<*mut root::JSObject>,
    payload: root::JS::Handle<root::JS::Value>,
    result: root::JS::Handle<*mut root::JSObject>,
) -> bool {
    unsafe { FinishLoadingImportedModule(c, referrer, request, payload, result, true) }
}

#[unsafe(export_name = "_ZN2JS33FinishLoadingImportedModuleFailedEP9JSContextNS_6HandleINS_5ValueEEES4_")]
pub unsafe extern "C" fn FinishLoadingImportedModuleFailed(
    _cx: *mut root::JSContext,
    payload: root::JS::Handle<root::JS::Value>,
    error: root::JS::Handle<root::JS::Value>,
) -> bool {
    let e = JsError::from_opaque(from_raw(unsafe { &*error.ptr }));
    finish(payload, Err(e))
}

#[unsafe(export_name = "_ZN2JS53FinishLoadingImportedModuleFailedWithPendingExceptionEP9JSContextNS_6HandleINS_5ValueEEE")]
pub unsafe extern "C" fn FinishLoadingImportedModuleFailedWithPendingException(
    _cx: *mut root::JSContext,
    payload: root::JS::Handle<root::JS::Value>,
) -> bool {
    finish(payload, Err(take()))
}

fn register(r: JsResult<Module>) -> *mut root::JSObject {
    ok(r).map_or(std::ptr::null_mut(), record)
}

fn source_text(src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>) -> &'static [u8] {
    let s = unsafe { &*src };
    unsafe { std::slice::from_raw_parts(s.units_.cast::<u8>(), s.length_ as usize) }
}

fn filename(options: *const root::JS::ReadOnlyCompileOptions) -> String {
    let p = unsafe { (*options)._base.filename_.data_ };
    if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

#[unsafe(export_name = "_ZN2JS13CompileModuleEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIN7mozilla8Utf8UnitEEE")]
pub unsafe extern "C" fn CompileModule1(
    _cx: *mut root::JSContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>,
) -> *mut root::JSObject {
    let name = filename(options);
    let source = Source::from_bytes(source_text(src)).with_path(Path::new(&name));
    let context = &mut cx().boa;
    let realm = context.realm().clone();
    register(Module::parse(source, Some(realm), context))
}

#[unsafe(export_name = "_ZN2JS17CompileJsonModuleEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIN7mozilla8Utf8UnitEEE")]
pub unsafe extern "C" fn CompileJsonModule1(
    _cx: *mut root::JSContext,
    _options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>,
) -> *mut root::JSObject {
    let text = JsString::from(&*String::from_utf8_lossy(source_text(src)));
    register(Module::parse_json(text, &mut cx().boa))
}

#[unsafe(export_name = "_ZN2JS20LoadRequestedModulesEP9JSContextNS_6HandleIP8JSObjectEENS2_INS_5ValueEEENS_13MutableHandleIS4_EE")]
pub unsafe extern "C" fn LoadRequestedModules1(
    _cx: *mut root::JSContext,
    module: root::JS::Handle<*mut root::JSObject>,
    host_defined: root::JS::Handle<root::JS::Value>,
    promise_out: root::JS::MutableHandle<*mut root::JSObject>,
) -> bool {
    let Some(m) = module_of(unsafe { *module.ptr }) else { return false };
    // The host-defined value is this graph load's state (Servo's LoadState): it belongs to the loads this call
    // makes, and goes when the load settles, so that a later dynamic import() from these modules is treated as
    // one (undefined host-defined, a promise payload) instead of reading a finished load's state.
    let hd = unsafe { *host_defined.ptr };
    HOST_DEFINED.with_borrow_mut(|h| h.insert(m.clone(), hd));
    let context = &mut cx().boa;
    let p = m.load(context);
    let bits = hd.asBits_;
    let clear = boa_engine::NativeFunction::from_copy_closure(move |_, _, _| {
        HOST_DEFINED.with_borrow_mut(|h| h.retain(|_, v| v.asBits_ != bits));
        Ok(JsValue::undefined())
    })
    .to_js_function(context.realm());
    let _ = p.then(Some(clear.clone()), Some(clear), context);
    unsafe { *promise_out.ptr = obj_ptr(&p.into()) };
    poll();
    true
}

#[unsafe(export_name = "_ZN2JS10ModuleLinkEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn ModuleLink(_cx: *mut root::JSContext, module: root::JS::Handle<*mut root::JSObject>) -> bool {
    let Some(m) = module_of(unsafe { *module.ptr }) else { return false };
    ok(m.link(&mut cx().boa)).is_some()
}

#[unsafe(export_name = "_ZN2JS14ModuleEvaluateEP9JSContextNS_6HandleIP8JSObjectEENS_13MutableHandleINS_5ValueEEE")]
pub unsafe extern "C" fn ModuleEvaluate(
    _cx: *mut root::JSContext,
    module: root::JS::Handle<*mut root::JSObject>,
    rval: root::JS::MutableHandleValue,
) -> bool {
    let Some(m) = module_of(unsafe { *module.ptr }) else { return false };
    match ok(m.evaluate(&mut cx().boa)) {
        Some(p) => {
            unsafe { *rval.ptr = ObjectValue(obj_ptr(&p.into())) };
            true
        }
        None => false,
    }
}

#[unsafe(export_name = "_ZN2JS30ThrowOnModuleEvaluationFailureEP9JSContextNS_6HandleIP8JSObjectEENS_20ModuleErrorBehaviourE")]
pub unsafe extern "C" fn ThrowOnModuleEvaluationFailure(
    _cx: *mut root::JSContext,
    promise: root::JS::Handle<*mut root::JSObject>,
    _behaviour: root::JS::ModuleErrorBehaviour,
) -> bool {
    let p = unsafe { *promise.ptr };
    if p.is_null() {
        return true;
    }
    match JsPromise::from_object(unsafe { obj(p) }).map(|p| p.state()) {
        Ok(PromiseState::Rejected(reason)) => throw(JsError::from_opaque(reason)),
        _ => true,
    }
}

#[unsafe(export_name = "_ZN2JS18GetModuleNamespaceEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetModuleNamespace(_cx: *mut root::JSContext, module: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    module_of(unsafe { *module.ptr }).map_or(std::ptr::null_mut(), |m| obj_ptr(&m.namespace(&mut cx().boa)))
}

#[unsafe(export_name = "_ZN2JS15GetModuleScriptENS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetModuleScript(module: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSScript {
    script_of(unsafe { *module.ptr })
}

#[unsafe(export_name = "_ZN2JS15GetModuleObjectENS_6HandleIP8JSScriptEE")]
pub unsafe extern "C" fn GetModuleObject(script: root::JS::Handle<*mut root::JSScript>) -> *mut root::JSObject {
    let s = unsafe { *script.ptr };
    if s.is_null() { std::ptr::null_mut() } else { unsafe { (*s.cast::<ScriptCell>()).module } }
}

#[unsafe(export_name = "_ZN2JS16SetModulePrivateEP8JSObjectRKNS_5ValueE")]
pub unsafe extern "C" fn SetModulePrivate(module: *mut root::JSObject, value: *const root::JS::Value) {
    let s = script_of(module);
    if !s.is_null() {
        unsafe { (*s.cast::<ScriptCell>()).private = *value };
    }
}

#[unsafe(export_name = "_ZN2JS25GetModuleRequestSpecifierEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetModuleRequestSpecifier(_cx: *mut root::JSContext, request: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSString {
    let p = unsafe { *request.ptr } as usize;
    REQUESTS.with_borrow(|r| r.get(&p).map(|r| str_ptr(r.specifier()))).unwrap_or(std::ptr::null_mut())
}

#[unsafe(export_name = "_ZN2JS20GetModuleRequestTypeEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetModuleRequestType(_cx: *mut root::JSContext, request: root::JS::Handle<*mut root::JSObject>) -> root::JS::ModuleType {
    let p = unsafe { *request.ptr } as usize;
    let ty = REQUESTS.with_borrow(|r| r.get(&p).and_then(|r| r.get_attribute("type").cloned()));
    match ty {
        None => root::JS::ModuleType::JavaScript,
        Some(t) if t == js_string!("json") => root::JS::ModuleType::JSON,
        Some(t) if t == js_string!("css") => root::JS::ModuleType::CSS,
        Some(t) if t == js_string!("text") => root::JS::ModuleType::Text,
        Some(t) if t == js_string!("bytes") => root::JS::ModuleType::Bytes,
        Some(_) => root::JS::ModuleType::Unknown,
    }
}

#[unsafe(export_name = "_ZN2JS17SetModuleLoadHookEP9JSRuntimePFbP9JSContextNS_6HandleIP8JSScriptEENS4_IP8JSObjectEENS4_INS_5ValueEEESC_jNS_21ColumnNumberOneOriginEE")]
pub unsafe extern "C" fn SetModuleLoadHook(_rt: *mut root::JSRuntime, f: root::JS::ModuleLoadHook) {
    LOAD_HOOK.with(|h| h.set(f));
}

#[unsafe(export_name = "_ZN2JS17GetModuleLoadHookEP9JSRuntime")]
pub unsafe extern "C" fn GetModuleLoadHook(_rt: *mut root::JSRuntime) -> root::JS::ModuleLoadHook {
    LOAD_HOOK.with(Cell::get)
}

#[unsafe(export_name = "_ZN2JS21SetModuleMetadataHookEP9JSRuntimePFbP9JSContextNS_6HandleIP8JSObjectEES7_E")]
pub unsafe extern "C" fn SetModuleMetadataHook(_rt: *mut root::JSRuntime, f: root::JS::ModuleMetadataHook) {
    META_HOOK.with(|h| h.set(f));
}
