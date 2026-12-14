/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): promises and the microtask queue.
//!
//! The queue holds `GenericMicroTask` values in order. Servo's own tasks are
//! private values; Boa's promise jobs are objects of [`JOB_CLASS`] whose job
//! sits in a side table until `RunJSMicroTask` takes it. Boa's executor only
//! enqueues: Servo drives the checkpoint.
//!
//! Boa does not expose a promise's resolving functions after creation, so
//! `ResolvePromise`/`RejectPromise` work on promises made by
//! `NewPromiseObject` without an executor (which is how Servo makes the ones it
//! settles).
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::raw::c_void;
use std::rc::Rc;

use boa_engine::builtins::promise::{OperationType, PromiseState, ResolvingFunctions};
use boa_engine::job::{Job, JobExecutor};
use boa_engine::object::builtins::{JsFunction, JsPromise};
use boa_engine::{Context, JsError, JsObject, JsResult, JsValue};
use mozjs_sys::glue;
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::UndefinedValue;

use crate::exc::{ok, throw};
use crate::realm::{cell, current_raw};
use crate::rt::cx;
use crate::val::{class, from_raw, obj, obj_ptr, obj_ptr_with, realm_of, to_raw};

pub static JOB_CLASS: root::JSClass = class(c"MicroTask");

pub type JobFn = Box<dyn FnOnce(&mut Context) -> JsResult<JsValue>>;

thread_local! {
    static QUEUE: RefCell<VecDeque<root::JS::Value>> = RefCell::default();
    static JOBS: RefCell<HashMap<usize, JobFn>> = RefCell::default();
    static RESOLVERS: RefCell<HashMap<JsObject, ResolvingFunctions>> = RefCell::default();
    static HANDLED: RefCell<HashSet<JsObject>> = RefCell::default();
    static JOB_QUEUE: Cell<*mut root::JS::JobQueue> = const { Cell::new(std::ptr::null_mut()) };
    static TRACKER: Cell<(root::JS::PromiseRejectionTrackerCallback, *mut c_void)> =
        const { Cell::new((None, std::ptr::null_mut())) };
}

/// Boa's side of the queue: every job becomes a microtask.
pub struct Executor;

impl JobExecutor for Executor {
    fn enqueue_job(self: Rc<Self>, job: Job, _context: &mut Context) {
        let f: JobFn = match job {
            Job::PromiseJob(j) => Box::new(move |c| j.call(c)),
            Job::GenericJob(j) => Box::new(move |c| j.call(c)),
            Job::AsyncJob(j) => return crate::modules::spawn(j),
            // Timeouts and finalization jobs have no source in a page.
            _ => return,
        };
        enqueue_fn(f);
    }

    fn run_jobs(self: Rc<Self>, _context: &mut Context) -> JsResult<()> {
        Ok(())
    }
}

/// Queues `f` as a microtask in the current realm.
pub fn enqueue_fn(f: JobFn) {
    {
        let token = JsObject::with_null_proto();
        let p = obj_ptr_with(&token, &JOB_CLASS, current_raw());
        JOBS.with_borrow_mut(|j| j.insert(p as usize, f));
        let v = mozjs_sys::jsval::ObjectValue(p);
        QUEUE.with_borrow_mut(|q| q.push_back(v));
    }
}

/// HostPromiseRejectionTracker, forwarded to Servo's callback.
pub fn track(promise: &JsObject, op: OperationType) {
    let state = match op {
        OperationType::Reject => {
            HANDLED.with_borrow_mut(|h| h.remove(promise));
            root::JS::PromiseRejectionHandlingState::Unhandled
        }
        OperationType::Handle => {
            HANDLED.with_borrow_mut(|h| h.insert(promise.clone()));
            root::JS::PromiseRejectionHandlingState::Handled
        }
    };
    let (Some(cb), data) = TRACKER.with(Cell::get) else { return };
    let mut p = obj_ptr(promise);
    let h = root::JS::Handle { ptr: &raw mut p, _phantom_0: std::marker::PhantomData };
    unsafe { cb((cx() as *mut crate::rt::Cx).cast(), false, h, state, data) };
}

