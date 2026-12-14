/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): property keys and the property operations on objects.
//!
//! A `jsid` is an int, a string or a symbol (tagged pointer, see mozjs_sys's
//! `jsid`); it maps to Boa's `PropertyKey` both ways. Every operation reports
//! failure SpiderMonkey's way: `false` with the exception pending.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::ffi::CStr;
use std::os::raw::c_char;

use boa_engine::object::IntegrityLevel;
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::{js_string, JsObject, JsString, JsValue};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsid::{IntId, StringId, SymbolId};

use crate::exc::ok;
use crate::func::native;
use crate::realm::{cell, current_raw};
use crate::rt::cx;
use crate::val::{from_raw, obj, obj_ptr, realm_of, str_ptr, string, sym_ptr, symbol, to_raw};

pub fn key(id: &root::jsid) -> PropertyKey {
    if id.is_int() {
        PropertyKey::from(id.to_int() as u32)
    } else if id.is_string() {
        PropertyKey::from(unsafe { string(id.to_string()) })
    } else if id.is_symbol() {
        PropertyKey::from(unsafe { symbol(id.to_symbol()) })
    } else {
        PropertyKey::from(JsString::default())
    }
}

pub fn id(key: &PropertyKey) -> root::jsid {
    match key {
        PropertyKey::Index(i) if i.get() <= i32::MAX as u32 => IntId(i.get() as i32),
        PropertyKey::Index(i) => StringId(str_ptr(&JsString::from(i.get().to_string().as_str()))),
        PropertyKey::String(s) => StringId(str_ptr(s)),
        PropertyKey::Symbol(s) => SymbolId(sym_ptr(s)),
    }
}

unsafe fn name_key(name: *const c_char) -> PropertyKey {
    PropertyKey::from(JsString::from(&*unsafe { CStr::from_ptr(name) }.to_string_lossy()))
}

unsafe fn target(o: root::JS::Handle<*mut root::JSObject>) -> JsObject {
    unsafe { obj(*o.ptr) }
}

fn data(value: JsValue, attrs: u32) -> PropertyDescriptor {
    PropertyDescriptor::builder()
        .value(value)
        .writable(attrs & root::JSPROP_READONLY as u32 == 0)
        .enumerable(attrs & root::JSPROP_ENUMERATE as u32 != 0)
        .configurable(attrs & root::JSPROP_PERMANENT as u32 == 0)
        .build()
}

fn define(o: &JsObject, key: PropertyKey, desc: PropertyDescriptor) -> bool {
    ok(o.define_property_or_throw(key, desc, &mut cx().boa)).is_some()
}

fn accessor(getter: Option<JsObject>, setter: Option<JsObject>, attrs: u32) -> PropertyDescriptor {
    let mut b = PropertyDescriptor::builder()
        .enumerable(attrs & root::JSPROP_ENUMERATE as u32 != 0)
        .configurable(attrs & root::JSPROP_PERMANENT as u32 == 0);
    if let Some(g) = getter {
        b = b.get(g);
    }
    if let Some(s) = setter {
        b = b.set(s);
    }
    b.build()
}

fn nonnull(p: *mut root::JSObject) -> Option<JsObject> {
    (!p.is_null()).then(|| unsafe { obj(p) })
}

fn native_accessor(name: &PropertyKey, getter: root::JSNative, setter: root::JSNative, attrs: u32) -> PropertyDescriptor {
    let n = JsString::from(name.to_string().as_str());
    let g = getter.map(|_| native(JsString::concat(js_string!("get ").as_str(), n.as_str()), 0, getter, std::ptr::null(), false));
    let s = setter.map(|_| native(JsString::concat(js_string!("set ").as_str(), n.as_str()), 1, setter, std::ptr::null(), false));
    accessor(g, s, attrs)
}

