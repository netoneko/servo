/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): the rest of what Servo's bindings call at startup: functions
//! with reserved slots, set with an own descriptor, principals, dates, maps,
//! ids, vectors, and the hooks that have nothing to do here.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::Cell;
use std::ffi::CStr;
use std::os::raw::{c_char, c_uint, c_void};

use boa_engine::object::builtins::{JsArrayBuffer, JsDate, JsMap, JsPromise, JsRegExp, JsSet};
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::value::PreferredType;
use boa_engine::{js_string, JsObject, JsString, JsValue};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsid::{StringId, SymbolId};
use mozjs_sys::jsval::UndefinedValue;

use crate::exc::{ok, throw};
use crate::func::native;
use crate::prop::key;
use crate::proxy::desc_to_boa;
use crate::rt::cx;
use crate::val::{class_of, from_raw, obj, obj_ptr, str_ptr, string, to_raw};

fn cstr(p: *const c_char) -> JsString {
    if p.is_null() {
        return JsString::default();
    }
    JsString::from(&*unsafe { CStr::from_ptr(p) }.to_string_lossy())
}

// Functions with reserved slots: the slots are the cell's.

#[unsafe(export_name = "_ZN2js23NewFunctionWithReservedEP9JSContextPFbS1_jPN2JS5ValueEEjjPKc")]
pub unsafe extern "C" fn NewFunctionWithReserved(
    _cx: *mut root::JSContext,
    call: root::JSNative,
    nargs: c_uint,
    _flags: c_uint,
    name: *const c_char,
) -> *mut root::JSFunction {
    obj_ptr(&native(cstr(name), nargs, call, std::ptr::null(), false)).cast()
}

