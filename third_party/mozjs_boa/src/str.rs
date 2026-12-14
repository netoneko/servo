/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): strings and symbols.
//!
//! A Boa string is stored as Latin-1 or UTF-16, as SpiderMonkey's linear strings
//! are, so the character accessors hand out pointers into it; they stay valid
//! because the string's cell is never freed. A `JSLinearString*` is the same
//! cell as its `JSString*`. Strings are interned (see `val`), so every string is
//! also an atom.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use boa_engine::string::JsStrVariant;
use boa_engine::{js_string, JsString, JsSymbol};
use mozjs_sys::jsapi as root;

use crate::func::well_known;
use crate::val::{str_ptr, string, sym_ptr, symbol};

fn latin1(bytes: &[u8]) -> *mut root::JSString {
    str_ptr(&JsString::from(bytes.iter().map(|&b| u16::from(b)).collect::<Vec<u16>>().as_slice()))
}

fn utf8(bytes: &[u8]) -> *mut root::JSString {
    str_ptr(&JsString::from(&*String::from_utf8_lossy(bytes)))
}

#[unsafe(export_name = "_Z17JS_NewStringCopyNP9JSContextPKcm")]
pub unsafe extern "C" fn JS_NewStringCopyN(_cx: *mut root::JSContext, s: *const c_char, n: usize) -> *mut root::JSString {
    latin1(unsafe { std::slice::from_raw_parts(s.cast(), n) })
}

#[unsafe(export_name = "_Z17JS_NewStringCopyZP9JSContextPKc")]
pub unsafe extern "C" fn JS_NewStringCopyZ(_cx: *mut root::JSContext, s: *const c_char) -> *mut root::JSString {
    if s.is_null() {
        return str_ptr(&JsString::default());
    }
    latin1(unsafe { CStr::from_ptr(s) }.to_bytes())
}

#[unsafe(export_name = "_Z21JS_NewStringCopyUTF8NP9JSContextRKN2JS9UTF8CharsE")]
pub unsafe extern "C" fn JS_NewStringCopyUTF8N(_cx: *mut root::JSContext, s: *const root::JS::UTF8Chars) -> *mut root::JSString {
    // mozilla::Range: two pointers, start and end.
    let p = s.cast::<*const u8>();
    let (start, end) = unsafe { (*p, *p.add(1)) };
    let len = unsafe { end.offset_from(start) } as usize;
    utf8(unsafe { std::slice::from_raw_parts(start, len) })
}

#[unsafe(export_name = "_Z21JS_NewStringCopyUTF8ZP9JSContextN2JS15ConstUTF8CharsZE")]
pub unsafe extern "C" fn JS_NewStringCopyUTF8Z(_cx: *mut root::JSContext, s: root::JS::ConstUTF8CharsZ) -> *mut root::JSString {
    utf8(unsafe { CStr::from_ptr(s.data_) }.to_bytes())
}

#[unsafe(export_name = "_Z19JS_NewUCStringCopyNP9JSContextPKDsm")]
pub unsafe extern "C" fn JS_NewUCStringCopyN(_cx: *mut root::JSContext, s: *const u16, n: usize) -> *mut root::JSString {
    str_ptr(&JsString::from(unsafe { std::slice::from_raw_parts(s, n) }))
}

#[unsafe(export_name = "_Z17JS_AtomizeStringNP9JSContextPKcm")]
pub unsafe extern "C" fn JS_AtomizeStringN(_cx: *mut root::JSContext, s: *const c_char, n: usize) -> *mut root::JSString {
    latin1(unsafe { std::slice::from_raw_parts(s.cast(), n) })
}

#[unsafe(export_name = "_Z16JS_AtomizeStringP9JSContextPKc")]
pub unsafe extern "C" fn JS_AtomizeString(cx: *mut root::JSContext, s: *const c_char) -> *mut root::JSString {
    unsafe { JS_NewStringCopyZ(cx, s) }
}

#[unsafe(export_name = "_Z22JS_AtomizeAndPinStringP9JSContextPKc")]
pub unsafe extern "C" fn JS_AtomizeAndPinString(cx: *mut root::JSContext, s: *const c_char) -> *mut root::JSString {
    unsafe { JS_NewStringCopyZ(cx, s) }
}

#[unsafe(export_name = "_Z17JS_GetEmptyStringP9JSContext")]
pub unsafe extern "C" fn JS_GetEmptyString(_cx: *mut root::JSContext) -> *mut root::JSString {
    str_ptr(&JsString::default())
}

#[unsafe(export_name = "_Z18JS_GetStringLengthP8JSString")]
pub unsafe extern "C" fn JS_GetStringLength(s: *mut root::JSString) -> usize {
    unsafe { string(s) }.len()
}

