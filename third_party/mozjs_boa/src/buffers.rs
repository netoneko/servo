/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): ArrayBuffers, typed arrays and DataViews.
//!
//! Data pointers point into the Boa buffer's own bytes. They stay valid until
//! the buffer is detached or resized, which is the contract SpiderMonkey's
//! `AutoRequireNoGC` callers already keep. Shared array buffers do not expose
//! their bytes from Boa yet, so their data reads as null.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::os::raw::c_void;

use boa_engine::builtins::typed_array::TypedArrayKind;
use boa_engine::object::builtins::{JsArrayBuffer, JsDataView, JsTypedArray};
use boa_engine::{JsObject, JsValue};
use mozjs_sys::jsapi as root;

use crate::exc::ok;
use crate::rt::cx;
use crate::val::{obj, obj_ptr};

fn o(p: *mut root::JSObject) -> Option<JsObject> {
    (!p.is_null()).then(|| unsafe { obj(p) })
}

/// A buffer's bytes: (data, byte length).
fn bytes(b: &JsObject) -> Option<(*mut u8, usize)> {
    let b = JsArrayBuffer::from_object(b.clone()).ok()?;
    let mut d = b.data_mut()?;
    Some((d.as_mut_ptr(), d.len()))
}

struct View {
    buffer: JsObject,
    offset: usize,
    byte_length: usize,
    length: usize,
    kind: Option<TypedArrayKind>,
}

fn view(p: *mut root::JSObject) -> Option<View> {
    let v = o(p)?;
    let context = &mut cx().boa;
    if let Ok(t) = JsTypedArray::from_object(v.clone()) {
        let buffer = t.buffer(context).ok()?.as_object()?.clone();
        return Some(View {
            buffer,
            offset: t.byte_offset(context).ok()?,
            byte_length: t.byte_length(context).ok()?,
            length: t.length(context).ok()?,
            kind: t.kind(),
        });
    }
    let d = JsDataView::from_object(v).ok()?;
    let buffer = d.buffer(context).ok()?.as_object()?.clone();
    let byte_length = d.byte_length(context).ok()? as usize;
    Some(View { buffer, offset: d.byte_offset(context).ok()? as usize, byte_length, length: byte_length, kind: None })
}

fn view_data(v: &View) -> *mut u8 {
    bytes(&v.buffer).map_or(std::ptr::null_mut(), |(d, _)| unsafe { d.add(v.offset) })
}

fn scalar(kind: Option<TypedArrayKind>) -> root::JS::Scalar::Type {
    use root::JS::Scalar::Type as T;
    match kind {
        Some(TypedArrayKind::Int8) => T::Int8,
        Some(TypedArrayKind::Uint8) => T::Uint8,
        Some(TypedArrayKind::Uint8Clamped) => T::Uint8Clamped,
        Some(TypedArrayKind::Int16) => T::Int16,
        Some(TypedArrayKind::Uint16) => T::Uint16,
        Some(TypedArrayKind::Int32) => T::Int32,
        Some(TypedArrayKind::Uint32) => T::Uint32,
        Some(TypedArrayKind::BigInt64) => T::BigInt64,
        Some(TypedArrayKind::BigUint64) => T::BigUint64,
        Some(TypedArrayKind::Float32) => T::Float32,
        Some(TypedArrayKind::Float64) => T::Float64,
        // DataViews, and kinds SpiderMonkey's enum has no slot for here.
        _ => T::MaxTypedArrayViewType,
    }
}

fn construct(ctor: JsObject, args: &[JsValue]) -> *mut root::JSObject {
    ok(ctor.construct(args, None, &mut cx().boa)).map_or(std::ptr::null_mut(), |o| obj_ptr(&o))
}

macro_rules! typed_arrays {
    ($($name:ident $ty:ty, $kind:ident, $ctor:ident;)*) => { $( paste_kind! { $name $ty, $kind, $ctor } )* };
}

