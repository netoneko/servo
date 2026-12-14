/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): compiling and running classic scripts.
//!
//! A `JSScript*` is a [`ScriptCell`] around a Boa `Script`. A `JS::Stencil*`
//! keeps only the source text: Servo may compile it off the script thread, where
//! there is no Boa context, so it is parsed when instantiated, and a syntax
//! error surfaces there (as a null script with the exception pending). Compile
//! options are the bindgen structs, zeroed but for the filename and line.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::Path;

use boa_engine::{Script, Source};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::UndefinedValue;

use crate::exc::ok;
use crate::rt::cx;
use crate::val::to_raw;

pub struct ScriptCell {
    /// The classic script, or `None` for a module's script.
    pub script: Option<Script>,
    /// The module record object, for a module's script.
    pub module: *mut root::JSObject,
    pub private: root::JS::Value,
    pub realm: *mut root::JS::Realm,
}

impl ScriptCell {
    pub fn new(script: Option<Script>, module: *mut root::JSObject) -> *mut root::JSScript {
        Box::into_raw(Box::new(Self {
            script,
            module,
            private: UndefinedValue(),
            realm: crate::realm::current_raw(),
        }))
        .cast()
    }
}

struct StencilCell {
    source: Vec<u8>,
    filename: String,
}

/// The source text a `SourceText` holds, as UTF-8.
unsafe fn utf8_source(src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>) -> Vec<u8> {
    let s = unsafe { &*src };
    unsafe { std::slice::from_raw_parts(s.units_.cast::<u8>(), s.length_ as usize) }.to_vec()
}

unsafe fn utf16_source(src: *mut root::JS::SourceText<u16>) -> Vec<u8> {
    let s = unsafe { &*src };
    let units = unsafe { std::slice::from_raw_parts(s.units_, s.length_ as usize) };
    String::from_utf16_lossy(units).into_bytes()
}