fn job_of(v: &root::JS::Value) -> Option<*mut root::JSObject> {
    if !v.is_object() {
        return None;
    }
    let p = v.to_object();
    (unsafe { crate::val::class_of(p) } == &raw const JOB_CLASS).then_some(p)
}

#[unsafe(export_name = "CreateJobQueue")]
pub unsafe extern "C" fn CreateJobQueue(traps: *const glue::JobQueueTraps) -> *mut glue::RustJobQueue {
    Box::into_raw(Box::new(glue::RustJobQueue {
        vtable_: std::ptr::null(),
        mTraps: unsafe { *traps },
        draining: false,
    }))
}

#[unsafe(export_name = "DeleteJobQueue")]
pub unsafe extern "C" fn DeleteJobQueue(queue: *mut glue::RustJobQueue) {
    drop(unsafe { Box::from_raw(queue) });
}

#[unsafe(export_name = "_ZN2JS11SetJobQueueEP9JSContextPNS_8JobQueueE")]
pub unsafe extern "C" fn SetJobQueue(_cx: *mut root::JSContext, queue: *mut root::JS::JobQueue) {
    JOB_QUEUE.with(|q| q.set(queue));
}

#[unsafe(export_name = "_ZN2JS11GetJobQueueEP9JSContext")]
pub unsafe extern "C" fn GetJobQueue(_cx: *mut root::JSContext) -> *mut root::JS::JobQueue {
    JOB_QUEUE.with(Cell::get)
}