macro_rules! paste_kind {
    ($name:ident $ty:ty, $kind:ident, $ctor:ident) => {
        pub mod $name {
            use super::*;

            fn ctor() -> JsObject {
                cx().boa.intrinsics().constructors().$ctor().constructor()
            }

            fn matching(p: *mut root::JSObject) -> Option<View> {
                view(p).filter(|v| v.kind == Some(TypedArrayKind::$kind))
            }

            pub unsafe extern "C" fn new(_cx: *mut root::JSContext, n: usize) -> *mut root::JSObject {
                construct(ctor(), &[n.into()])
            }

            pub unsafe extern "C" fn from_array(_cx: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
                construct(ctor(), &[unsafe { obj(*a.ptr) }.into()])
            }

            pub unsafe extern "C" fn with_buffer(
                _cx: *mut root::JSContext,
                b: root::JS::Handle<*mut root::JSObject>,
                offset: usize,
                length: i64,
            ) -> *mut root::JSObject {
                let b: JsValue = unsafe { obj(*b.ptr) }.into();
                if length < 0 {
                    construct(ctor(), &[b, offset.into()])
                } else {
                    construct(ctor(), &[b, offset.into(), (length as f64).into()])
                }
            }

            pub unsafe extern "C" fn data(p: *mut root::JSObject, shared: *mut bool, _nogc: *const root::JS::AutoRequireNoGC) -> *mut $ty {
                unsafe { *shared = false };
                matching(p).map_or(std::ptr::null_mut(), |v| view_data(&v).cast())
            }

            pub unsafe extern "C" fn length_and_data(p: *mut root::JSObject, length: *mut usize, shared: *mut bool, data: *mut *mut $ty) {
                let v = matching(p);
                unsafe {
                    *shared = false;
                    *length = v.as_ref().map_or(0, |v| v.length);
                    *data = v.as_ref().map_or(std::ptr::null_mut(), |v| view_data(v).cast());
                }
            }

            pub unsafe extern "C" fn unwrap(p: *mut root::JSObject) -> *mut root::JSObject {
                if matching(p).is_some() { p } else { std::ptr::null_mut() }
            }

            pub unsafe extern "C" fn get_object_as(p: *mut root::JSObject, length: *mut usize, shared: *mut bool, data: *mut *mut $ty) -> *mut root::JSObject {
                if matching(p).is_none() {
                    return std::ptr::null_mut();
                }
                unsafe { length_and_data(p, length, shared, data) };
                p
            }
        }
    };
}

typed_arrays! {
    int8 i8, Int8, typed_int8_array;
    uint8 u8, Uint8, typed_uint8_array;
    uint8_clamped u8, Uint8Clamped, typed_uint8clamped_array;
    int16 i16, Int16, typed_int16_array;
    uint16 u16, Uint16, typed_uint16_array;
    int32 i32, Int32, typed_int32_array;
    uint32 u32, Uint32, typed_uint32_array;
    bigint64 i64, BigInt64, typed_bigint64_array;
    biguint64 u64, BigUint64, typed_biguint64_array;
    float32 f32, Float32, typed_float32_array;
    float64 f64, Float64, typed_float64_array;
}

// The exported names, generated per kind; `fill_syms.py` fills the symbols.
#[unsafe(export_name = "_Z15JS_NewInt8ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewInt8Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { int8::new(c, n) }
}

#[unsafe(export_name = "_Z24JS_NewInt8ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewInt8ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { int8::from_array(c, a) }
}

#[unsafe(export_name = "_Z25JS_NewInt8ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewInt8ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { int8::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z19JS_GetInt8ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetInt8ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut i8 {
    unsafe { int8::data(p, s, n) }
}

#[unsafe(export_name = "GetInt8ArrayLengthAndData")]
pub unsafe extern "C" fn GetInt8ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i8) -> () {
    unsafe { int8::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js15UnwrapInt8ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapInt8Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { int8::unwrap(p) }
}

#[unsafe(export_name = "_Z23JS_GetObjectAsInt8ArrayP8JSObjectPmPbPPa")]
pub unsafe extern "C" fn JS_GetObjectAsInt8Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i8) -> *mut root::JSObject {
    unsafe { int8::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z16JS_NewUint8ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewUint8Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { uint8::new(c, n) }
}

#[unsafe(export_name = "_Z25JS_NewUint8ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewUint8ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { uint8::from_array(c, a) }
}

