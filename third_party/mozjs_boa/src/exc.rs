/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): the pending exception.
//!
//! SpiderMonkey's API reports failure as `false` with the exception left pending
//! on the context; Boa's as `Err(JsError)`. [`throw`] turns the second into the
//! first, and [`take`] the first into the second when a native returns `false`
//! into Boa.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::ffi::CStr;

use boa_engine::{JsError, JsNativeError, JsResult};
use mozjs_sys::jsapi as root;

use crate::rt::{cx, from_raw};
use crate::val::{from_raw as value, to_raw};

/// Leaves `e` pending and returns `false`, for the API's failure convention.
pub fn throw(e: JsError) -> bool {
    let cx = cx();
    let v = e.into_opaque(&mut cx.boa).unwrap_or_else(|_| boa_engine::JsValue::undefined());
    cx.pending = Some(v);
    false
}

/// `r`'s value, or `None` with its error left pending.
pub fn ok<T>(r: JsResult<T>) -> Option<T> {
    r.map_err(throw).ok()
}

/// The pending exception as an `Err`, for a native that returned `false`.
pub fn take() -> JsError {
    match cx().pending.take() {
        Some(v) => JsError::from_opaque(v),
        // SpiderMonkey's uncatchable termination: nothing pending.
        None => JsNativeError::error().with_message("uncatchable exception").into(),
    }
}

#[unsafe(export_name = "_Z21JS_IsExceptionPendingP9JSContext")]
pub unsafe extern "C" fn JS_IsExceptionPending(cx: *mut root::JSContext) -> bool {
    unsafe { from_raw(cx) }.pending.is_some()
}

#[unsafe(export_name = "_Z22JS_GetPendingExceptionP9JSContextN2JS13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_GetPendingException(cx: *mut root::JSContext, vp: root::JS::MutableHandleValue) -> bool {
    match &unsafe { from_raw(cx) }.pending {
        Some(v) => {
            unsafe { *vp.ptr = to_raw(v) };
            true
        }
        None => false,
    }
}

#[unsafe(export_name = "_Z22JS_SetPendingExceptionP9JSContextN2JS6HandleINS1_5ValueEEENS1_22ExceptionStackBehaviorE")]
pub unsafe extern "C" fn JS_SetPendingException(
    cx: *mut root::JSContext,
    v: root::JS::HandleValue,
    _behavior: root::JS::ExceptionStackBehavior,
) {
    unsafe { from_raw(cx) }.pending = Some(value(unsafe { &*v.ptr }));
}

#[unsafe(export_name = "_Z24JS_ClearPendingExceptionP9JSContext")]
pub unsafe extern "C" fn JS_ClearPendingException(cx: *mut root::JSContext) {
    unsafe { from_raw(cx) }.pending = None;
}

unsafe fn report(msg: *const std::os::raw::c_char) {
    let msg = unsafe { CStr::from_ptr(msg) }.to_string_lossy().into_owned();
    throw(JsNativeError::error().with_message(msg).into());
}

#[unsafe(export_name = "ReportErrorASCII")]
pub unsafe extern "C" fn ReportErrorASCII(_cx: *mut root::JSContext, msg: *const std::os::raw::c_char) {
    unsafe { report(msg) }
}

#[unsafe(export_name = "ReportErrorUTF8")]
pub unsafe extern "C" fn ReportErrorUTF8(_cx: *mut root::JSContext, msg: *const std::os::raw::c_char) {
    unsafe { report(msg) }
}

/// Variadic in C; callers in Servo pass `"%s"`-free messages or go through the
/// glue's `ReportError*`, so the format is the message.
#[unsafe(export_name = "_Z19JS_ReportErrorASCIIP9JSContextPKcz")]
pub unsafe extern "C" fn JS_ReportErrorASCII(_cx: *mut root::JSContext, format: *const std::os::raw::c_char) {
    unsafe { report(format) }
}

#[unsafe(export_name = "_Z18JS_ReportErrorUTF8P9JSContextPKcz")]
pub unsafe extern "C" fn JS_ReportErrorUTF8(_cx: *mut root::JSContext, format: *const std::os::raw::c_char) {
    unsafe { report(format) }
}