#[unsafe(export_name = "_ZN2JS15JobQueueIsEmptyEP9JSContext")]
pub unsafe extern "C" fn JobQueueIsEmpty(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_ZN2JS21JobQueueMayNotBeEmptyEP9JSContext")]
pub unsafe extern "C" fn JobQueueMayNotBeEmpty(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_ZN2JS16ClearKeptObjectsEP9JSContext")]
pub unsafe extern "C" fn ClearKeptObjects(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_ZN2JS16EnqueueMicroTaskEP9JSContextRKNS_5ValueE")]
pub unsafe extern "C" fn EnqueueMicroTask(_cx: *mut root::JSContext, entry: *const root::JS::GenericMicroTask) -> bool {
    QUEUE.with_borrow_mut(|q| q.push_back(unsafe { *entry }));
    true
}

#[unsafe(export_name = "_ZN2JS16HasAnyMicroTasksEP9JSContext")]
pub unsafe extern "C" fn HasAnyMicroTasks(_cx: *mut root::JSContext) -> bool {
    QUEUE.with_borrow(|q| !q.is_empty())
}

#[unsafe(export_name = "JS_DequeueNextMicroTask")]
pub unsafe extern "C" fn JS_DequeueNextMicroTask(
    _cx: *mut root::JSContext,
    task: root::JS::MutableHandle<root::JS::GenericMicroTask>,
) {
    let v = QUEUE.with_borrow_mut(|q| q.pop_front()).unwrap_or_else(UndefinedValue);
    unsafe { *task.ptr = v };
}

#[unsafe(export_name = "_ZN2JS13IsJSMicroTaskERKNS_5ValueE")]
pub unsafe extern "C" fn IsJSMicroTask(hv: *const root::JS::GenericMicroTask) -> bool {
    job_of(unsafe { &*hv }).is_some()
}

#[unsafe(export_name = "_ZN2JS25ToMaybeWrappedJSMicroTaskERKNS_5ValueE")]
pub unsafe extern "C" fn ToMaybeWrappedJSMicroTask(hv: *const root::JS::GenericMicroTask) -> *mut root::JS::JSMicroTask {
    job_of(unsafe { &*hv }).unwrap_or(std::ptr::null_mut())
}

#[unsafe(export_name = "_ZN2JS22ToUnwrappedJSMicroTaskERKNS_5ValueE")]
pub unsafe extern "C" fn ToUnwrappedJSMicroTask(hv: *const root::JS::GenericMicroTask) -> *mut root::JS::JSMicroTask {
    job_of(unsafe { &*hv }).unwrap_or(std::ptr::null_mut())
}

#[unsafe(export_name = "_ZN2JS33GetExecutionGlobalFromJSMicroTaskEP8JSObject")]
pub unsafe extern "C" fn GetExecutionGlobalFromJSMicroTask(entry: *mut root::JS::JSMicroTask) -> *mut root::JSObject {
    let realm = unsafe { realm_of(entry) };
    if realm.is_null() { std::ptr::null_mut() } else { unsafe { cell(realm) }.global }
}

#[unsafe(export_name = "_ZN2JS38MaybeGetHostDefinedDataFromJSMicroTaskEP8JSObjectNS_13MutableHandleIS1_EES3_")]
pub unsafe extern "C" fn MaybeGetHostDefinedDataFromJSMicroTask(
    _entry: *mut root::JS::JSMicroTask,
    incumbent: root::JS::MutableHandleObject,
    data: root::JS::MutableHandleObject,
) -> bool {
    unsafe {
        *incumbent.ptr = std::ptr::null_mut();
        *data.ptr = std::ptr::null_mut();
    }
    true
}

#[unsafe(export_name = "_ZN2JS30MaybeGetPromiseFromJSMicroTaskEP8JSObject")]
pub unsafe extern "C" fn MaybeGetPromiseFromJSMicroTask(_entry: *mut root::JS::JSMicroTask) -> *mut root::JSObject {
    std::ptr::null_mut()
}

#[unsafe(export_name = "_ZN2JS14RunJSMicroTaskEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn RunJSMicroTask(_cx: *mut root::JSContext, entry: root::JS::Handle<*mut root::JS::JSMicroTask>) -> bool {
    let p = unsafe { *entry.ptr } as usize;
    let Some(f) = JOBS.with_borrow_mut(|j| j.remove(&p)) else { return true };
    ok(f(&mut cx().boa)).is_some()
}

#[unsafe(export_name = "_ZN2JS37GetPromiseUserInputEventHandlingStateEP8JSObject")]
pub unsafe extern "C" fn GetPromiseUserInputEventHandlingState(
    _promise: *mut root::JSObject,
) -> root::JS::PromiseUserInputEventHandlingState {
    root::JS::PromiseUserInputEventHandlingState::DontCare
}

#[unsafe(export_name = "_ZN2JS34SetPromiseRejectionTrackerCallbackEP9JSContextPFvS1_bNS_6HandleIP8JSObjectEENS_29PromiseRejectionHandlingStateEPvES7_")]
pub unsafe extern "C" fn SetPromiseRejectionTrackerCallback(
    _cx: *mut root::JSContext,
    callback: root::JS::PromiseRejectionTrackerCallback,
    data: *mut c_void,
) {
    TRACKER.with(|t| t.set((callback, data)));
}

// Promises.

fn promise(p: *mut root::JSObject) -> Option<JsPromise> {
    if p.is_null() {
        return None;
    }
    JsPromise::from_object(unsafe { obj(p) }).ok()
}

fn function(p: *mut root::JSObject) -> Option<JsFunction> {
    (!p.is_null()).then(|| JsFunction::from_object(unsafe { obj(p) })).flatten()
}

fn ptr(p: JsPromise) -> *mut root::JSObject {
    obj_ptr(&p.into())
}

#[unsafe(export_name = "_ZN2JS16NewPromiseObjectEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn NewPromiseObject(_cx: *mut root::JSContext, executor: root::JS::HandleObject) -> *mut root::JSObject {
    // Always pending with its resolving functions kept, so that ResolvePromise/RejectPromise can settle it
    // later: Servo makes every promise with a do-nothing executor and settles it from Rust. The executor
    // then runs as `new Promise(executor)` would run it.
    let context = &mut cx().boa;
    let (p, fns) = JsPromise::new_pending(context);
    RESOLVERS.with_borrow_mut(|r| r.insert(p.clone().into(), fns.clone()));
    if let Some(e) = function(unsafe { *executor.ptr }) {
        let args = [fns.resolve.clone().into(), fns.reject.clone().into()];
        if let Err(err) = e.call(&JsValue::undefined(), &args, context) {
            let v = err.into_opaque(context).unwrap_or_default();
            if fns.reject.call(&JsValue::undefined(), &[v], context).is_err() {
                return std::ptr::null_mut();
            }
        }
    }
    ptr(p)
}

#[unsafe(export_name = "_ZN2JS15IsPromiseObjectENS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn IsPromiseObject(o: root::JS::HandleObject) -> bool {
    promise(unsafe { *o.ptr }).is_some()
}