#[unsafe(export_name = "_Z26JS_NewUint8ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewUint8ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { uint8::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z20JS_GetUint8ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetUint8ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut u8 {
    unsafe { uint8::data(p, s, n) }
}

#[unsafe(export_name = "GetUint8ArrayLengthAndData")]
pub unsafe extern "C" fn GetUint8ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u8) -> () {
    unsafe { uint8::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js16UnwrapUint8ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapUint8Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { uint8::unwrap(p) }
}

#[unsafe(export_name = "_Z24JS_GetObjectAsUint8ArrayP8JSObjectPmPbPPh")]
pub unsafe extern "C" fn JS_GetObjectAsUint8Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u8) -> *mut root::JSObject {
    unsafe { uint8::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z23JS_NewUint8ClampedArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewUint8ClampedArray(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { uint8_clamped::new(c, n) }
}

#[unsafe(export_name = "_Z32JS_NewUint8ClampedArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewUint8ClampedArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { uint8_clamped::from_array(c, a) }
}

#[unsafe(export_name = "_Z33JS_NewUint8ClampedArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewUint8ClampedArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { uint8_clamped::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z27JS_GetUint8ClampedArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetUint8ClampedArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut u8 {
    unsafe { uint8_clamped::data(p, s, n) }
}

#[unsafe(export_name = "GetUint8ClampedArrayLengthAndData")]
pub unsafe extern "C" fn GetUint8ClampedArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u8) -> () {
    unsafe { uint8_clamped::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js23UnwrapUint8ClampedArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapUint8ClampedArray(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { uint8_clamped::unwrap(p) }
}

#[unsafe(export_name = "_Z31JS_GetObjectAsUint8ClampedArrayP8JSObjectPmPbPPh")]
pub unsafe extern "C" fn JS_GetObjectAsUint8ClampedArray(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u8) -> *mut root::JSObject {
    unsafe { uint8_clamped::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z16JS_NewInt16ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewInt16Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { int16::new(c, n) }
}

#[unsafe(export_name = "_Z25JS_NewInt16ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewInt16ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { int16::from_array(c, a) }
}

#[unsafe(export_name = "_Z26JS_NewInt16ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewInt16ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { int16::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z20JS_GetInt16ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetInt16ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut i16 {
    unsafe { int16::data(p, s, n) }
}

#[unsafe(export_name = "GetInt16ArrayLengthAndData")]
pub unsafe extern "C" fn GetInt16ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i16) -> () {
    unsafe { int16::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js16UnwrapInt16ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapInt16Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { int16::unwrap(p) }
}

#[unsafe(export_name = "_Z24JS_GetObjectAsInt16ArrayP8JSObjectPmPbPPs")]
pub unsafe extern "C" fn JS_GetObjectAsInt16Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i16) -> *mut root::JSObject {
    unsafe { int16::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z17JS_NewUint16ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewUint16Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { uint16::new(c, n) }
}

#[unsafe(export_name = "_Z26JS_NewUint16ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewUint16ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { uint16::from_array(c, a) }
}

#[unsafe(export_name = "_Z27JS_NewUint16ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewUint16ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { uint16::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z21JS_GetUint16ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetUint16ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut u16 {
    unsafe { uint16::data(p, s, n) }
}

#[unsafe(export_name = "GetUint16ArrayLengthAndData")]
pub unsafe extern "C" fn GetUint16ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u16) -> () {
    unsafe { uint16::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js17UnwrapUint16ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapUint16Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { uint16::unwrap(p) }
}

#[unsafe(export_name = "_Z25JS_GetObjectAsUint16ArrayP8JSObjectPmPbPPt")]
pub unsafe extern "C" fn JS_GetObjectAsUint16Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u16) -> *mut root::JSObject {
    unsafe { uint16::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z16JS_NewInt32ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewInt32Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { int32::new(c, n) }
}

#[unsafe(export_name = "_Z25JS_NewInt32ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewInt32ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { int32::from_array(c, a) }
}

#[unsafe(export_name = "_Z26JS_NewInt32ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewInt32ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { int32::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z20JS_GetInt32ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetInt32ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut i32 {
    unsafe { int32::data(p, s, n) }
}