#[unsafe(export_name = "_ZN2js26DefineFunctionWithReservedEP9JSContextP8JSObjectPKcPFbS1_jPN2JS5ValueEEjj")]
pub unsafe extern "C" fn DefineFunctionWithReserved(
    _cx: *mut root::JSContext,
    o: *mut root::JSObject,
    name: *const c_char,
    call: root::JSNative,
    nargs: c_uint,
    attrs: c_uint,
) -> *mut root::JSFunction {
    let name = cstr(name);
    let f = native(name.clone(), nargs, call, std::ptr::null(), false);
    let desc = PropertyDescriptor::builder()
        .value(f.clone())
        .writable(attrs & root::JSPROP_READONLY as u32 == 0)
        .enumerable(attrs & root::JSPROP_ENUMERATE as u32 != 0)
        .configurable(attrs & root::JSPROP_PERMANENT as u32 == 0);
    match ok(unsafe { obj(o) }.define_property_or_throw(name, desc, &mut cx().boa)) {
        Some(_) => obj_ptr(&f).cast(),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(export_name = "_ZN2js25GetFunctionNativeReservedEP8JSObjectm")]
pub unsafe extern "C" fn GetFunctionNativeReserved(fun: *mut root::JSObject, which: usize) -> *const root::JS::Value {
    let slots = unsafe { crate::val::cell(fun) }.slots.borrow();
    match slots.get(which) {
        Some(v) => v,
        None => &UNDEFINED,
    }
}

static UNDEFINED: root::JS::Value = root::JS::Value { asBits_: (0x1FFF0u64 | root::JSValueType::JSVAL_TYPE_UNDEFINED as u64) << 47 };

#[unsafe(export_name = "_ZN2js25SetFunctionNativeReservedEP8JSObjectmRKN2JS5ValueE")]
pub unsafe extern "C" fn SetFunctionNativeReserved(fun: *mut root::JSObject, which: usize, v: *const root::JS::Value) {
    unsafe { crate::obj::JS_SetReservedSlot(fun, which as u32, v) }
}

// Property operations.

fn op(result: *mut root::JS::ObjectOpResult, done: bool, err: root::JSErrNum) -> bool {
    unsafe {
        (*result).code_ = if done { root::JS::ObjectOpResult_SpecialCodes::OkCode as usize } else { err as usize };
    }
    true
}

/// OrdinarySetWithOwnDescriptor: [[Set]] given the own descriptor already found.
#[unsafe(export_name = "_ZN4glue30SetPropertyIgnoringNamedGetterEP9JSContextN2JS6HandleIP8JSObjectEENS3_INS2_11PropertyKeyEEENS3_INS2_5ValueEEESA_PKNS3_INS2_18PropertyDescriptorEEERNS2_14ObjectOpResultE")]
pub unsafe extern "C" fn SetPropertyIgnoringNamedGetter(
    _cx: *mut root::JSContext,
    _o: root::JS::HandleObject,
    id: root::JS::HandleId,
    v: root::JS::HandleValue,
    receiver: root::JS::HandleValue,
    own: *const root::JS::Handle<root::JS::PropertyDescriptor>,
    result: *mut root::JS::ObjectOpResult,
) -> bool {
    let k = key(unsafe { &*id.ptr });
    let v = from_raw(unsafe { &*v.ptr });
    let receiver = from_raw(unsafe { &*receiver.ptr });
    let own = desc_to_boa(unsafe { &*(*own).ptr });
    let context = &mut cx().boa;
    if own.is_accessor_descriptor() {
        let Some(setter) = own.set().and_then(JsValue::as_callable) else {
            return op(result, false, root::JSErrNum::JSMSG_GETTER_ONLY);
        };
        return ok(setter.call(&receiver, &[v], context)).is_some() && op(result, true, root::JSErrNum::JSMSG_GETTER_ONLY);
    }
    if own.writable() == Some(false) {
        return op(result, false, root::JSErrNum::JSMSG_READ_ONLY);
    }
    let Some(r) = receiver.as_object() else { return op(result, false, root::JSErrNum::JSMSG_READ_ONLY) };
    let Some(existing) = ok(r.get_own_property_descriptor(&k, context)) else { return false };
    let desc = match existing {
        Some(e) if e.is_accessor_descriptor() || e.writable() == Some(false) => {
            return op(result, false, root::JSErrNum::JSMSG_READ_ONLY);
        }
        Some(_) => PropertyDescriptor::builder().value(v).build(),
        None => PropertyDescriptor::builder().value(v).writable(true).enumerable(true).configurable(true).build(),
    };
    match ok(r.define_own_property(&k, desc, context)) {
        Some(done) => op(result, done, root::JSErrNum::JSMSG_READ_ONLY),
        None => false,
    }
}

#[unsafe(export_name = "_Z23JS_ForwardSetPropertyToP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_5ValueEEES9_RNS1_14ObjectOpResultE")]
pub unsafe extern "C" fn JS_ForwardSetPropertyTo(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    v: root::JS::Handle<root::JS::Value>,
    receiver: root::JS::Handle<root::JS::Value>,
    result: *mut root::JS::ObjectOpResult,
) -> bool {
    let (k, v, r) = unsafe { (key(&*id.ptr), from_raw(&*v.ptr), from_raw(&*receiver.ptr)) };
    match ok(unsafe { obj(*o.ptr) }.set_with_receiver(k, v, r, &mut cx().boa)) {
        Some(done) => op(result, done, root::JSErrNum::JSMSG_READ_ONLY),
        None => false,
    }
}

#[unsafe(export_name = "_Z28JS_AlreadyHasOwnPropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEEPb")]
pub unsafe extern "C" fn JS_AlreadyHasOwnPropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    found: *mut bool,
) -> bool {
    let r = unsafe { obj(*o.ptr) }.get_own_property_descriptor(&key(unsafe { &*id.ptr }), &mut cx().boa);
    ok(r).map(|d| unsafe { *found = d.is_some() }).is_some()
}