unsafe fn filename(options: *const root::JS::ReadOnlyCompileOptions) -> String {
    let p = unsafe { (*options)._base.filename_.data_ };
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Parses `source` in the current realm; null with the error pending on failure.
fn parse(source: &[u8], filename: &str) -> *mut root::JSScript {
    let context = &mut cx().boa;
    let realm = context.realm().clone();
    let src = Source::from_bytes(source).with_path(Path::new(filename));
    match ok(Script::parse(src, Some(realm), context)) {
        Some(script) => ScriptCell::new(Some(script), std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

fn run(script: *mut root::JSScript, rval: Option<root::JS::MutableHandle<root::JS::Value>>) -> bool {
    if script.is_null() {
        return false;
    }
    let Some(script) = unsafe { &(*script.cast::<ScriptCell>()).script }.clone() else {
        return false;
    };
    match ok(script.evaluate(&mut cx().boa)) {
        Some(v) => {
            if let Some(rval) = rval {
                unsafe { *rval.ptr = to_raw(&v) };
            }
            true
        }
        None => false,
    }
}

#[unsafe(export_name = "NewCompileOptions")]
pub unsafe extern "C" fn NewCompileOptions(
    _cx: *mut root::JSContext,
    file: *const c_char,
    line: u32,
) -> *mut root::JS::ReadOnlyCompileOptions {
    let mut o: root::JS::OwningCompileOptions = unsafe { std::mem::zeroed() };
    let name = if file.is_null() { CString::default() } else { unsafe { CStr::from_ptr(file) }.to_owned() };
    o._base._base.filename_.data_ = name.into_raw();
    o._base.lineno = line;
    Box::into_raw(Box::new(o)).cast()
}

#[unsafe(export_name = "DeleteCompileOptions")]
pub unsafe extern "C" fn DeleteCompileOptions(_opts: *mut root::JS::ReadOnlyCompileOptions) {
    // The filename may be shared with an OwningCompileOptions copy; both leak.
}

#[unsafe(export_name = "OwningCompileOptions_for_fc")]
pub unsafe extern "C" fn OwningCompileOptions_for_fc(
    _fc: *mut root::JS::FrontendContext,
    rhs: *const root::JS::ReadOnlyCompileOptions,
) -> *mut root::JS::OwningCompileOptions {
    let o = root::JS::OwningCompileOptions { _base: unsafe { *rhs } };
    Box::into_raw(Box::new(o))
}

#[unsafe(export_name = "_ZN4glue26DeleteOwningCompileOptionsEPN2JS20OwningCompileOptionsE")]
pub unsafe extern "C" fn DeleteOwningCompileOptions(opts: *mut root::JS::OwningCompileOptions) {
    drop(unsafe { Box::from_raw(opts) });
}

#[unsafe(export_name = "_ZN2JS7CompileEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIN7mozilla8Utf8UnitEEE")]
pub unsafe extern "C" fn Compile1(
    _cx: *mut root::JSContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>,
) -> *mut root::JSScript {
    unsafe { parse(&utf8_source(src), &filename(options)) }
}

#[unsafe(export_name = "_ZN2JS7CompileEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIDsEE")]
pub unsafe extern "C" fn Compile(
    _cx: *mut root::JSContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<u16>,
) -> *mut root::JSScript {
    unsafe { parse(&utf16_source(src), &filename(options)) }
}

#[unsafe(export_name = "_Z16JS_ExecuteScriptP9JSContextN2JS6HandleIP8JSScriptEENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_ExecuteScript(
    _cx: *mut root::JSContext,
    script: root::JS::Handle<*mut root::JSScript>,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    run(unsafe { *script.ptr }, Some(rval))
}

#[unsafe(export_name = "_Z16JS_ExecuteScriptP9JSContextN2JS6HandleIP8JSScriptEE")]
pub unsafe extern "C" fn JS_ExecuteScript1(_cx: *mut root::JSContext, script: root::JS::Handle<*mut root::JSScript>) -> bool {
    run(unsafe { *script.ptr }, None)
}

#[unsafe(export_name = "_ZN2JS8EvaluateEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIN7mozilla8Utf8UnitEEENS_13MutableHandleINS_5ValueEEE")]
pub unsafe extern "C" fn Evaluate2(
    _cx: *mut root::JSContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    run(unsafe { parse(&utf8_source(src), &filename(options)) }, Some(rval))
}

#[unsafe(export_name = "_ZN2JS8EvaluateEP9JSContextRKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIDsEENS_13MutableHandleINS_5ValueEEE")]
pub unsafe extern "C" fn Evaluate(
    _cx: *mut root::JSContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<u16>,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    run(unsafe { parse(&utf16_source(src), &filename(options)) }, Some(rval))
}

#[unsafe(export_name = "_ZN2JS16SetScriptPrivateEP8JSScriptRKNS_5ValueE")]
pub unsafe extern "C" fn SetScriptPrivate(script: *mut root::JSScript, value: *const root::JS::Value) {
    if !script.is_null() {
        unsafe { (*script.cast::<ScriptCell>()).private = *value };
    }
}

#[unsafe(export_name = "JS_GetScriptPrivate")]
pub unsafe extern "C" fn JS_GetScriptPrivate(script: *mut root::JSScript, dest: root::JS::MutableHandleValue) {
    let v = if script.is_null() { UndefinedValue() } else { unsafe { (*script.cast::<ScriptCell>()).private } };
    unsafe { *dest.ptr = v };
}

#[unsafe(export_name = "_ZN2JS18NewFrontendContextEPKNS_30FrontendContextCreationOptionsE")]
pub unsafe extern "C" fn NewFrontendContext(
    _options: *const root::JS::FrontendContextCreationOptions,
) -> *mut root::JS::FrontendContext {
    // Nothing to hold: errors surface when the stencil is instantiated.
    Box::into_raw(Box::new(0u64)).cast()
}

#[unsafe(export_name = "_ZN2JS22DestroyFrontendContextEPN2js15FrontendContextE")]
pub unsafe extern "C" fn DestroyFrontendContext(fc: *mut root::JS::FrontendContext) {
    drop(unsafe { Box::from_raw(fc.cast::<u64>()) });
}

#[unsafe(export_name = "_ZN2JS17HadFrontendErrorsEPN2js15FrontendContextE")]
pub unsafe extern "C" fn HadFrontendErrors(_fc: *mut root::JS::FrontendContext) -> bool {
    false
}

#[unsafe(export_name = "_ZN2JS36ConvertFrontendErrorsToRuntimeErrorsEP9JSContextPN2js15FrontendContextERKNS_22ReadOnlyCompileOptionsE")]
pub unsafe extern "C" fn ConvertFrontendErrorsToRuntimeErrors(
    _cx: *mut root::JSContext,
    _fc: *mut root::JS::FrontendContext,
    _options: *const root::JS::ReadOnlyCompileOptions,
) -> bool {
    true
}

#[unsafe(export_name = "CompileGlobalScriptToStencil_C")]
pub unsafe extern "C" fn CompileGlobalScriptToStencil_C(
    _fc: *mut root::JS::FrontendContext,
    options: *const root::JS::ReadOnlyCompileOptions,
    src: *mut root::JS::SourceText<root::mozilla::Utf8Unit>,
    out: *mut root::already_AddRefed<root::JS::Stencil>,
) {
    let stencil = Box::into_raw(Box::new(StencilCell {
        source: unsafe { utf8_source(src) },
        filename: unsafe { filename(options) },
    }));
    unsafe { (*out).mRawPtr = stencil.cast() };
}

#[unsafe(export_name = "_ZN2JS24InstantiateGlobalStencilEP9JSContextRKNS_18InstantiateOptionsEPN2js8frontend32InitialStencilAndDelazificationsEPNS_20InstantiationStorageE")]
pub unsafe extern "C" fn InstantiateGlobalStencil(
    _cx: *mut root::JSContext,
    _options: *const root::JS::InstantiateOptions,
    stencil: *mut root::JS::Stencil,
    _storage: *mut root::JS::InstantiationStorage,
) -> *mut root::JSScript {
    let s = unsafe { &*stencil.cast::<StencilCell>() };
    parse(&s.source, &s.filename)
}

#[unsafe(export_name = "_ZN2JS13StencilAddRefEPN2js8frontend32InitialStencilAndDelazificationsE")]
pub unsafe extern "C" fn StencilAddRef(_stencil: *mut root::JS::Stencil) {}

/// Stencils are small and few; they are not counted, and leak.
#[unsafe(export_name = "_ZN2JS14StencilReleaseEPN2js8frontend32InitialStencilAndDelazificationsE")]
pub unsafe extern "C" fn StencilRelease(_stencil: *mut root::JS::Stencil) {}

#[unsafe(export_name = "_Z22JS_GetGlobalFromScriptP8JSScript")]
pub unsafe extern "C" fn JS_GetGlobalFromScript(script: *mut root::JSScript) -> *mut root::JSObject {
    let realm = unsafe { (*script.cast::<ScriptCell>()).realm };
    if realm.is_null() { std::ptr::null_mut() } else { unsafe { crate::realm::cell(realm) }.global }
}