#[unsafe(export_name = "GetInt32ArrayLengthAndData")]
pub unsafe extern "C" fn GetInt32ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i32) -> () {
    unsafe { int32::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js16UnwrapInt32ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapInt32Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { int32::unwrap(p) }
}

#[unsafe(export_name = "_Z24JS_GetObjectAsInt32ArrayP8JSObjectPmPbPPi")]
pub unsafe extern "C" fn JS_GetObjectAsInt32Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i32) -> *mut root::JSObject {
    unsafe { int32::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z17JS_NewUint32ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewUint32Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { uint32::new(c, n) }
}

#[unsafe(export_name = "_Z26JS_NewUint32ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewUint32ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { uint32::from_array(c, a) }
}

#[unsafe(export_name = "_Z27JS_NewUint32ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewUint32ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { uint32::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z21JS_GetUint32ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetUint32ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut u32 {
    unsafe { uint32::data(p, s, n) }
}

#[unsafe(export_name = "GetUint32ArrayLengthAndData")]
pub unsafe extern "C" fn GetUint32ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u32) -> () {
    unsafe { uint32::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js17UnwrapUint32ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapUint32Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { uint32::unwrap(p) }
}

#[unsafe(export_name = "_Z25JS_GetObjectAsUint32ArrayP8JSObjectPmPbPPj")]
pub unsafe extern "C" fn JS_GetObjectAsUint32Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u32) -> *mut root::JSObject {
    unsafe { uint32::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z19JS_NewBigInt64ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewBigInt64Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { bigint64::new(c, n) }
}

#[unsafe(export_name = "_Z28JS_NewBigInt64ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewBigInt64ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { bigint64::from_array(c, a) }
}

#[unsafe(export_name = "_Z29JS_NewBigInt64ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewBigInt64ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { bigint64::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z23JS_GetBigInt64ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetBigInt64ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut i64 {
    unsafe { bigint64::data(p, s, n) }
}

#[unsafe(export_name = "_ZN2js19UnwrapBigInt64ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapBigInt64Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { bigint64::unwrap(p) }
}

#[unsafe(export_name = "_Z27JS_GetObjectAsBigInt64ArrayP8JSObjectPmPbPPl")]
pub unsafe extern "C" fn JS_GetObjectAsBigInt64Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut i64) -> *mut root::JSObject {
    unsafe { bigint64::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z20JS_NewBigUint64ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewBigUint64Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { biguint64::new(c, n) }
}

#[unsafe(export_name = "_Z29JS_NewBigUint64ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewBigUint64ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { biguint64::from_array(c, a) }
}

#[unsafe(export_name = "_Z30JS_NewBigUint64ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewBigUint64ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { biguint64::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z24JS_GetBigUint64ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetBigUint64ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut u64 {
    unsafe { biguint64::data(p, s, n) }
}

#[unsafe(export_name = "_ZN2js20UnwrapBigUint64ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapBigUint64Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { biguint64::unwrap(p) }
}

#[unsafe(export_name = "_Z28JS_GetObjectAsBigUint64ArrayP8JSObjectPmPbPS1_")]
pub unsafe extern "C" fn JS_GetObjectAsBigUint64Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut u64) -> *mut root::JSObject {
    unsafe { biguint64::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z18JS_NewFloat32ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewFloat32Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { float32::new(c, n) }
}

#[unsafe(export_name = "_Z27JS_NewFloat32ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewFloat32ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { float32::from_array(c, a) }
}

#[unsafe(export_name = "_Z28JS_NewFloat32ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewFloat32ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { float32::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z22JS_GetFloat32ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetFloat32ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut f32 {
    unsafe { float32::data(p, s, n) }
}

#[unsafe(export_name = "GetFloat32ArrayLengthAndData")]
pub unsafe extern "C" fn GetFloat32ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut f32) -> () {
    unsafe { float32::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js18UnwrapFloat32ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapFloat32Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { float32::unwrap(p) }
}

#[unsafe(export_name = "_Z26JS_GetObjectAsFloat32ArrayP8JSObjectPmPbPPf")]
pub unsafe extern "C" fn JS_GetObjectAsFloat32Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut f32) -> *mut root::JSObject {
    unsafe { float32::get_object_as(p, l, s, d) }
}