#[unsafe(export_name = "_Z19JS_DefineUCPropertyP9JSContextN2JS6HandleIP8JSObjectEEPKDsmNS2_INS1_5ValueEEEj")]
pub unsafe extern "C" fn JS_DefineUCProperty2(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const u16,
    len: usize,
    value: root::JS::Handle<root::JS::Value>,
    attrs: c_uint,
) -> bool {
    let name = JsString::from(unsafe { std::slice::from_raw_parts(name, len) });
    let desc = PropertyDescriptor::builder()
        .value(from_raw(unsafe { &*value.ptr }))
        .writable(attrs & root::JSPROP_READONLY as u32 == 0)
        .enumerable(attrs & root::JSPROP_ENUMERATE as u32 != 0)
        .configurable(attrs & root::JSPROP_PERMANENT as u32 == 0);
    ok(unsafe { obj(*o.ptr) }.define_property_or_throw(name, desc, &mut cx().boa)).is_some()
}

#[unsafe(export_name = "_Z24JS_SetImmutablePrototypeP9JSContextN2JS6HandleIP8JSObjectEEPb")]
pub unsafe extern "C" fn JS_SetImmutablePrototype(_cx: *mut root::JSContext, _o: root::JS::HandleObject, ok: *mut bool) -> bool {
    unsafe { *ok = true };
    true
}

#[unsafe(export_name = "_ZN2js14GetObjectProtoEP9JSContextN2JS6HandleIP8JSObjectEENS2_13MutableHandleIS5_EE")]
pub unsafe extern "C" fn GetObjectProto(_cx: *mut root::JSContext, o: root::JS::HandleObject, proto: root::JS::MutableHandleObject) -> bool {
    let p = unsafe { obj(*o.ptr) }.prototype();
    unsafe { *proto.ptr = p.as_ref().map_or(std::ptr::null_mut(), obj_ptr) };
    true
}

#[unsafe(export_name = "_ZN2js18GetStaticPrototypeEP8JSObject")]
pub unsafe extern "C" fn GetStaticPrototype(o: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { obj(o) }.prototype().as_ref().map_or(std::ptr::null_mut(), obj_ptr)
}

#[unsafe(export_name = "_ZN2JS14SetArrayLengthEP9JSContextNS_6HandleIP8JSObjectEEj")]
pub unsafe extern "C" fn SetArrayLength(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, length: u32) -> bool {
    ok(unsafe { obj(*o.ptr) }.set(js_string!("length"), length, true, &mut cx().boa)).is_some()
}

// Values.

#[unsafe(export_name = "_ZN2JS11ToPrimitiveEP9JSContextNS_6HandleIP8JSObjectEE6JSTypeNS_13MutableHandleINS_5ValueEEE")]
pub unsafe extern "C" fn ToPrimitive(
    _cx: *mut root::JSContext,
    o: root::JS::HandleObject,
    hint: root::JSType,
    vp: root::JS::MutableHandleValue,
) -> bool {
    let hint = match hint {
        root::JSType::JSTYPE_STRING => PreferredType::String,
        root::JSType::JSTYPE_NUMBER => PreferredType::Number,
        _ => PreferredType::Default,
    };
    let v: JsValue = unsafe { obj(*o.ptr) }.into();
    ok(v.to_primitive(&mut cx().boa, hint)).map(|p| unsafe { *vp.ptr = to_raw(&p) }).is_some()
}

#[unsafe(export_name = "_Z16JS_ValueToSourceP9JSContextN2JS6HandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_ValueToSource(_cx: *mut root::JSContext, v: root::JS::Handle<root::JS::Value>) -> *mut root::JSString {
    let v = from_raw(unsafe { &*v.ptr });
    let s = match v.as_string() {
        Some(s) => JsString::from(format!("{:?}", s.to_std_string_escaped()).as_str()),
        None => match ok(v.to_string(&mut cx().boa)) {
            Some(s) => s,
            None => return std::ptr::null_mut(),
        },
    };
    str_ptr(&s)
}