// JS_DefineProperty overloads: by name, with a value, natives, accessor objects,
// an object, a string or an int.

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcNS2_INS1_5ValueEEEj")]
pub unsafe extern "C" fn JS_DefineProperty(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    value: root::JS::Handle<root::JS::Value>,
    attrs: u32,
) -> bool {
    unsafe { define(&target(o), name_key(name), data(from_raw(&*value.ptr), attrs)) }
}

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcPFbS0_jPNS1_5ValueEESB_j")]
pub unsafe extern "C" fn JS_DefineProperty1(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    getter: root::JSNative,
    setter: root::JSNative,
    attrs: u32,
) -> bool {
    let k = unsafe { name_key(name) };
    let d = native_accessor(&k, getter, setter, attrs);
    unsafe { define(&target(o), k, d) }
}

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcS5_S5_j")]
pub unsafe extern "C" fn JS_DefineProperty2(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    getter: root::JS::Handle<*mut root::JSObject>,
    setter: root::JS::Handle<*mut root::JSObject>,
    attrs: u32,
) -> bool {
    let d = accessor(nonnull(unsafe { *getter.ptr }), nonnull(unsafe { *setter.ptr }), attrs);
    unsafe { define(&target(o), name_key(name), d) }
}

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcS5_j")]
pub unsafe extern "C" fn JS_DefineProperty3(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    value: root::JS::Handle<*mut root::JSObject>,
    attrs: u32,
) -> bool {
    let v = nonnull(unsafe { *value.ptr }).map_or(JsValue::null(), JsValue::from);
    unsafe { define(&target(o), name_key(name), data(v, attrs)) }
}

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcNS2_IP8JSStringEEj")]
pub unsafe extern "C" fn JS_DefineProperty4(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    value: root::JS::Handle<*mut root::JSString>,
    attrs: u32,
) -> bool {
    let v = JsValue::from(unsafe { string(*value.ptr) });
    unsafe { define(&target(o), name_key(name), data(v, attrs)) }
}

