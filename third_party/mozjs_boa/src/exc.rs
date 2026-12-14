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

// JS_ReportErrorNumber*: look the message up through the embedder's callback, substitute `{N}`, throw it
// as the error type the format names.

fn report_number(
    callback: root::JSErrorCallback,
    user: *mut std::os::raw::c_void,
    number: u32,
    arg: impl Fn(usize) -> Option<String>,
) -> bool {
    use boa_engine::JsNativeError as E;
    let Some(callback) = callback else { return false };
    let f = unsafe { callback(user, number) };
    if f.is_null() || unsafe { (*f).format }.is_null() {
        return throw(E::error().with_message(format!("error #{number}")).into());
    }
    let f = unsafe { &*f };
    let mut msg = unsafe { std::ffi::CStr::from_ptr(f.format) }.to_string_lossy().into_owned();
    for i in 0..usize::from(f.argCount) {
        msg = msg.replace(&format!("{{{i}}}"), &arg(i).unwrap_or_else(|| "…".into()));
    }
    let e = match f.exnType {
        x if x == root::JSExnType::JSEXN_TYPEERR as i16 => E::typ(),
        x if x == root::JSExnType::JSEXN_RANGEERR as i16 => E::range(),
        x if x == root::JSExnType::JSEXN_SYNTAXERR as i16 => E::syntax(),
        x if x == root::JSExnType::JSEXN_REFERENCEERR as i16 => E::reference(),
        x if x == root::JSExnType::JSEXN_EVALERR as i16 => E::eval(),
        x if x == root::JSExnType::JSEXN_URIERR as i16 => E::uri(),
        _ => E::error(),
    };
    throw(e.with_message(msg).into())
}

fn c_arg(p: *const std::os::raw::c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// Variadic in C. Stable Rust cannot define one, but on Linux (x86-64 SysV and AArch64) the first
/// variadic pointer arguments travel where the 5th and 6th fixed ones would, so two are read; a format
/// with more arguments shows `…` for the rest.
#[unsafe(export_name = "_Z24JS_ReportErrorNumberUTF8P9JSContextPFPK19JSErrorFormatStringPvjES4_jz")]
pub unsafe extern "C" fn JS_ReportErrorNumberUTF8(
    _cx: *mut root::JSContext,
    callback: root::JSErrorCallback,
    user: *mut std::os::raw::c_void,
    number: u32,
    a0: *const std::os::raw::c_char,
    a1: *const std::os::raw::c_char,
) {
    report_number(callback, user, number, |i| match i {
        0 => c_arg(a0),
        1 => c_arg(a1),
        _ => None,
    });
}

#[unsafe(export_name = "_Z29JS_ReportErrorNumberUTF8ArrayP9JSContextPFPK19JSErrorFormatStringPvjES4_jPPKc")]
pub unsafe extern "C" fn JS_ReportErrorNumberUTF8Array(
    _cx: *mut root::JSContext,
    callback: root::JSErrorCallback,
    user: *mut std::os::raw::c_void,
    number: u32,
    args: *mut *const std::os::raw::c_char,
) {
    report_number(callback, user, number, |i| if args.is_null() { None } else { c_arg(unsafe { *args.add(i) }) });
}

/// Take the pending exception into `dest` and describe it: its message (`String(e)` for an Error, as
/// SpiderMonkey's report does), filename, line and column. Boa errors carry no source position yet, so
/// those are empty and 0.
#[unsafe(export_name = "PendingExceptionStackInfo")]
pub unsafe extern "C" fn PendingExceptionStackInfo(
    _cx: *mut root::JSContext,
    callback: mozjs_sys::glue::StringCallback,
    message_target: *mut std::os::raw::c_void,
    filename_target: *mut std::os::raw::c_void,
    line: *mut u32,
    col: *mut u32,
    dest: root::JS::MutableHandleValue,
) -> bool {
    let Some(v) = cx().pending.take() else { return false };
    unsafe { *dest.ptr = to_raw(&v) };
    let message = match v.to_string(&mut cx().boa) {
        Ok(s) => s.to_std_string_escaped(),
        Err(_) => "uncaught exception".into(),
    };
    if let Some(cb) = callback {
        unsafe {
            cb(message.as_ptr().cast(), message.len(), message_target);
            cb(c"".as_ptr(), 0, filename_target);
        }
    }
    unsafe {
        *line = 0;
        *col = 0;
    }
    true
}