#[unsafe(export_name = "_Z18JS_ValueToFunctionP9JSContextN2JS6HandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_ValueToFunction(_cx: *mut root::JSContext, v: root::JS::HandleValue) -> *mut root::JSFunction {
    match from_raw(unsafe { &*v.ptr }).as_callable() {
        Some(f) => obj_ptr(&f).cast(),
        None => {
            throw(boa_engine::JsNativeError::typ().with_message("not a function").into());
            std::ptr::null_mut()
        }
    }
}

#[unsafe(export_name = "_Z16JS_GetFunctionIdP9JSContextN2JS6HandleIP10JSFunctionEENS1_13MutableHandleIP8JSStringEE")]
pub unsafe extern "C" fn JS_GetFunctionId(
    _cx: *mut root::JSContext,
    f: root::JS::Handle<*mut root::JSFunction>,
    name: root::JS::MutableHandle<*mut root::JSString>,
) -> bool {
    let n = ok(unsafe { obj((*f.ptr).cast()) }.get(js_string!("name"), &mut cx().boa));
    let Some(n) = n else { return false };
    unsafe { *name.ptr = n.as_string().map_or(std::ptr::null_mut(), |s| str_ptr(&s)) };
    true
}

#[unsafe(export_name = "_Z23JS_GetFunctionDisplayIdP9JSContextN2JS6HandleIP10JSFunctionEENS1_13MutableHandleIP8JSStringEE")]
pub unsafe extern "C" fn JS_GetFunctionDisplayId(
    c: *mut root::JSContext,
    f: root::JS::Handle<*mut root::JSFunction>,
    name: root::JS::MutableHandle<*mut root::JSString>,
) -> bool {
    unsafe { JS_GetFunctionId(c, f, name) }
}

#[unsafe(export_name = "_Z19JS_GetFunctionArityP10JSFunction")]
pub unsafe extern "C" fn JS_GetFunctionArity(f: *mut root::JSFunction) -> u16 {
    let n = unsafe { obj(f.cast()) }.get(js_string!("length"), &mut cx().boa);
    n.ok().and_then(|v| v.as_number()).map_or(0, |n| n as u16)
}

#[unsafe(export_name = "_Z15JS_IsIdentifierP9JSContextN2JS6HandleIP8JSStringEEPb")]
pub unsafe extern "C" fn JS_IsIdentifier(_cx: *mut root::JSContext, s: root::JS::HandleString, is: *mut bool) -> bool {
    let s = unsafe { string(*s.ptr) }.to_std_string_escaped();
    let mut chars = s.chars();
    let first = chars.next().is_some_and(|c| c == '$' || c == '_' || c.is_alphabetic());
    unsafe { *is = first && chars.all(|c| c == '$' || c == '_' || c.is_alphanumeric()) };
    true
}

#[unsafe(export_name = "_Z19JS_AtomizeUCStringNP9JSContextPKDsm")]
pub unsafe extern "C" fn JS_AtomizeUCStringN(_cx: *mut root::JSContext, s: *const u16, len: usize) -> *mut root::JSString {
    str_ptr(&JsString::from(unsafe { std::slice::from_raw_parts(s, len) }))
}

#[unsafe(export_name = "_ZN2js17IsArgumentsObjectEN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn IsArgumentsObject(_o: root::JS::HandleObject) -> bool {
    false
}

#[unsafe(export_name = "_ZN2JS15GetBuiltinClassEP9JSContextNS_6HandleIP8JSObjectEEPN2js7ESClassE")]
pub unsafe extern "C" fn GetBuiltinClass(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, cls: *mut root::js::ESClass) -> bool {
    use root::js::ESClass as C;
    let o = unsafe { obj(*o.ptr) };
    let c = if o.is_array() {
        C::Array
    } else if JsDate::from_object(o.clone()).is_ok() {
        C::Date
    } else if JsRegExp::from_object(o.clone()).is_ok() {
        C::RegExp
    } else if JsMap::from_object(o.clone()).is_ok() {
        C::Map
    } else if JsSet::from_object(o.clone()).is_ok() {
        C::Set
    } else if JsPromise::from_object(o.clone()).is_ok() {
        C::Promise
    } else if JsArrayBuffer::from_object(o.clone()).is_ok() {
        C::ArrayBuffer
    } else if o.is_callable() {
        C::Function
    } else if o.is::<boa_engine::builtins::error::Error>() {
        C::Error
    } else {
        C::Other
    };
    unsafe { *cls = c };
    true
}