#[unsafe(export_name = "_Z18JS_NewFloat64ArrayP9JSContextm")]
pub unsafe extern "C" fn JS_NewFloat64Array(c: *mut root::JSContext, n: usize) -> *mut root::JSObject {
    unsafe { float64::new(c, n) }
}

#[unsafe(export_name = "_Z27JS_NewFloat64ArrayFromArrayP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewFloat64ArrayFromArray(c: *mut root::JSContext, a: root::JS::Handle<*mut root::JSObject>) -> *mut root::JSObject {
    unsafe { float64::from_array(c, a) }
}

#[unsafe(export_name = "_Z28JS_NewFloat64ArrayWithBufferP9JSContextN2JS6HandleIP8JSObjectEEml")]
pub unsafe extern "C" fn JS_NewFloat64ArrayWithBuffer(c: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>, off: usize, len: i64) -> *mut root::JSObject {
    unsafe { float64::with_buffer(c, b, off, len) }
}

#[unsafe(export_name = "_Z22JS_GetFloat64ArrayDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetFloat64ArrayData(p: *mut root::JSObject, s: *mut bool, n: *const root::JS::AutoRequireNoGC) -> *mut f64 {
    unsafe { float64::data(p, s, n) }
}

#[unsafe(export_name = "GetFloat64ArrayLengthAndData")]
pub unsafe extern "C" fn GetFloat64ArrayLengthAndData(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut f64) -> () {
    unsafe { float64::length_and_data(p, l, s, d) }
}

#[unsafe(export_name = "_ZN2js18UnwrapFloat64ArrayEP8JSObject")]
pub unsafe extern "C" fn UnwrapFloat64Array(p: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { float64::unwrap(p) }
}

#[unsafe(export_name = "_Z26JS_GetObjectAsFloat64ArrayP8JSObjectPmPbPPd")]
pub unsafe extern "C" fn JS_GetObjectAsFloat64Array(p: *mut root::JSObject, l: *mut usize, s: *mut bool, d: *mut *mut f64) -> *mut root::JSObject {
    unsafe { float64::get_object_as(p, l, s, d) }
}

// Buffers.

fn buffer(p: *mut root::JSObject) -> Option<JsArrayBuffer> {
    JsArrayBuffer::from_object(o(p)?).ok()
}

#[unsafe(export_name = "_ZN2JS14NewArrayBufferEP9JSContextm")]
pub unsafe extern "C" fn NewArrayBuffer(_cx: *mut root::JSContext, nbytes: usize) -> *mut root::JSObject {
    ok(JsArrayBuffer::new(nbytes, &mut cx().boa)).map_or(std::ptr::null_mut(), |b| obj_ptr(&b.into()))
}

/// Copies `contents`, which stays the caller's: Servo hands memory from its
/// own allocator, and it is leaked rather than freed with the wrong one.
#[unsafe(export_name = "_ZN4glue26NewArrayBufferWithContentsEP9JSContextmPv")]
pub unsafe extern "C" fn NewArrayBufferWithContents(_cx: *mut root::JSContext, nbytes: usize, contents: *mut c_void) -> *mut root::JSObject {
    let Some(b) = ok(JsArrayBuffer::new(nbytes, &mut cx().boa)) else { return std::ptr::null_mut() };
    if nbytes > 0 && !contents.is_null() {
        if let Some(mut d) = b.data_mut() {
            d.copy_from_slice(unsafe { std::slice::from_raw_parts(contents.cast::<u8>(), nbytes) });
        }
    }
    obj_ptr(&b.into())
}

#[unsafe(export_name = "_ZN2JS19IsArrayBufferObjectEP8JSObject")]
pub unsafe extern "C" fn IsArrayBufferObject(p: *mut root::JSObject) -> bool {
    buffer(p).is_some()
}

#[unsafe(export_name = "_ZN2JS30IsArrayBufferObjectMaybeSharedEP8JSObject")]
pub unsafe extern "C" fn IsArrayBufferObjectMaybeShared(p: *mut root::JSObject) -> bool {
    buffer(p).is_some()
}

