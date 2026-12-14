/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): conversions, equality, calls, arrays and JSON.
//!
//! Each is the ECMAScript operation Boa already implements, behind the API's
//! out-parameter and pending-exception conventions.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::os::raw::{c_char, c_void};

use boa_engine::object::builtins::JsArray;
use boa_engine::{js_string, JsObject, JsString, JsValue};
use mozjs_sys::jsapi as root;

use crate::exc::{ok, throw};
use crate::prop::{id, key};
use crate::rt::cx;
use crate::val::{from_raw, obj, obj_ptr, str_ptr, string, to_raw};

unsafe fn val(v: root::JS::HandleValue) -> JsValue {
    from_raw(unsafe { &*v.ptr })
}

unsafe fn args(a: *const root::JS::HandleValueArray) -> Vec<JsValue> {
    if a.is_null() {
        return Vec::new();
    }
    let a = unsafe { &*a };
    if a.length_ == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(a.elements_, a.length_) }.iter().map(from_raw).collect()
}

/// Writes `f`'s value to `out`, or leaves its error pending.
fn out<T>(out: *mut T, r: boa_engine::JsResult<T>) -> bool {
    ok(r).map(|v| unsafe { *out = v }).is_some()
}

/// WebIDL's integer conversions for 64-bit types: ToNumber, truncate, wrap.
fn wrap64(n: f64) -> u64 {
    if !n.is_finite() {
        return 0;
    }
    let t = n.trunc() % 18_446_744_073_709_551_616.0;
    let t = if t < 0.0 { t + 18_446_744_073_709_551_616.0 } else { t };
    t as u64
}

#[unsafe(export_name = "_ZN2js13ToBooleanSlowEN2JS6HandleINS0_5ValueEEE")]
pub unsafe extern "C" fn ToBooleanSlow(v: root::JS::HandleValue) -> bool {
    unsafe { val(v) }.to_boolean()
}