// Dates.

#[unsafe(export_name = "_ZN2JS12ObjectIsDateEP9JSContextNS_6HandleIP8JSObjectEEPb")]
pub unsafe extern "C" fn ObjectIsDate(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, is: *mut bool) -> bool {
    unsafe { *is = JsDate::from_object(obj(*o.ptr)).is_ok() };
    true
}

#[unsafe(export_name = "_ZN2js21DateGetMsecSinceEpochEP9JSContextN2JS6HandleIP8JSObjectEEPd")]
pub unsafe extern "C" fn DateGetMsecSinceEpoch(_cx: *mut root::JSContext, o: root::JS::HandleObject, ms: *mut f64) -> bool {
    let Ok(d) = JsDate::from_object(unsafe { obj(*o.ptr) }) else { return false };
    ok(d.get_time(&mut cx().boa)).map(|t| unsafe { *ms = t.to_number(&mut cx().boa).unwrap_or(f64::NAN) }).is_some()
}

#[unsafe(export_name = "_ZN2JS13NewDateObjectEP9JSContextNS_11ClippedTimeE")]
pub unsafe extern "C" fn NewDateObject(_cx: *mut root::JSContext, t: root::JS::ClippedTime) -> *mut root::JSObject {
    let context = &mut cx().boa;
    let ctor = context.intrinsics().constructors().date().constructor();
    ok(ctor.construct(&[t.t.into()], None, context)).map_or(std::ptr::null_mut(), |o| obj_ptr(&o))
}

// Maps and sets (maplike/setlike).

#[unsafe(export_name = "_ZN2JS7MapSizeEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn MapSize(_cx: *mut root::JSContext, o: root::JS::HandleObject) -> u32 {
    JsMap::from_object(unsafe { obj(*o.ptr) })
        .ok()
        .and_then(|m| m.get_size(&mut cx().boa).ok())
        .and_then(|v| v.as_number())
        .map_or(0, |n| n as u32)
}

#[unsafe(export_name = "_ZN2JS7SetSizeEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn SetSize(_cx: *mut root::JSContext, o: root::JS::HandleObject) -> u32 {
    JsSet::from_object(unsafe { obj(*o.ptr) }).map_or(0, |s| s.size() as u32)
}

#[unsafe(export_name = "_ZN2JS10MapEntriesEP9JSContextNS_6HandleIP8JSObjectEENS_13MutableHandleINS_5ValueEEE")]
pub unsafe extern "C" fn MapEntries(_cx: *mut root::JSContext, o: root::JS::HandleObject, rval: root::JS::MutableHandleValue) -> bool {
    let Ok(m) = JsMap::from_object(unsafe { obj(*o.ptr) }) else { return false };
    ok(m.entries(&mut cx().boa)).map(|it| unsafe { *rval.ptr = to_raw(&JsValue::from(JsObject::from(it))) }).is_some()
}

// Principals: an opaque box holding the embedder's data.

struct Principals {
    _callbacks: *const mozjs_sys::glue::JSPrincipalsCallbacks,
    private: *mut c_void,
}

#[unsafe(export_name = "CreateRustJSPrincipals")]
pub unsafe extern "C" fn CreateRustJSPrincipals(callbacks: *const mozjs_sys::glue::JSPrincipalsCallbacks, private: *mut c_void) -> *mut root::JSPrincipals {
    Box::into_raw(Box::new(Principals { _callbacks: callbacks, private })).cast()
}