#[unsafe(export_name = "_ZN2JS17UnwrapArrayBufferEP8JSObject")]
pub unsafe extern "C" fn UnwrapArrayBuffer(p: *mut root::JSObject) -> *mut root::JSObject {
    if buffer(p).is_some() { p } else { std::ptr::null_mut() }
}

#[unsafe(export_name = "_ZN2JS27IsDetachedArrayBufferObjectEP8JSObject")]
pub unsafe extern "C" fn IsDetachedArrayBufferObject(p: *mut root::JSObject) -> bool {
    buffer(p).is_some_and(|b| b.data().is_none())
}

#[unsafe(export_name = "_ZN2JS24GetArrayBufferByteLengthEP8JSObject")]
pub unsafe extern "C" fn GetArrayBufferByteLength(p: *mut root::JSObject) -> usize {
    buffer(p).map_or(0, |b| b.byte_length())
}

#[unsafe(export_name = "_ZN2JS27GetArrayBufferLengthAndDataEP8JSObjectPmPbPPh")]
pub unsafe extern "C" fn GetArrayBufferLengthAndData(p: *mut root::JSObject, length: *mut usize, shared: *mut bool, data: *mut *mut u8) {
    let (d, l) = o(p).and_then(|b| bytes(&b)).unwrap_or((std::ptr::null_mut(), 0));
    unsafe {
        *length = l;
        *shared = false;
        *data = d;
    }
}

#[unsafe(export_name = "_ZN2JS18GetArrayBufferDataEP8JSObjectPbRKNS_15AutoRequireNoGCE")]
pub unsafe extern "C" fn GetArrayBufferData(p: *mut root::JSObject, shared: *mut bool, _nogc: *const root::JS::AutoRequireNoGC) -> *mut u8 {
    unsafe { *shared = false };
    o(p).and_then(|b| bytes(&b)).map_or(std::ptr::null_mut(), |(d, _)| d)
}

#[unsafe(export_name = "_ZN2JS17DetachArrayBufferEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn DetachArrayBuffer(_cx: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>) -> bool {
    let Some(b) = buffer(unsafe { *b.ptr }) else { return false };
    // Detaching a detached buffer succeeds (Servo detaches after StealArrayBufferContents already did).
    if b.data().is_none() {
        return true;
    }
    ok(b.detach(&JsValue::undefined())).is_some()
}

/// Detaches the buffer and returns its bytes in `malloc` memory, which is how
/// SpiderMonkey's callers free them.
#[unsafe(export_name = "_ZN2JS24StealArrayBufferContentsEP9JSContextNS_6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn StealArrayBufferContents(_cx: *mut root::JSContext, b: root::JS::Handle<*mut root::JSObject>) -> *mut c_void {
    let Some(b) = buffer(unsafe { *b.ptr }) else { return std::ptr::null_mut() };
    let Some(v) = ok(b.detach(&JsValue::undefined())) else { return std::ptr::null_mut() };
    let p = unsafe { libc::malloc(v.len().max(1)) };
    if !p.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(v.as_ptr(), p.cast::<u8>(), v.len()) };
    }
    p
}

// Views.

#[unsafe(export_name = "_Z26JS_IsArrayBufferViewObjectP8JSObject")]
pub unsafe extern "C" fn JS_IsArrayBufferViewObject(p: *mut root::JSObject) -> bool {
    view(p).is_some()
}

#[unsafe(export_name = "_Z21JS_IsTypedArrayObjectP8JSObject")]
pub unsafe extern "C" fn JS_IsTypedArrayObject(p: *mut root::JSObject) -> bool {
    o(p).is_some_and(|v| JsTypedArray::from_object(v).is_ok())
}

#[unsafe(export_name = "_ZN2js21UnwrapArrayBufferViewEP8JSObject")]
pub unsafe extern "C" fn UnwrapArrayBufferView(p: *mut root::JSObject) -> *mut root::JSObject {
    if view(p).is_some() { p } else { std::ptr::null_mut() }
}

#[unsafe(export_name = "_Z25JS_GetArrayBufferViewTypeP8JSObject")]
pub unsafe extern "C" fn JS_GetArrayBufferViewType(p: *mut root::JSObject) -> root::JS::Scalar::Type {
    scalar(view(p).and_then(|v| v.kind))
}