#[unsafe(export_name = "_Z17JS_DefinePropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcij")]
pub unsafe extern "C" fn JS_DefineProperty5(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    value: i32,
    attrs: u32,
) -> bool {
    unsafe { define(&target(o), name_key(name), data(value.into(), attrs)) }
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_5ValueEEEj")]
pub unsafe extern "C" fn JS_DefinePropertyById2(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    value: root::JS::Handle<root::JS::Value>,
    attrs: u32,
) -> bool {
    unsafe { define(&target(o), key(&*id.ptr), data(from_raw(&*value.ptr), attrs)) }
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEEPFbS0_jPNS1_5ValueEESB_j")]
pub unsafe extern "C" fn JS_DefinePropertyById3(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    getter: root::JSNative,
    setter: root::JSNative,
    attrs: u32,
) -> bool {
    let k = key(unsafe { &*id.ptr });
    let d = native_accessor(&k, getter, setter, attrs);
    unsafe { define(&target(o), k, d) }
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEES5_S5_j")]
pub unsafe extern "C" fn JS_DefinePropertyById4(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    getter: root::JS::Handle<*mut root::JSObject>,
    setter: root::JS::Handle<*mut root::JSObject>,
    attrs: u32,
) -> bool {
    let d = accessor(nonnull(unsafe { *getter.ptr }), nonnull(unsafe { *setter.ptr }), attrs);
    unsafe { define(&target(o), key(&*id.ptr), d) }
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEES5_j")]
pub unsafe extern "C" fn JS_DefinePropertyById5(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    value: root::JS::Handle<*mut root::JSObject>,
    attrs: u32,
) -> bool {
    let v = nonnull(unsafe { *value.ptr }).map_or(JsValue::null(), JsValue::from);
    unsafe { define(&target(o), key(&*id.ptr), data(v, attrs)) }
}

#[unsafe(export_name = "_Z14JS_GetPropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcNS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_GetProperty(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    vp: root::JS::MutableHandleValue,
) -> bool {
    let r = unsafe { target(o).get(name_key(name), &mut cx().boa) };
    ok(r).map(|v| unsafe { *vp.ptr = to_raw(&v) }).is_some()
}

#[unsafe(export_name = "_Z18JS_GetPropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_GetPropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    vp: root::JS::MutableHandleValue,
) -> bool {
    let r = unsafe { target(o).get(key(&*id.ptr), &mut cx().boa) };
    ok(r).map(|v| unsafe { *vp.ptr = to_raw(&v) }).is_some()
}

#[unsafe(export_name = "_Z23JS_ForwardGetPropertyToP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_5ValueEEENS1_13MutableHandleIS8_EE")]
pub unsafe extern "C" fn JS_ForwardGetPropertyTo(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    receiver: root::JS::Handle<root::JS::Value>,
    vp: root::JS::MutableHandleValue,
) -> bool {
    // Boa's [[Get]] with a receiver is crate-private; a getter found on `o` sees
    // `o` as `this` rather than `receiver`.
    let _ = receiver;
    let r = unsafe { target(o).get(key(&*id.ptr), &mut cx().boa) };
    ok(r).map(|v| unsafe { *vp.ptr = to_raw(&v) }).is_some()
}

#[unsafe(export_name = "_Z14JS_SetPropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcNS2_INS1_5ValueEEE")]
pub unsafe extern "C" fn JS_SetProperty(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    v: root::JS::Handle<root::JS::Value>,
) -> bool {
    let v = from_raw(unsafe { &*v.ptr });
    ok(unsafe { target(o).set(name_key(name), v, true, &mut cx().boa) }).is_some()
}

#[unsafe(export_name = "_Z18JS_SetPropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_5ValueEEE")]
pub unsafe extern "C" fn JS_SetPropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    v: root::JS::Handle<root::JS::Value>,
) -> bool {
    let v = from_raw(unsafe { &*v.ptr });
    ok(unsafe { target(o).set(key(&*id.ptr), v, true, &mut cx().boa) }).is_some()
}

#[unsafe(export_name = "_Z14JS_HasPropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcPb")]
pub unsafe extern "C" fn JS_HasProperty(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    found: *mut bool,
) -> bool {
    let r = unsafe { target(o).has_property(name_key(name), &mut cx().boa) };
    ok(r).map(|b| unsafe { *found = b }).is_some()
}

#[unsafe(export_name = "_Z18JS_HasPropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEEPb")]
pub unsafe extern "C" fn JS_HasPropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    found: *mut bool,
) -> bool {
    let r = unsafe { target(o).has_property(key(&*id.ptr), &mut cx().boa) };
    ok(r).map(|b| unsafe { *found = b }).is_some()
}

#[unsafe(export_name = "_Z17JS_HasOwnPropertyP9JSContextN2JS6HandleIP8JSObjectEEPKcPb")]
pub unsafe extern "C" fn JS_HasOwnProperty(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    found: *mut bool,
) -> bool {
    let r = unsafe { target(o).has_own_property(name_key(name), &mut cx().boa) };
    ok(r).map(|b| unsafe { *found = b }).is_some()
}

#[unsafe(export_name = "_Z21JS_HasOwnPropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEEPb")]
pub unsafe extern "C" fn JS_HasOwnPropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    found: *mut bool,
) -> bool {
    let r = unsafe { target(o).has_own_property(key(&*id.ptr), &mut cx().boa) };
    ok(r).map(|b| unsafe { *found = b }).is_some()
}

#[unsafe(export_name = "_Z21JS_DeletePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEERNS1_14ObjectOpResultE")]
pub unsafe extern "C" fn JS_DeletePropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    id: root::JS::Handle<root::jsid>,
    result: *mut root::JS::ObjectOpResult,
) -> bool {
    let r = unsafe { target(o).delete_property_or_throw(key(&*id.ptr), &mut cx().boa) };
    ok(r)
        .map(|deleted| unsafe {
            (*result).code_ = if deleted { root::JS::ObjectOpResult_SpecialCodes::OkCode as usize } else { root::JSErrNum::JSMSG_CANT_DELETE as usize };
        })
        .is_some()
}