#[unsafe(export_name = "GetRustJSPrincipalsPrivate")]
pub unsafe extern "C" fn GetRustJSPrincipalsPrivate(p: *mut root::JSPrincipals) -> *mut c_void {
    if p.is_null() { std::ptr::null_mut() } else { unsafe { (*p.cast::<Principals>()).private } }
}

/// Principals are held for the process: never freed.
#[unsafe(export_name = "DestroyRustJSPrincipals")]
pub unsafe extern "C" fn DestroyRustJSPrincipals(_p: *mut root::JSPrincipals) {}

#[unsafe(export_name = "_Z17JS_HoldPrincipalsP12JSPrincipals")]
pub unsafe extern "C" fn JS_HoldPrincipals(_p: *mut root::JSPrincipals) {}

#[unsafe(export_name = "_Z17JS_DropPrincipalsP9JSContextP12JSPrincipals")]
pub unsafe extern "C" fn JS_DropPrincipals(_cx: *mut root::JSContext, _p: *mut root::JSPrincipals) {}

#[unsafe(export_name = "_Z23JS_SetTrustedPrincipalsP9JSContextP12JSPrincipals")]
pub unsafe extern "C" fn JS_SetTrustedPrincipals(_cx: *mut root::JSContext, _p: *mut root::JSPrincipals) {}

// Callers, globals and windows.

thread_local! {
    static CURRENT_GLOBAL: Cell<*mut root::JSObject> = const { Cell::new(std::ptr::null_mut()) };
}

#[unsafe(export_name = "_ZN2JS13CurrentGlobalEP9JSContext")]
pub unsafe extern "C" fn CurrentGlobal(c: *mut root::JSContext) -> *const *mut root::JSObject {
    let g = unsafe { crate::realm::CurrentGlobalOrNull(c) };
    CURRENT_GLOBAL.with(|cell| {
        cell.set(g);
        cell.as_ptr().cast_const()
    })
}

#[unsafe(export_name = "_ZN2JS23GetScriptedCallerGlobalEP9JSContext")]
pub unsafe extern "C" fn GetScriptedCallerGlobal(c: *mut root::JSContext) -> *mut root::JSObject {
    unsafe { crate::realm::CurrentGlobalOrNull(c) }
}

#[unsafe(export_name = "_ZN2JS18HideScriptedCallerEP9JSContext")]
pub unsafe extern "C" fn HideScriptedCaller(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_ZN2JS20UnhideScriptedCallerEP9JSContext")]
pub unsafe extern "C" fn UnhideScriptedCaller(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "JS_GetScriptedCallerPrivate")]
pub unsafe extern "C" fn JS_GetScriptedCallerPrivate(_cx: *mut root::JSContext, dest: root::JS::MutableHandleValue) {
    unsafe { *dest.ptr = UndefinedValue() };
}

#[unsafe(export_name = "DescribeScriptedCaller")]
pub unsafe extern "C" fn DescribeScriptedCaller(
    _cx: *mut root::JSContext,
    _callback: mozjs_sys::glue::StringCallback,
    _target: *mut c_void,
    _line: *mut u32,
    _col: *mut u32,
) -> bool {
    false
}

#[unsafe(export_name = "_ZN2js13IsWindowProxyEP8JSObject")]
pub unsafe extern "C" fn IsWindowProxy(o: *mut root::JSObject) -> bool {
    let c = unsafe { GetWindowProxyClass() };
    !c.is_null() && unsafe { class_of(o) } == c
}

#[unsafe(export_name = "GetWindowProxyClass")]
pub unsafe extern "C" fn GetWindowProxyClass() -> *const root::JSClass {
    crate::proxy::window_proxy_class()
}

// Ids.

#[unsafe(export_name = "RUST_JSID_TO_STRING")]
pub unsafe extern "C" fn RUST_JSID_TO_STRING(id: root::JS::HandleId) -> *mut root::JSString {
    unsafe { (*id.ptr).to_string() }
}

