/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): the engine, the context, and the setup calls that configure them.
//!
//! A `JSContext*` points at a [`Cx`]: a zeroed `JS::RootingContext` first (mozjs's
//! `Rooted` links itself into `stackRoots_`, and `realm_` is read inline), then
//! the Boa `Context` and the callbacks the embedder installed. One `Cx` per
//! thread, as SpiderMonkey has. Most setup calls only record their argument.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;

use boa_engine::{Context, JsValue};

use crate::realm::Hooks;
use mozjs_sys::jsapi as root;
use mozjs_sys::glue;

/// The state behind a `JSContext*`.
#[repr(C)]
pub struct Cx {
    /// Must stay first: mozjs casts `JSContext*` to `RootingContext*`.
    pub rooting: root::JS::RootingContext,
    pub boa: Context,
    /// The pending exception, `JS_IsExceptionPending`'s answer.
    pub pending: Option<JsValue>,
    pub options: root::JS::ContextOptions,
    pub callbacks: Callbacks,
}

/// What the embedder installed; read when the engine calls back.
#[derive(Default)]
pub struct Callbacks {
    pub dom: Option<*const root::js::DOMCallbacks>,
    pub security: Option<*const root::JSSecurityCallbacks>,
    pub warning: root::JS::WarningReporter,
    pub roots: Vec<(root::JSTraceDataOp, *mut c_void)>,
    pub gc: Option<(root::JSGCCallback, *mut c_void)>,
    pub rejection: Option<(root::JS::PromiseRejectionTrackerCallback, *mut c_void)>,
    pub job_queue: Option<*mut root::JS::JobQueue>,
    pub env_preparer: glue::InvokeScriptPreparerHook,
}

thread_local! {
    static CURRENT: Cell<*mut Cx> = const { Cell::new(std::ptr::null_mut()) };
}

/// This thread's context. Panics if `JS_NewContext` has not run on it.
pub(crate) fn cx<'a>() -> &'a mut Cx {
    let p = CURRENT.with(Cell::get);
    assert!(!p.is_null(), "mozjs_sys (Boa): no JSContext on this thread");
    unsafe { &mut *p }
}

/// The context behind a `JSContext*` the embedder passed in.
pub(crate) unsafe fn from_raw<'a>(cx: *mut root::JSContext) -> &'a mut Cx {
    unsafe { &mut *cx.cast::<Cx>() }
}

#[unsafe(export_name = "_ZN4glue7JS_InitEv")]
pub unsafe extern "C" fn JS_Init() -> bool {
    true
}

#[unsafe(export_name = "_Z11JS_ShutDownv")]
pub unsafe extern "C" fn JS_ShutDown() {}

#[unsafe(export_name = "_Z13JS_NewContextjP9JSRuntime")]
pub unsafe extern "C" fn JS_NewContext(
    _maxbytes: u32,
    _parent: *mut root::JSRuntime,
) -> *mut root::JSContext {
    let boa = match Context::builder()
        .host_hooks(Rc::new(Hooks))
        .job_executor(Rc::new(crate::jobs::Executor))
        .module_loader(Rc::new(crate::modules::Loader))
        .build() {
        Ok(c) => c,
        Err(_) => return std::ptr::null_mut(),
    };
    let cx = Box::into_raw(Box::new(Cx {
        rooting: unsafe { std::mem::zeroed() },
        boa,
        pending: None,
        options: unsafe { std::mem::zeroed() },
        callbacks: Callbacks::default(),
    }));
    CURRENT.with(|c| c.set(cx));
    cx.cast()
}

#[unsafe(export_name = "_Z17JS_DestroyContextP9JSContext")]
pub unsafe extern "C" fn JS_DestroyContext(cx: *mut root::JSContext) {
    CURRENT.with(|c| {
        if c.get() == cx.cast() {
            c.set(std::ptr::null_mut());
        }
    });
    // The cells handed out to the embedder hold strong Boa handles and are never
    // freed (see `val`), so dropping the Boa context here would free objects they
    // still reach. Leak it with them.
}

/// Every context has its own heap here, so a context is its own runtime.
#[unsafe(export_name = "_Z13JS_GetRuntimeP9JSContext")]
pub unsafe extern "C" fn JS_GetRuntime(cx: *mut root::JSContext) -> *mut root::JSRuntime {
    cx.cast()
}