#[unsafe(export_name = "_Z33JS_DeprecatedStringHasLatin1CharsP8JSString")]
pub unsafe extern "C" fn JS_DeprecatedStringHasLatin1Chars(s: *mut root::JSString) -> bool {
    matches!(unsafe { cell_str(s) }.variant(), JsStrVariant::Latin1(_))
}

/// The cell's own string, borrowed so pointers into it outlive the call.
unsafe fn cell_str<'a>(s: *mut root::JSString) -> &'a JsString {
    unsafe { &(*s.cast::<crate::val::StrCell>()).s }
}

#[unsafe(export_name = "_Z32JS_GetLatin1StringCharsAndLengthP9JSContextRKN2JS15AutoRequireNoGCEP8JSStringPm")]
pub unsafe extern "C" fn JS_GetLatin1StringCharsAndLength(
    _cx: *mut root::JSContext,
    _nogc: *const root::JS::AutoRequireNoGC,
    s: *mut root::JSString,
    length: *mut usize,
) -> *const root::JS::Latin1Char {
    match unsafe { cell_str(s) }.variant() {
        JsStrVariant::Latin1(b) => {
            unsafe { *length = b.len() };
            b.as_ptr()
        }
        JsStrVariant::Utf16(_) => crate::missing("JS_GetLatin1StringCharsAndLength on a two-byte string"),
    }
}

#[unsafe(export_name = "_Z33JS_GetTwoByteStringCharsAndLengthP9JSContextRKN2JS15AutoRequireNoGCEP8JSStringPm")]
pub unsafe extern "C" fn JS_GetTwoByteStringCharsAndLength(
    _cx: *mut root::JSContext,
    _nogc: *const root::JS::AutoRequireNoGC,
    s: *mut root::JSString,
    length: *mut usize,
) -> *const u16 {
    match unsafe { cell_str(s) }.variant() {
        JsStrVariant::Utf16(w) => {
            unsafe { *length = w.len() };
            w.as_ptr()
        }
        JsStrVariant::Latin1(_) => crate::missing("JS_GetTwoByteStringCharsAndLength on a Latin-1 string"),
    }
}

#[unsafe(export_name = "_Z18JS_GetStringCharAtP9JSContextP8JSStringmPDs")]
pub unsafe extern "C" fn JS_GetStringCharAt(
    _cx: *mut root::JSContext,
    s: *mut root::JSString,
    index: usize,
    res: *mut u16,
) -> bool {
    match unsafe { cell_str(s) }.code_unit_at(index) {
        Some(c) => {
            unsafe { *res = c };
            true
        }
        None => false,
    }
}

#[unsafe(export_name = "_ZN4glue21GetLinearStringLengthEP14JSLinearString")]
pub unsafe extern "C" fn GetLinearStringLength(s: *mut root::JSLinearString) -> usize {
    unsafe { cell_str(s.cast()) }.len()
}

#[unsafe(export_name = "_ZN4glue21GetLinearStringCharAtEP14JSLinearStringm")]
pub unsafe extern "C" fn GetLinearStringCharAt(s: *mut root::JSLinearString, idx: usize) -> u16 {
    unsafe { cell_str(s.cast()) }.code_unit_at(idx).unwrap_or(0)
}

#[unsafe(export_name = "_Z21JS_EnsureLinearStringP9JSContextP8JSString")]
pub unsafe extern "C" fn JS_EnsureLinearString(_cx: *mut root::JSContext, s: *mut root::JSString) -> *mut root::JSLinearString {
    s.cast()
}

#[unsafe(export_name = "_ZN2JS6detail24StringToLinearStringSlowEP9JSContextP8JSString")]
pub unsafe extern "C" fn StringToLinearStringSlow(_cx: *mut root::JSContext, s: *mut root::JSString) -> *mut root::JSLinearString {
    s.cast()
}

#[unsafe(export_name = "_Z16JS_ConcatStringsP9JSContextN2JS6HandleIP8JSStringEES5_")]
pub unsafe extern "C" fn JS_ConcatStrings(
    _cx: *mut root::JSContext,
    left: root::JS::Handle<*mut root::JSString>,
    right: root::JS::Handle<*mut root::JSString>,
) -> *mut root::JSString {
    let (l, r) = unsafe { (string(*left.ptr), string(*right.ptr)) };
    str_ptr(&js_string!(&l, &r))
}

#[unsafe(export_name = "_Z17JS_CompareStringsP9JSContextP8JSStringS2_Pi")]
pub unsafe extern "C" fn JS_CompareStrings(
    _cx: *mut root::JSContext,
    a: *mut root::JSString,
    b: *mut root::JSString,
    result: *mut i32,
) -> bool {
    let (a, b) = unsafe { (cell_str(a), cell_str(b)) };
    unsafe { *result = a.cmp(b) as i32 };
    true
}