#[unsafe(export_name = "RUST_SYMBOL_TO_JSID")]
pub unsafe extern "C" fn RUST_SYMBOL_TO_JSID(sym: *mut root::JS::Symbol, id: root::JS::MutableHandleId) {
    unsafe { *id.ptr = SymbolId(sym) };
}

#[unsafe(export_name = "RUST_JSID_IS_VOID")]
pub unsafe extern "C" fn RUST_JSID_IS_VOID(id: root::JS::HandleId) -> bool {
    unsafe { (*id.ptr).is_void() }
}

#[unsafe(export_name = "RUST_INTERNED_STRING_TO_JSID")]
pub unsafe extern "C" fn RUST_INTERNED_STRING_TO_JSID(_cx: *mut root::JSContext, s: *mut root::JSString, id: root::JS::MutableHandleId) {
    // An index-like string is an int id in SpiderMonkey.
    let k = PropertyKey::from(unsafe { string(s) });
    unsafe { *id.ptr = if matches!(k, PropertyKey::Index(_)) { crate::prop::id(&k) } else { StringId(s) } };
}

// Object vectors: a `Vec<*mut JSObject>`.

#[unsafe(export_name = "CreateRootedObjectVector")]
pub unsafe extern "C" fn CreateRootedObjectVector(_cx: *mut root::JSContext) -> *mut root::JS::PersistentRootedObjectVector {
    Box::into_raw(Box::new(Vec::<*mut root::JSObject>::new())).cast()
}

#[unsafe(export_name = "GetObjectVectorAddress")]
pub unsafe extern "C" fn GetObjectVectorAddress(v: *mut root::JS::PersistentRootedObjectVector) -> *mut c_void {
    v.cast()
}

#[unsafe(export_name = "AppendToRootedObjectVector")]
pub unsafe extern "C" fn AppendToRootedObjectVector(v: *mut root::JS::PersistentRootedObjectVector, o: *mut root::JSObject) -> bool {
    unsafe { (*v.cast::<Vec<*mut root::JSObject>>()).push(o) };
    true
}

#[unsafe(export_name = "DeleteRootedObjectVector")]
pub unsafe extern "C" fn DeleteRootedObjectVector(v: *mut root::JS::PersistentRootedObjectVector) {
    drop(unsafe { Box::from_raw(v.cast::<Vec<*mut root::JSObject>>()) });
}

// Options, memory and hooks with nothing to do.

#[unsafe(export_name = "_ZN4glue18JS_NewRealmOptionsEv")]
pub unsafe extern "C" fn JS_NewRealmOptions() -> *mut root::JS::RealmOptions {
    Box::into_raw(Box::new(unsafe { std::mem::zeroed::<root::JS::RealmOptions>() }))
}

#[unsafe(export_name = "_ZN4glue18DeleteRealmOptionsEPN2JS12RealmOptionsE")]
pub unsafe extern "C" fn DeleteRealmOptions(o: *mut root::JS::RealmOptions) {
    drop(unsafe { Box::from_raw(o) });
}

#[unsafe(export_name = "_Z9JS_mallocP9JSContextm")]
pub unsafe extern "C" fn JS_malloc(_cx: *mut root::JSContext, n: usize) -> *mut c_void {
    unsafe { libc::malloc(n) }
}

#[unsafe(export_name = "_Z23JS_AddInterruptCallbackP9JSContextPFbS0_E")]
pub unsafe extern "C" fn JS_AddInterruptCallback(_cx: *mut root::JSContext, _cb: root::JSInterruptCallback) -> bool {
    true
}