#[unsafe(export_name = "_Z15JS_GetPrototypeP9JSContextN2JS6HandleIP8JSObjectEENS1_13MutableHandleIS4_EE")]
pub unsafe extern "C" fn JS_GetPrototype(
    _cx: *mut root::JSContext,
    o: root::JS::HandleObject,
    result: root::JS::MutableHandleObject,
) -> bool {
    let p = unsafe { obj(*o.ptr) }.prototype();
    unsafe { *result.ptr = p.as_ref().map_or(std::ptr::null_mut(), obj_ptr) };
    true
}

#[unsafe(export_name = "_Z15JS_SetPrototypeP9JSContextN2JS6HandleIP8JSObjectEES5_")]
pub unsafe extern "C" fn JS_SetPrototype(
    _cx: *mut root::JSContext,
    o: root::JS::HandleObject,
    proto: root::JS::HandleObject,
) -> bool {
    unsafe { obj(*o.ptr) }.set_prototype(nonnull(unsafe { *proto.ptr }));
    true
}

#[unsafe(export_name = "_Z15JS_FreezeObjectP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_FreezeObject(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>) -> bool {
    ok(unsafe { target(o).set_integrity_level(IntegrityLevel::Frozen, &mut cx().boa) }).is_some()
}

#[unsafe(export_name = "_Z30JS_LinkConstructorAndPrototypeP9JSContextN2JS6HandleIP8JSObjectEES5_")]
pub unsafe extern "C" fn JS_LinkConstructorAndPrototype(
    _cx: *mut root::JSContext,
    ctor: root::JS::Handle<*mut root::JSObject>,
    proto: root::JS::Handle<*mut root::JSObject>,
) -> bool {
    let (ctor, proto) = unsafe { (target(ctor), target(proto)) };
    let p = PropertyDescriptor::builder()
        .value(proto.clone())
        .writable(false)
        .enumerable(false)
        .configurable(false)
        .build();
    let c = PropertyDescriptor::builder()
        .value(ctor.clone())
        .writable(true)
        .enumerable(false)
        .configurable(true)
        .build();
    define(&ctor, js_string!("prototype").into(), p) && define(&proto, js_string!("constructor").into(), c)
}

#[unsafe(export_name = "_Z17JS_IsGlobalObjectP8JSObject")]
pub unsafe extern "C" fn JS_IsGlobalObject(o: *mut root::JSObject) -> bool {
    let realm = unsafe { realm_of(o) };
    !realm.is_null() && unsafe { cell(realm) }.global == o
}

/// One compartment for everything: wrapping is the identity.
#[unsafe(export_name = "_Z13JS_WrapObjectP9JSContextN2JS13MutableHandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_WrapObject(_cx: *mut root::JSContext, _objp: root::JS::MutableHandleObject) -> bool {
    true
}

#[unsafe(export_name = "_Z12JS_WrapValueP9JSContextN2JS13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_WrapValue(_cx: *mut root::JSContext, _vp: root::JS::MutableHandleValue) -> bool {
    true
}

#[unsafe(export_name = "_ZN2JS23GetRealmObjectPrototypeEP9JSContext")]
pub unsafe extern "C" fn GetRealmObjectPrototype(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().object().prototype())
}

#[unsafe(export_name = "_ZN2JS22GetRealmErrorPrototypeEP9JSContext")]
pub unsafe extern "C" fn GetRealmErrorPrototype(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().error().prototype())
}

#[unsafe(export_name = "_ZN2JS25GetRealmIteratorPrototypeEP9JSContext")]
pub unsafe extern "C" fn GetRealmIteratorPrototype(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().iterator().prototype())
}

#[unsafe(export_name = "_ZN2JS25GetRealmFunctionPrototypeEP9JSContext")]
pub unsafe extern "C" fn GetRealmFunctionPrototype(_cx: *mut root::JSContext) -> *mut root::JSObject {
    obj_ptr(&cx().boa.intrinsics().constructors().function().prototype())
}

#[unsafe(export_name = "_ZN2JS16GetFunctionRealmEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn GetFunctionRealm(_cx: *mut root::JSContext, o: root::JS::HandleObject) -> *mut root::JS::Realm {
    let realm = unsafe { realm_of(*o.ptr) };
    if realm.is_null() { current_raw() } else { realm }
}