#[unsafe(export_name = "_Z19JS_GetParentRuntimeP9JSContext")]
pub unsafe extern "C" fn JS_GetParentRuntime(cx: *mut root::JSContext) -> *mut root::JSRuntime {
    cx.cast()
}

#[unsafe(export_name = "_ZN2JS18InitSelfHostedCodeEP9JSContextN7mozilla4SpanIKhLm18446744073709551615EEEPFbS1_S5_E")]
pub unsafe extern "C" fn InitSelfHostedCode(
    _cx: *mut root::JSContext,
    _cache: root::JS::SelfHostedCache,
    _writer: root::JS::SelfHostedWriter,
) -> bool {
    true
}

#[unsafe(export_name = "_ZN2JS17ContextOptionsRefEP9JSContext")]
pub unsafe extern "C" fn ContextOptionsRef(cx: *mut root::JSContext) -> *mut root::JS::ContextOptions {
    unsafe { &raw mut from_raw(cx).options }
}

#[unsafe(export_name = "_Z24JS_AddExtraGCRootsTracerP9JSContextPFvP8JSTracerPvES3_")]
pub unsafe extern "C" fn JS_AddExtraGCRootsTracer(
    cx: *mut root::JSContext,
    trace: root::JSTraceDataOp,
    data: *mut c_void,
) -> bool {
    unsafe { from_raw(cx) }.callbacks.roots.push((trace, data));
    true
}

#[unsafe(export_name = "_Z16JS_SetGCCallbackP9JSContextPFvS0_10JSGCStatusN2JS8GCReasonEPvES4_")]
pub unsafe extern "C" fn JS_SetGCCallback(cx: *mut root::JSContext, cb: root::JSGCCallback, data: *mut c_void) {
    unsafe { from_raw(cx) }.callbacks.gc = Some((cb, data));
}

#[unsafe(export_name = "_Z23JS_SetSecurityCallbacksP9JSContextPK19JSSecurityCallbacks")]
pub unsafe extern "C" fn JS_SetSecurityCallbacks(
    cx: *mut root::JSContext,
    callbacks: *const root::JSSecurityCallbacks,
) {
    unsafe { from_raw(cx) }.callbacks.security = Some(callbacks);
}

#[unsafe(export_name = "_ZN2js15SetDOMCallbacksEP9JSContextPKNS_14JSDOMCallbacksE")]
pub unsafe extern "C" fn SetDOMCallbacks(cx: *mut root::JSContext, callbacks: *const root::js::DOMCallbacks) {
    unsafe { from_raw(cx) }.callbacks.dom = Some(callbacks);
}

#[unsafe(export_name = "_ZN2JS18SetWarningReporterEP9JSContextPFvS1_P13JSErrorReportE")]
pub unsafe extern "C" fn SetWarningReporter(
    cx: *mut root::JSContext,
    reporter: root::JS::WarningReporter,
) -> root::JS::WarningReporter {
    std::mem::replace(&mut unsafe { from_raw(cx) }.callbacks.warning, reporter)
}

#[unsafe(export_name = "_ZN2JS34SetPromiseRejectionTrackerCallbackEP9JSContextPFvS1_bNS_6HandleIP8JSObjectEENS_29PromiseRejectionHandlingStateEPvES7_")]
pub unsafe extern "C" fn SetPromiseRejectionTrackerCallback(
    cx: *mut root::JSContext,
    callback: root::JS::PromiseRejectionTrackerCallback,
    data: *mut c_void,
) {
    unsafe { from_raw(cx) }.callbacks.rejection = Some((callback, data));
}

#[unsafe(export_name = "_Z33RegisterScriptEnvironmentPreparerP9JSContextPFvN2JS6HandleIP8JSObjectEERN2js25ScriptEnvironmentPreparer7ClosureEE")]
pub unsafe extern "C" fn RegisterScriptEnvironmentPreparer(
    cx: *mut root::JSContext,
    hook: glue::InvokeScriptPreparerHook,
) {
    unsafe { from_raw(cx) }.callbacks.env_preparer = hook;
}

// Settings with nothing to set: Boa has one collector, no JIT tiers, no zeal.