#[unsafe(export_name = "_ZN2JS21GetPromiseConstructorEP9JSContext")]
pub unsafe extern "C" fn GetPromiseConstructor(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().promise().constructor())
}

#[unsafe(export_name = "_ZN2JS19GetPromisePrototypeEP9JSContext")]
pub unsafe extern "C" fn GetPromisePrototype(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().promise().prototype())
}

#[unsafe(export_name = "_ZN2JS15GetPromiseStateENS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetPromiseState(o: root::JS::HandleObject) -> root::JS::PromiseState {
    match promise(unsafe { *o.ptr }).map(|p| p.state()) {
        Some(PromiseState::Fulfilled(_)) => root::JS::PromiseState::Fulfilled,
        Some(PromiseState::Rejected(_)) => root::JS::PromiseState::Rejected,
        _ => root::JS::PromiseState::Pending,
    }
}

#[unsafe(export_name = "JS_GetPromiseResult")]
pub unsafe extern "C" fn JS_GetPromiseResult(o: root::JS::HandleObject, dest: root::JS::MutableHandleValue) {
    let v = match promise(unsafe { *o.ptr }).map(|p| p.state()) {
        Some(PromiseState::Fulfilled(v) | PromiseState::Rejected(v)) => to_raw(&v),
        _ => UndefinedValue(),
    };
    unsafe { *dest.ptr = v };
}

#[unsafe(export_name = "_ZN2JS12GetPromiseIDENS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetPromiseID(o: root::JS::HandleObject) -> u64 {
    unsafe { *o.ptr as u64 }
}

#[unsafe(export_name = "_ZN2JS19GetPromiseIsHandledENS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetPromiseIsHandled(o: root::JS::HandleObject) -> bool {
    let o = unsafe { obj(*o.ptr) };
    HANDLED.with_borrow(|h| h.contains(&o))
}

#[unsafe(export_name = "_ZN2JS22SetAnyPromiseIsHandledEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn SetAnyPromiseIsHandled(_cx: *mut root::JSContext, o: root::JS::HandleObject) -> bool {
    let o = unsafe { obj(*o.ptr) };
    HANDLED.with_borrow_mut(|h| h.insert(o));
    true
}

#[unsafe(export_name = "_ZN2JS26SetSettledPromiseIsHandledEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn SetSettledPromiseIsHandled(c: *mut root::JSContext, o: root::JS::HandleObject) -> bool {
    unsafe { SetAnyPromiseIsHandled(c, o) }
}

#[unsafe(export_name = "_ZN2JS26CallOriginalPromiseResolveEP9JSContextNS_6HandleINS_5ValueEEE")]
pub unsafe extern "C" fn CallOriginalPromiseResolve(_cx: *mut root::JSContext, v: root::JS::HandleValue) -> *mut root::JSObject {
    let v = from_raw(unsafe { &*v.ptr });
    ok(JsPromise::resolve(v, &mut cx().boa)).map_or(std::ptr::null_mut(), ptr)
}