#[unsafe(export_name = "_ZN2js12ToNumberSlowEP9JSContextN2JS6HandleINS2_5ValueEEEPd")]
pub unsafe extern "C" fn ToNumberSlow(_cx: *mut root::JSContext, v: root::JS::HandleValue, dp: *mut f64) -> bool {
    out(dp, unsafe { val(v) }.to_number(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js10ToInt8SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPa")]
pub unsafe extern "C" fn ToInt8Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut i8) -> bool {
    out(o, unsafe { val(v) }.to_int8(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js11ToUint8SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPh")]
pub unsafe extern "C" fn ToUint8Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut u8) -> bool {
    out(o, unsafe { val(v) }.to_uint8(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js11ToInt16SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPs")]
pub unsafe extern "C" fn ToInt16Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut i16) -> bool {
    out(o, unsafe { val(v) }.to_int16(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js12ToUint16SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPt")]
pub unsafe extern "C" fn ToUint16Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut u16) -> bool {
    out(o, unsafe { val(v) }.to_uint16(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js11ToInt32SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPi")]
pub unsafe extern "C" fn ToInt32Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut i32) -> bool {
    out(o, unsafe { val(v) }.to_i32(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js12ToUint32SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPj")]
pub unsafe extern "C" fn ToUint32Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut u32) -> bool {
    out(o, unsafe { val(v) }.to_u32(&mut cx().boa))
}

#[unsafe(export_name = "_ZN2js11ToInt64SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPl")]
pub unsafe extern "C" fn ToInt64Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut i64) -> bool {
    out(o, unsafe { val(v) }.to_number(&mut cx().boa).map(|n| wrap64(n) as i64))
}

#[unsafe(export_name = "_ZN2js12ToUint64SlowEP9JSContextN2JS6HandleINS2_5ValueEEEPm")]
pub unsafe extern "C" fn ToUint64Slow(_cx: *mut root::JSContext, v: root::JS::HandleValue, o: *mut u64) -> bool {
    out(o, unsafe { val(v) }.to_number(&mut cx().boa).map(wrap64))
}

#[unsafe(export_name = "_ZN2js12ToStringSlowEP9JSContextN2JS6HandleINS2_5ValueEEE")]
pub unsafe extern "C" fn ToStringSlow(_cx: *mut root::JSContext, v: root::JS::HandleValue) -> *mut root::JSString {
    ok(unsafe { val(v) }.to_string(&mut cx().boa)).map_or(std::ptr::null_mut(), |s| str_ptr(&s))
}

#[unsafe(export_name = "_ZN2js12ToObjectSlowEP9JSContextN2JS6HandleINS2_5ValueEEEb")]
pub unsafe extern "C" fn ToObjectSlow(_cx: *mut root::JSContext, v: root::JS::HandleValue, _report: bool) -> *mut root::JSObject {
    ok(unsafe { val(v) }.to_object(&mut cx().boa)).map_or(std::ptr::null_mut(), |o| obj_ptr(&o))
}

#[unsafe(export_name = "_Z14JS_TypeOfValueP9JSContextN2JS6HandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_TypeOfValue(_cx: *mut root::JSContext, v: root::JS::Handle<root::JS::Value>) -> root::JSType {
    use root::JSType::*;
    match unsafe { val(v) }.type_of() {
        "undefined" => JSTYPE_UNDEFINED,
        "function" => JSTYPE_FUNCTION,
        "string" => JSTYPE_STRING,
        "number" => JSTYPE_NUMBER,
        "boolean" => JSTYPE_BOOLEAN,
        "symbol" => JSTYPE_SYMBOL,
        "bigint" => JSTYPE_BIGINT,
        _ => JSTYPE_OBJECT,
    }
}

#[unsafe(export_name = "_ZN2JS13StrictlyEqualEP9JSContextNS_6HandleINS_5ValueEEES4_Pb")]
pub unsafe extern "C" fn StrictlyEqual(
    _cx: *mut root::JSContext,
    a: root::JS::Handle<root::JS::Value>,
    b: root::JS::Handle<root::JS::Value>,
    equal: *mut bool,
) -> bool {
    unsafe { *equal = val(a).strict_equals(&val(b)) };
    true
}

#[unsafe(export_name = "_ZN2JS12LooselyEqualEP9JSContextNS_6HandleINS_5ValueEEES4_Pb")]
pub unsafe extern "C" fn LooselyEqual(
    _cx: *mut root::JSContext,
    a: root::JS::Handle<root::JS::Value>,
    b: root::JS::Handle<root::JS::Value>,
    equal: *mut bool,
) -> bool {
    out(equal, unsafe { val(a).equals(&val(b), &mut cx().boa) })
}

#[unsafe(export_name = "_ZN2JS9SameValueEP9JSContextNS_6HandleINS_5ValueEEES4_Pb")]
pub unsafe extern "C" fn SameValue(
    _cx: *mut root::JSContext,
    a: root::JS::Handle<root::JS::Value>,
    b: root::JS::Handle<root::JS::Value>,
    same: *mut bool,
) -> bool {
    unsafe { *same = JsValue::same_value(&val(a), &val(b)) };
    true
}

#[unsafe(export_name = "_Z12JS_ValueToIdP9JSContextN2JS6HandleINS1_5ValueEEENS1_13MutableHandleINS1_11PropertyKeyEEE")]
pub unsafe extern "C" fn JS_ValueToId(_cx: *mut root::JSContext, v: root::JS::HandleValue, idp: root::JS::MutableHandleId) -> bool {
    out(idp.ptr, unsafe { val(v) }.to_property_key(&mut cx().boa).map(|k| id(&k)))
}

#[unsafe(export_name = "_Z13JS_StringToIdP9JSContextN2JS6HandleIP8JSStringEENS1_13MutableHandleINS1_11PropertyKeyEEE")]
pub unsafe extern "C" fn JS_StringToId(_cx: *mut root::JSContext, s: root::JS::HandleString, idp: root::JS::MutableHandleId) -> bool {
    let k = boa_engine::property::PropertyKey::from(unsafe { string(*s.ptr) });
    unsafe { *idp.ptr = id(&k) };
    true
}

#[unsafe(export_name = "_Z12JS_IndexToIdP9JSContextjN2JS13MutableHandleINS1_11PropertyKeyEEE")]
pub unsafe extern "C" fn JS_IndexToId(_cx: *mut root::JSContext, index: u32, idp: root::JS::MutableHandleId) -> bool {
    unsafe { *idp.ptr = id(&index.into()) };
    true
}

#[unsafe(export_name = "_Z12JS_IdToValueP9JSContextN2JS11PropertyKeyENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_IdToValue(_cx: *mut root::JSContext, i: root::jsid, vp: root::JS::MutableHandle<root::JS::Value>) -> bool {
    let v: JsValue = key(&i).into();
    unsafe { *vp.ptr = to_raw(&v) };
    true
}

#[unsafe(export_name = "_ZN2JS10IsCallableEP8JSObject")]
pub unsafe extern "C" fn IsCallable(o: *mut root::JSObject) -> bool {
    unsafe { obj(o) }.is_callable()
}

#[unsafe(export_name = "_ZN2JS13IsConstructorEP8JSObject")]
pub unsafe extern "C" fn IsConstructor(o: *mut root::JSObject) -> bool {
    unsafe { obj(o) }.is_constructor()
}

fn call(this: &JsValue, f: &JsValue, a: &[JsValue], rval: root::JS::MutableHandle<root::JS::Value>) -> bool {
    let Some(f) = f.as_callable() else {
        return throw(boa_engine::JsNativeError::typ().with_message("not a function").into());
    };
    ok(f.call(this, a, &mut cx().boa)).map(|v| unsafe { *rval.ptr = to_raw(&v) }).is_some()
}

#[unsafe(export_name = "_ZN2JS4CallEP9JSContextNS_6HandleINS_5ValueEEES4_RKNS_16HandleValueArrayENS_13MutableHandleIS3_EE")]
pub unsafe extern "C" fn Call(
    _cx: *mut root::JSContext,
    thisv: root::JS::Handle<root::JS::Value>,
    fun: root::JS::Handle<root::JS::Value>,
    a: *const root::JS::HandleValueArray,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    unsafe { call(&val(thisv), &val(fun), &args(a), rval) }
}

#[unsafe(export_name = "_Z20JS_CallFunctionValueP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_5ValueEEERKNS1_16HandleValueArrayENS1_13MutableHandleIS6_EE")]
pub unsafe extern "C" fn JS_CallFunctionValue(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    fval: root::JS::Handle<root::JS::Value>,
    a: *const root::JS::HandleValueArray,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    let this = this_of(unsafe { *o.ptr });
    unsafe { call(&this, &val(fval), &args(a), rval) }
}

#[unsafe(export_name = "_Z15JS_CallFunctionP9JSContextN2JS6HandleIP8JSObjectEENS2_IP10JSFunctionEERKNS1_16HandleValueArrayENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_CallFunction(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    fun: root::JS::Handle<*mut root::JSFunction>,
    a: *const root::JS::HandleValueArray,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    let f: JsValue = unsafe { obj((*fun.ptr).cast()) }.into();
    unsafe { call(&this_of(*o.ptr), &f, &args(a), rval) }
}

#[unsafe(export_name = "_Z19JS_CallFunctionNameP9JSContextN2JS6HandleIP8JSObjectEEPKcRKNS1_16HandleValueArrayENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_CallFunctionName(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    name: *const c_char,
    a: *const root::JS::HandleValueArray,
    rval: root::JS::MutableHandle<root::JS::Value>,
) -> bool {
    let target = unsafe { obj(*o.ptr) };
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy();
    let Some(f) = ok(target.get(JsString::from(&*name), &mut cx().boa)) else {
        return false;
    };
    unsafe { call(&target.into(), &f, &args(a), rval) }
}

fn this_of(o: *mut root::JSObject) -> JsValue {
    if o.is_null() { JsValue::undefined() } else { unsafe { obj(o) }.into() }
}

fn construct(f: &JsValue, new_target: Option<JsObject>, a: &[JsValue], objp: root::JS::MutableHandle<*mut root::JSObject>) -> bool {
    let Some(f) = f.as_constructor() else {
        return throw(boa_engine::JsNativeError::typ().with_message("not a constructor").into());
    };
    ok(f.construct(a, new_target.as_ref(), &mut cx().boa)).map(|o| unsafe { *objp.ptr = obj_ptr(&o) }).is_some()
}

#[unsafe(export_name = "_ZN2JS9ConstructEP9JSContextNS_6HandleINS_5ValueEEENS2_IP8JSObjectEERKNS_16HandleValueArrayENS_13MutableHandleIS6_EE")]
pub unsafe extern "C" fn Construct(
    _cx: *mut root::JSContext,
    fun: root::JS::Handle<root::JS::Value>,
    new_target: root::JS::Handle<*mut root::JSObject>,
    a: *const root::JS::HandleValueArray,
    objp: root::JS::MutableHandle<*mut root::JSObject>,
) -> bool {
    let nt = unsafe { *new_target.ptr };
    let nt = (!nt.is_null()).then(|| unsafe { obj(nt) });
    unsafe { construct(&val(fun), nt, &args(a), objp) }
}

#[unsafe(export_name = "_ZN2JS9ConstructEP9JSContextNS_6HandleINS_5ValueEEERKNS_16HandleValueArrayENS_13MutableHandleIP8JSObjectEE")]
pub unsafe extern "C" fn Construct1(
    _cx: *mut root::JSContext,
    fun: root::JS::Handle<root::JS::Value>,
    a: *const root::JS::HandleValueArray,
    objp: root::JS::MutableHandle<*mut root::JSObject>,
) -> bool {
    unsafe { construct(&val(fun), None, &args(a), objp) }
}

#[unsafe(export_name = "_ZN2JS19OrdinaryHasInstanceEP9JSContextNS_6HandleIP8JSObjectEENS2_INS_5ValueEEEPb")]
pub unsafe extern "C" fn OrdinaryHasInstance(
    _cx: *mut root::JSContext,
    c: root::JS::HandleObject,
    v: root::JS::HandleValue,
    bp: *mut bool,
) -> bool {
    let c: JsValue = unsafe { obj(*c.ptr) }.into();
    let v = unsafe { val(v) };
    out(bp, JsValue::ordinary_has_instance(&c, &v, &mut cx().boa))
}

#[unsafe(export_name = "_Z14JS_HasInstanceP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_5ValueEEEPb")]
pub unsafe extern "C" fn JS_HasInstance(
    _cx: *mut root::JSContext,
    c: root::JS::Handle<*mut root::JSObject>,
    v: root::JS::Handle<root::JS::Value>,
    bp: *mut bool,
) -> bool {
    let c: JsValue = unsafe { obj(*c.ptr) }.into();
    out(bp, unsafe { val(v) }.instance_of(&c, &mut cx().boa))
}

#[unsafe(export_name = "_ZN2JS14NewArrayObjectEP9JSContextRKNS_16HandleValueArrayE")]
pub unsafe extern "C" fn NewArrayObject(_cx: *mut root::JSContext, contents: *const root::JS::HandleValueArray) -> *mut root::JSObject {
    let a = JsArray::from_iter(unsafe { args(contents) }, &mut cx().boa);
    obj_ptr(&a.into())
}

#[unsafe(export_name = "_ZN2JS14NewArrayObjectEP9JSContextm")]
pub unsafe extern "C" fn NewArrayObject1(_cx: *mut root::JSContext, length: usize) -> *mut root::JSObject {
    let context = &mut cx().boa;
    let Some(a) = ok(JsArray::new(context)) else { return std::ptr::null_mut() };
    if length > 0 && ok(a.set(js_string!("length"), length, true, context)).is_none() {
        return std::ptr::null_mut();
    }
    obj_ptr(&a.into())
}

#[unsafe(export_name = "_ZN2JS13IsArrayObjectEP9JSContextNS_6HandleINS_5ValueEEEPb")]
pub unsafe extern "C" fn IsArrayObject(_cx: *mut root::JSContext, v: root::JS::Handle<root::JS::Value>, is: *mut bool) -> bool {
    let v = unsafe { val(v) };
    out(is, v.as_object().map_or(Ok(false), |o| Ok(o.is_array())))
}

#[unsafe(export_name = "_ZN2JS13IsArrayObjectEP9JSContextNS_6HandleIP8JSObjectEEPb")]
pub unsafe extern "C" fn IsArrayObject1(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, is: *mut bool) -> bool {
    out(is, Ok(unsafe { obj(*o.ptr) }.is_array()))
}

#[unsafe(export_name = "_ZN2JS7IsArrayEP9JSContextNS_6HandleIP8JSObjectEEPb")]
pub unsafe extern "C" fn IsArray(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, is: *mut bool) -> bool {
    out(is, Ok(unsafe { obj(*o.ptr) }.is_array()))
}

#[unsafe(export_name = "_ZN2JS14GetArrayLengthEP9JSContextNS_6HandleIP8JSObjectEEPj")]
pub unsafe extern "C" fn GetArrayLength(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, len: *mut u32) -> bool {
    let context = &mut cx().boa;
    let l = unsafe { obj(*o.ptr) }.get(js_string!("length"), context).and_then(|v| v.to_length(context));
    out(len, l.map(|l| l as u32))
}

#[unsafe(export_name = "_Z13JS_GetElementP9JSContextN2JS6HandleIP8JSObjectEEjNS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_GetElement(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    index: u32,
    vp: root::JS::MutableHandleValue,
) -> bool {
    ok(unsafe { obj(*o.ptr) }.get(index, &mut cx().boa)).map(|v| unsafe { *vp.ptr = to_raw(&v) }).is_some()
}

fn set_element(o: *mut root::JSObject, index: u32, v: JsValue) -> bool {
    ok(unsafe { obj(o) }.set(index, v, true, &mut cx().boa)).is_some()
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEjNS2_INS1_5ValueEEE")]
pub unsafe extern "C" fn JS_SetElement(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: root::JS::Handle<root::JS::Value>) -> bool {
    unsafe { set_element(*o.ptr, i, val(v)) }
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEjS5_")]
pub unsafe extern "C" fn JS_SetElement1(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: root::JS::Handle<*mut root::JSObject>) -> bool {
    unsafe { set_element(*o.ptr, i, this_of(*v.ptr)) }
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEjNS2_IP8JSStringEE")]
pub unsafe extern "C" fn JS_SetElement2(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: root::JS::Handle<*mut root::JSString>) -> bool {
    unsafe { set_element(*o.ptr, i, string(*v.ptr).into()) }
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEji")]
pub unsafe extern "C" fn JS_SetElement3(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: i32) -> bool {
    unsafe { set_element(*o.ptr, i, v.into()) }
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEjj")]
pub unsafe extern "C" fn JS_SetElement4(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: u32) -> bool {
    unsafe { set_element(*o.ptr, i, v.into()) }
}

#[unsafe(export_name = "_Z13JS_SetElementP9JSContextN2JS6HandleIP8JSObjectEEjd")]
pub unsafe extern "C" fn JS_SetElement5(_cx: *mut root::JSContext, o: root::JS::Handle<*mut root::JSObject>, i: u32, v: f64) -> bool {
    unsafe { set_element(*o.ptr, i, v.into()) }
}

#[unsafe(export_name = "_Z16JS_DefineElementP9JSContextN2JS6HandleIP8JSObjectEEjNS2_INS1_5ValueEEEj")]
pub unsafe extern "C" fn JS_DefineElement(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    index: u32,
    value: root::JS::Handle<root::JS::Value>,
    attrs: u32,
) -> bool {
    let desc = boa_engine::property::PropertyDescriptor::builder()
        .value(unsafe { val(value) })
        .writable(attrs & root::JSPROP_READONLY as u32 == 0)
        .enumerable(attrs & root::JSPROP_ENUMERATE as u32 != 0)
        .configurable(attrs & root::JSPROP_PERMANENT as u32 == 0);
    ok(unsafe { obj(*o.ptr) }.define_property_or_throw(index, desc, &mut cx().boa)).is_some()
}

fn json(text: JsString, vp: root::JS::MutableHandle<root::JS::Value>) -> bool {
    let context = &mut cx().boa;
    let parse = context
        .intrinsics()
        .objects()
        .json()
        .get(js_string!("parse"), context);
    let Some(parse) = ok(parse) else { return false };
    let json: JsValue = context.intrinsics().objects().json().into();
    call(&json, &parse, &[text.into()], vp)
}

#[unsafe(export_name = "_Z12JS_ParseJSONP9JSContextPKDsjN2JS13MutableHandleINS3_5ValueEEE")]
pub unsafe extern "C" fn JS_ParseJSON(_cx: *mut root::JSContext, chars: *const u16, len: u32, vp: root::JS::MutableHandle<root::JS::Value>) -> bool {
    json(JsString::from(unsafe { std::slice::from_raw_parts(chars, len as usize) }), vp)
}

#[unsafe(export_name = "_Z12JS_ParseJSONP9JSContextN2JS6HandleIP8JSStringEENS1_13MutableHandleINS1_5ValueEEE")]
pub unsafe extern "C" fn JS_ParseJSON1(_cx: *mut root::JSContext, s: root::JS::Handle<*mut root::JSString>, vp: root::JS::MutableHandle<root::JS::Value>) -> bool {
    json(unsafe { string(*s.ptr) }, vp)
}

#[unsafe(export_name = "_Z12JS_ParseJSONP9JSContextPKhjN2JS13MutableHandleINS3_5ValueEEE")]
pub unsafe extern "C" fn JS_ParseJSON2(_cx: *mut root::JSContext, chars: *const root::JS::Latin1Char, len: u32, vp: root::JS::MutableHandle<root::JS::Value>) -> bool {
    let units: Vec<u16> = unsafe { std::slice::from_raw_parts(chars, len as usize) }.iter().map(|&b| u16::from(b)).collect();
    json(JsString::from(units.as_slice()), vp)
}

#[unsafe(export_name = "_Z12JS_StringifyP9JSContextN2JS13MutableHandleINS1_5ValueEEENS1_6HandleIP8JSObjectEENS5_IS3_EEPFbPKDsjPvESC_")]
pub unsafe extern "C" fn JS_Stringify(
    _cx: *mut root::JSContext,
    value: root::JS::MutableHandle<root::JS::Value>,
    replacer: root::JS::Handle<*mut root::JSObject>,
    space: root::JS::Handle<root::JS::Value>,
    callback: root::JSONWriteCallback,
    data: *mut c_void,
) -> bool {
    let context = &mut cx().boa;
    let json = context.intrinsics().objects().json();
    let Some(stringify) = ok(json.get(js_string!("stringify"), context)) else { return false };
    let a = [unsafe { from_raw(&*value.ptr) }, this_of(unsafe { *replacer.ptr }), unsafe { val(space) }];
    let mut r = mozjs_sys::jsval::UndefinedValue();
    let rh = root::JS::MutableHandle { ptr: &raw mut r, _phantom_0: std::marker::PhantomData };
    if !call(&json.into(), &stringify, &a, rh) {
        return false;
    }
    let s = match from_raw(&r).as_string() {
        Some(s) => s.clone(),
        None => js_string!("null"),
    };
    let units: Vec<u16> = s.iter().collect();
    let cb = callback.expect("a JSON write callback");
    unsafe { cb(units.as_ptr(), units.len() as u32, data) }
}

#[unsafe(export_name = "_Z27JS_NewObjectWithoutMetadataP9JSContextPK7JSClassN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewObjectWithoutMetadata(
    c: *mut root::JSContext,
    clasp: *const root::JSClass,
    proto: root::JS::Handle<*mut root::JSObject>,
) -> *mut root::JSObject {
    unsafe { crate::obj::JS_NewObjectWithGivenProto(c, clasp, proto) }
}