#[unsafe(export_name = "_Z17JS_SetGCParameterP9JSContext12JSGCParamKeyj")]
pub unsafe extern "C" fn JS_SetGCParameter(_cx: *mut root::JSContext, _key: root::JSGCParamKey, _value: u32) {}

#[unsafe(export_name = "_Z22JS_SetNativeStackQuotaP9JSContextmmm")]
pub unsafe extern "C" fn JS_SetNativeStackQuota(
    _cx: *mut root::JSContext,
    _system: root::JS::NativeStackSize,
    _trusted: root::JS::NativeStackSize,
    _untrusted: root::JS::NativeStackSize,
) {
}

#[unsafe(export_name = "_ZN2js27SetPreserveWrapperCallbacksEP9JSContextPFbS1_N2JS6HandleIP8JSObjectEEEPFbS6_E")]
pub unsafe extern "C" fn SetPreserveWrapperCallbacks(
    _cx: *mut root::JSContext,
    _preserve: root::js::PreserveWrapperCallback,
    _released: root::js::HasReleasedWrapperCallback,
) {
}

#[unsafe(export_name = "_ZN2JS18SetGCSliceCallbackEP9JSContextPFvS1_NS_10GCProgressERKNS_13GCDescriptionEE")]
pub unsafe extern "C" fn SetGCSliceCallback(
    _cx: *mut root::JSContext,
    _callback: root::JS::GCSliceCallback,
) -> root::JS::GCSliceCallback {
    None
}

#[unsafe(export_name = "_ZN2JS25InitConsumeStreamCallbackEP9JSContextPFbS1_NS_6HandleIP8JSObjectEENS_8MimeTypeEPNS_14StreamConsumerEEPFvS1_mE")]
pub unsafe extern "C" fn InitConsumeStreamCallback(
    _cx: *mut root::JSContext,
    _consume: root::JS::ConsumeStreamCallback,
    _report: root::JS::ReportStreamErrorCallback,
) {
}

#[unsafe(export_name = "_ZN2JS19SetProcessBuildIdOpEPFbPN7mozilla6VectorIcLm0EN2js17SystemAllocPolicyEEEE")]
pub unsafe extern "C" fn SetProcessBuildIdOp(_op: root::JS::BuildIdOp) {}

#[unsafe(export_name = "SetBuildId")]
pub unsafe extern "C" fn SetBuildId(
    _build_id: *mut root::JS::BuildIdCharVector,
    _chars: *const std::os::raw::c_char,
    _len: usize,
) -> bool {
    true
}

#[unsafe(export_name = "_Z32JS_InitDestroyPrincipalsCallbackP9JSContextPFvP12JSPrincipalsE")]
pub unsafe extern "C" fn JS_InitDestroyPrincipalsCallback(
    _cx: *mut root::JSContext,
    _destroy: root::JSDestroyPrincipalsOp,
) {
}

#[unsafe(export_name = "_Z29JS_InitReadPrincipalsCallbackP9JSContextPFbS0_P23JSStructuredCloneReaderPP12JSPrincipalsE")]
pub unsafe extern "C" fn JS_InitReadPrincipalsCallback(_cx: *mut root::JSContext, _read: root::JSReadPrincipalsOp) {}

#[unsafe(export_name = "_Z36JS_SetOffthreadIonCompilationEnabledP9JSContextb")]
pub unsafe extern "C" fn JS_SetOffthreadIonCompilationEnabled(_cx: *mut root::JSContext, _enabled: bool) {}

#[unsafe(export_name = "_Z29JS_SetGlobalJitCompilerOptionP9JSContext19JSJitCompilerOptionj")]
pub unsafe extern "C" fn JS_SetGlobalJitCompilerOption(
    _cx: *mut root::JSContext,
    _opt: root::JSJitCompilerOption,
    _value: u32,
) {
}

#[unsafe(export_name = "SetUpEventLoopDispatch")]
pub unsafe extern "C" fn SetUpEventLoopDispatch(
    _cx: *mut root::JSContext,
    _callback: glue::RustDispatchToEventLoopCallback,
    _started: root::JS::AsyncTaskStartedCallback,
    _finished: root::JS::AsyncTaskFinishedCallback,
    _closure: *mut c_void,
) {
}