#[unsafe(export_name = "_ZN2JS25CallOriginalPromiseRejectEP9JSContextNS_6HandleINS_5ValueEEE")]
pub unsafe extern "C" fn CallOriginalPromiseReject(_cx: *mut root::JSContext, v: root::JS::HandleValue) -> *mut root::JSObject {
    let v = from_raw(unsafe { &*v.ptr });
    ok(JsPromise::reject(JsError::from_opaque(v), &mut cx().boa)).map_or(std::ptr::null_mut(), ptr)
}

fn settle(p: *mut root::JSObject, v: root::JS::HandleValue, resolve: bool) -> bool {
    let o = unsafe { obj(p) };
    let Some(fns) = RESOLVERS.with_borrow_mut(|r| r.remove(&o)) else {
        // Already settled, or not ours: SpiderMonkey asserts; a second settle is a no-op.
        return true;
    };
    let f = if resolve { fns.resolve } else { fns.reject };
    let v = from_raw(unsafe { &*v.ptr });
    ok(f.call(&JsValue::undefined(), &[v], &mut cx().boa)).is_some()
}

#[unsafe(export_name = "_ZN2JS14ResolvePromiseEP9JSContextNS_6HandleIP8JSObjectEENS2_INS_5ValueEEE")]
pub unsafe extern "C" fn ResolvePromise(_cx: *mut root::JSContext, p: root::JS::HandleObject, v: root::JS::HandleValue) -> bool {
    settle(unsafe { *p.ptr }, v, true)
}

#[unsafe(export_name = "_ZN2JS13RejectPromiseEP9JSContextNS_6HandleIP8JSObjectEENS2_INS_5ValueEEE")]
pub unsafe extern "C" fn RejectPromise(_cx: *mut root::JSContext, p: root::JS::HandleObject, v: root::JS::HandleValue) -> bool {
    settle(unsafe { *p.ptr }, v, false)
}

fn then(p: root::JS::HandleObject, f: root::JS::HandleObject, r: root::JS::HandleObject) -> Option<JsPromise> {
    let Some(p) = promise(unsafe { *p.ptr }) else {
        throw(boa_engine::JsNativeError::typ().with_message("not a promise").into());
        return None;
    };
    let (f, r) = unsafe { (function(*f.ptr), function(*r.ptr)) };
    ok(p.then(f, r, &mut cx().boa))
}

#[unsafe(export_name = "_ZN2JS23CallOriginalPromiseThenEP9JSContextNS_6HandleIP8JSObjectEES5_S5_")]
pub unsafe extern "C" fn CallOriginalPromiseThen(
    _cx: *mut root::JSContext,
    p: root::JS::HandleObject,
    on_fulfilled: root::JS::HandleObject,
    on_rejected: root::JS::HandleObject,
) -> *mut root::JSObject {
    then(p, on_fulfilled, on_rejected).map_or(std::ptr::null_mut(), ptr)
}

#[unsafe(export_name = "_ZN2JS19AddPromiseReactionsEP9JSContextNS_6HandleIP8JSObjectEES5_S5_")]
pub unsafe extern "C" fn AddPromiseReactions(
    _cx: *mut root::JSContext,
    p: root::JS::HandleObject,
    on_fulfilled: root::JS::HandleObject,
    on_rejected: root::JS::HandleObject,
) -> bool {
    then(p, on_fulfilled, on_rejected).is_some()
}

#[unsafe(export_name = "_ZN2JS45AddPromiseReactionsIgnoringUnhandledRejectionEP9JSContextNS_6HandleIP8JSObjectEES5_S5_")]
pub unsafe extern "C" fn AddPromiseReactionsIgnoringUnhandledRejection(
    _cx: *mut root::JSContext,
    p: root::JS::HandleObject,
    on_fulfilled: root::JS::HandleObject,
    on_rejected: root::JS::HandleObject,
) -> bool {
    let r = then(p, on_fulfilled, on_rejected);
    if let Some(r) = &r {
        HANDLED.with_borrow_mut(|h| h.insert(r.clone().into()));
    }
    r.is_some()
}