#[unsafe(export_name = "_Z20JS_StringEqualsAsciiP9JSContextP8JSStringPKcPb")]
pub unsafe extern "C" fn JS_StringEqualsAscii(
    _cx: *mut root::JSContext,
    s: *mut root::JSString,
    ascii: *const c_char,
    matched: *mut bool,
) -> bool {
    let want = unsafe { CStr::from_ptr(ascii) }.to_bytes();
    let s = unsafe { cell_str(s) };
    unsafe { *matched = s.len() == want.len() && s.iter().zip(want).all(|(a, &b)| a == u16::from(b)) };
    true
}

/// Calls `cb` with the string as NUL-terminated UTF-8 (lone surrogates replaced).
#[unsafe(export_name = "EncodeStringToUTF8")]
pub unsafe extern "C" fn EncodeStringToUTF8(
    _cx: *mut root::JSContext,
    s: root::JS::HandleString,
    cb: mozjs_sys::glue::EncodedStringCallback,
) {
    let s = unsafe { string(*s.ptr) }.to_std_string_lossy();
    let c = CString::new(s.replace('\0', "\u{FFFD}")).expect("no NUL left");
    unsafe { cb(c.as_ptr()) };
}

#[unsafe(export_name = "_ZN2JS18GetWellKnownSymbolEP9JSContextNS_10SymbolCodeE")]
pub unsafe extern "C" fn GetWellKnownSymbol(_cx: *mut root::JSContext, which: root::JS::SymbolCode) -> *mut root::JS::Symbol {
    sym_ptr(&well_known(which as usize))
}

#[unsafe(export_name = "_ZN2JS13GetSymbolCodeENS_6HandleIPNS_6SymbolEEE")]
pub unsafe extern "C" fn GetSymbolCode(s: root::JS::Handle<*mut root::JS::Symbol>) -> root::JS::SymbolCode {
    let s = unsafe { symbol(*s.ptr) };
    for code in 0..13 {
        if well_known(code) == s {
            // SAFETY: 0..13 are SymbolCode's well-known discriminants.
            return unsafe { std::mem::transmute::<u32, root::JS::SymbolCode>(code as u32) };
        }
    }
    root::JS::SymbolCode::UniqueSymbol
}

#[unsafe(export_name = "_ZN2JS20GetSymbolDescriptionEP9JSContextNS_6HandleIPNS_6SymbolEEE")]
pub unsafe extern "C" fn GetSymbolDescription(
    _cx: *mut root::JSContext,
    s: root::JS::Handle<*mut root::JS::Symbol>,
) -> *mut root::JSString {
    match unsafe { symbol(*s.ptr) }.description() {
        Some(d) => str_ptr(&d),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(export_name = "_ZN2JS9NewSymbolEP9JSContextNS_6HandleIP8JSStringEE")]
pub unsafe extern "C" fn NewSymbol(_cx: *mut root::JSContext, description: root::JS::Handle<*mut root::JSString>) -> *mut root::JS::Symbol {
    let d = unsafe { *description.ptr };
    let d = (!d.is_null()).then(|| unsafe { string(d) });
    match JsSymbol::new(d) {
        Some(s) => sym_ptr(&s),
        None => std::ptr::null_mut(),
    }
}

/// Atoms are strings like any other here.
#[unsafe(export_name = "_ZN4glue18AtomToLinearStringEP6JSAtom")]
pub unsafe extern "C" fn AtomToLinearString(atom: *mut root::JSAtom) -> *mut root::JSLinearString {
    atom.cast()
}

/// An array index: canonical decimal (no sign, no leading zero but "0") below 2^32 - 1.
fn array_index(units: &[u16]) -> Option<u32> {
    if units.is_empty() || units.len() > 10 || (units.len() > 1 && units[0] == u16::from(b'0')) {
        return None;
    }
    let mut n: u64 = 0;
    for &u in units {
        let d = u.checked_sub(u16::from(b'0')).filter(|d| *d <= 9)?;
        n = n * 10 + u64::from(d);
    }
    (n < u64::from(u32::MAX)).then_some(n as u32)
}

#[unsafe(export_name = "_ZN2js18StringIsArrayIndexEPK14JSLinearStringPj")]
pub unsafe extern "C" fn StringIsArrayIndex(s: *const root::JSLinearString, indexp: *mut u32) -> bool {
    let s = unsafe { string(s.cast_mut().cast()) };
    let units: Vec<u16> = s.iter().collect();
    array_index(&units).map(|i| unsafe { *indexp = i }).is_some()
}

#[unsafe(export_name = "_ZN2js18StringIsArrayIndexEPKDsjPj")]
pub unsafe extern "C" fn StringIsArrayIndex1(s: *const u16, length: u32, indexp: *mut u32) -> bool {
    let units = unsafe { std::slice::from_raw_parts(s, length as usize) };
    array_index(units).map(|i| unsafe { *indexp = i }).is_some()
}