#[unsafe(export_name = "_Z26JS_GetTypedArraySharednessP8JSObject")]
pub unsafe extern "C" fn JS_GetTypedArraySharedness(_p: *mut root::JSObject) -> bool {
    false
}

#[unsafe(export_name = "_ZN2JS23IsArrayBufferViewSharedEP8JSObject")]
pub unsafe extern "C" fn IsArrayBufferViewShared(_p: *mut root::JSObject) -> bool {
    false
}

#[unsafe(export_name = "_Z22JS_GetTypedArrayLengthP8JSObject")]
pub unsafe extern "C" fn JS_GetTypedArrayLength(p: *mut root::JSObject) -> usize {
    view(p).map_or(0, |v| v.length)
}

#[unsafe(export_name = "_Z26JS_GetTypedArrayByteOffsetP8JSObject")]
pub unsafe extern "C" fn JS_GetTypedArrayByteOffset(p: *mut root::JSObject) -> usize {
    view(p).map_or(0, |v| v.offset)
}

#[unsafe(export_name = "_Z26JS_GetTypedArrayByteLengthP8JSObject")]
pub unsafe extern "C" fn JS_GetTypedArrayByteLength(p: *mut root::JSObject) -> usize {
    view(p).map_or(0, |v| v.byte_length)
}

#[unsafe(export_name = "_Z31JS_GetArrayBufferViewByteOffsetP8JSObject")]
pub unsafe extern "C" fn JS_GetArrayBufferViewByteOffset(p: *mut root::JSObject) -> usize {
    view(p).map_or(0, |v| v.offset)
}

#[unsafe(export_name = "_Z31JS_GetArrayBufferViewByteLengthP8JSObject")]
pub unsafe extern "C" fn JS_GetArrayBufferViewByteLength(p: *mut root::JSObject) -> usize {
    view(p).map_or(0, |v| v.byte_length)
}

#[unsafe(export_name = "_ZN2js31GetArrayBufferViewLengthAndDataEP8JSObjectPmPbPPh")]
pub unsafe extern "C" fn GetArrayBufferViewLengthAndData(p: *mut root::JSObject, length: *mut usize, shared: *mut bool, data: *mut *mut u8) {
    let v = view(p);
    unsafe {
        *shared = false;
        *length = v.as_ref().map_or(0, |v| v.byte_length);
        *data = v.as_ref().map_or(std::ptr::null_mut(), view_data);
    }
}

#[unsafe(export_name = "_Z25JS_GetArrayBufferViewDataP8JSObjectPbRKN2JS15AutoRequireNoGCE")]
pub unsafe extern "C" fn JS_GetArrayBufferViewData(p: *mut root::JSObject, shared: *mut bool, _nogc: *const root::JS::AutoRequireNoGC) -> *mut c_void {
    unsafe { *shared = false };
    view(p).map_or(std::ptr::null_mut(), |v| view_data(&v).cast())
}

#[unsafe(export_name = "_Z27JS_GetArrayBufferViewBufferP9JSContextN2JS6HandleIP8JSObjectEEPb")]
pub unsafe extern "C" fn JS_GetArrayBufferViewBuffer(_cx: *mut root::JSContext, p: root::JS::Handle<*mut root::JSObject>, shared: *mut bool) -> *mut root::JSObject {
    unsafe { *shared = false };
    view(unsafe { *p.ptr }).map_or(std::ptr::null_mut(), |v| obj_ptr(&v.buffer))
}

#[unsafe(export_name = "_Z14JS_NewDataViewP9JSContextN2JS6HandleIP8JSObjectEEmm")]
pub unsafe extern "C" fn JS_NewDataView(
    _cx: *mut root::JSContext,
    b: root::JS::Handle<*mut root::JSObject>,
    offset: usize,
    length: usize,
) -> *mut root::JSObject {
    let ctor = cx().boa.intrinsics().constructors().data_view().constructor();
    construct(ctor, &[unsafe { obj(*b.ptr) }.into(), offset.into(), length.into()])
}