#[unsafe(export_name = "_Z27JS_RequestInterruptCallbackP9JSContext")]
pub unsafe extern "C" fn JS_RequestInterruptCallback(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_Z34JS_RequestInterruptCallbackCanWaitP9JSContext")]
pub unsafe extern "C" fn JS_RequestInterruptCallbackCanWait(_cx: *mut root::JSContext) {}

#[unsafe(export_name = "_Z23JS_DefineDebuggerObjectP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_DefineDebuggerObject(_cx: *mut root::JSContext, _o: root::JS::HandleObject) -> bool {
    true
}

#[unsafe(export_name = "_ZN2JS37SetPromiseUserInputEventHandlingStateENS_6HandleIP8JSObjectEENS_34PromiseUserInputEventHandlingStateE")]
pub unsafe extern "C" fn SetPromiseUserInputEventHandlingState(
    _p: root::JS::HandleObject,
    _s: root::JS::PromiseUserInputEventHandlingState,
) -> bool {
    true
}

#[unsafe(export_name = "_ZN2JS19SetNativeStackQuotaEPN2js15FrontendContextEm")]
pub unsafe extern "C" fn SetNativeStackQuota(_fc: *mut root::JS::FrontendContext, _s: root::JS::NativeStackSize) {}

#[unsafe(export_name = "_ZN2JS23ThreadStackQuotaForSizeEm")]
pub unsafe extern "C" fn ThreadStackQuotaForSize(s: usize) -> root::JS::NativeStackSize {
    s as root::JS::NativeStackSize
}

#[unsafe(export_name = "DeleteWrapperProxyHandler")]
pub unsafe extern "C" fn DeleteWrapperProxyHandler(_h: *const c_void) {}

#[unsafe(export_name = "_ZN2JS18GCTraceKindToAsciiENS_9TraceKindE")]
pub unsafe extern "C" fn GCTraceKindToAscii(_k: root::JS::TraceKind) -> *const c_char {
    c"Object".as_ptr()
}

/// No error reports: Servo then reports the exception value itself.
#[unsafe(export_name = "_Z21JS_ErrorFromExceptionP9JSContextN2JS6HandleIP8JSObjectEERNS1_19BorrowedErrorReportE")]
pub unsafe extern "C" fn JS_ErrorFromException(
    _cx: *mut root::JSContext,
    _o: root::JS::HandleObject,
    _report: *mut root::JS::BorrowedErrorReport,
) -> bool {
    false
}

/// No saved frames: Servo treats a null stack as "no stack".
#[unsafe(export_name = "_ZN2JS19CaptureCurrentStackEP9JSContextNS_13MutableHandleIP8JSObjectEEON7mozilla7VariantIJNS_9AllFramesENS_9MaxFramesENS_18FirstSubsumedFrameEEEENS_6HandleIS4_EE")]
pub unsafe extern "C" fn CaptureCurrentStack(
    _cx: *mut root::JSContext,
    stack: root::JS::MutableHandleObject,
    _capture: *mut root::JS::StackCapture,
    _start_after: root::JS::HandleObject,
) -> bool {
    unsafe { *stack.ptr = std::ptr::null_mut() };
    true
}

/// Copy every own property of `src` onto `dst`, descriptors and all (Servo's unforgeable members).
#[unsafe(export_name = "_Z49JS_InitializePropertiesFromCompatibleNativeObjectP9JSContextN2JS6HandleIP8JSObjectEES5_")]
pub unsafe extern "C" fn JS_InitializePropertiesFromCompatibleNativeObject(
    _cx: *mut root::JSContext,
    dst: root::JS::HandleObject,
    src: root::JS::HandleObject,
) -> bool {
    let (dst, src) = unsafe { (obj(*dst.ptr), obj(*src.ptr)) };
    let context = &mut cx().boa;
    let Some(keys) = ok(src.own_property_keys(context)) else { return false };
    for k in keys {
        let Some(desc) = ok(src.get_own_property_descriptor(&k, context)) else { return false };
        if let Some(desc) = desc
            && ok(dst.define_property_or_throw(k, desc, context)).is_none()
        {
            return false;
        }
    }
    true
}
