/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): GC things as the embedder sees them, and `JS::Value` <-> `JsValue`.
//!
//! A `JSObject*` is an [`ObjCell`]: SpiderMonkey's object header
//! (`shape -> base -> {clasp, realm}`, read inline by mozjs to find an object's
//! class) followed by a strong handle to the Boa object. There is one cell per
//! Boa object, found again through a per-thread map, so pointer identity is
//! object identity. `JSString*`, `JS::Symbol*` and `JS::BigInt*` are cells too;
//! strings are interned by content, so equal strings are one pointer, as atoms
//! are.
//!
//! **Cells are never freed.** Each holds a strong handle, so anything that has
//! crossed into the embedder stays alive for the life of the thread. That is
//! correct and leaks; collecting them needs Servo's roots traced into Boa's GC.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::RefCell;
use std::collections::HashMap;

use boa_engine::value::JsVariant;
use boa_engine::{JsBigInt, JsObject, JsString, JsSymbol, JsValue};

use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::{
    BigIntValue, BooleanValue, DoubleValue, Int32Value, NullValue, ObjectValue, StringValue, SymbolValue,
    UndefinedValue,
};
use root::JS::shadow;

/// The object behind a `JSObject*`.
#[repr(C)]
pub struct ObjCell {
    header: shadow::Object,
    pub obj: JsObject,
    /// `JS_{Get,Set}ReservedSlot`'s slots: on the cell so that any object,
    /// host-defined or ordinary, can have them.
    pub slots: std::cell::RefCell<Vec<root::JS::Value>>,
}

#[repr(C, align(8))]
pub struct StrCell {
    pub s: JsString,
}

#[repr(C, align(8))]
pub struct SymCell {
    pub s: JsSymbol,
}

#[repr(C, align(8))]
pub struct BigCell {
    pub b: JsBigInt,
}

#[derive(Default)]
struct Cells {
    objects: HashMap<JsObject, *mut ObjCell>,
    strings: HashMap<JsString, *mut StrCell>,
    symbols: HashMap<JsSymbol, *mut SymCell>,
    /// One `Shape` (and `BaseShape`) per class and realm.
    shapes: HashMap<(usize, usize), *mut shadow::Shape>,
}

thread_local! {
    static CELLS: RefCell<Cells> = RefCell::default();
}

/// The class objects without one of the embedder's classes report.
pub static PLAIN_CLASS: root::JSClass = class(c"Object");
pub static FUNCTION_CLASS: root::JSClass = class(c"Function");

pub(crate) const fn class(name: &'static std::ffi::CStr) -> root::JSClass {
    root::JSClass {
        name: name.as_ptr(),
        flags: 0,
        cOps: std::ptr::null(),
        spec: std::ptr::null(),
        ext: std::ptr::null(),
        oOps: std::ptr::null(),
    }
}

fn shape(clasp: *const root::JSClass, realm: *mut root::JS::Realm) -> *mut shadow::Shape {
    CELLS.with_borrow_mut(|c| {
        *c.shapes.entry((clasp as usize, realm as usize)).or_insert_with(|| {
            let base = Box::into_raw(Box::new(shadow::BaseShape { clasp, realm }));
            Box::into_raw(Box::new(shadow::Shape { base, immutableFlags: 0 }))
        })
    })
}

/// The `JSObject*` for `obj`: its existing cell, or a new one whose class is
/// `clasp` (or the plain/function class when null) in `realm`.
pub fn obj_ptr_with(obj: &JsObject, clasp: *const root::JSClass, realm: *mut root::JS::Realm) -> *mut root::JSObject {
    if let Some(p) = CELLS.with_borrow(|c| c.objects.get(obj).copied()) {
        return p.cast();
    }
    let clasp = if !clasp.is_null() {
        clasp
    } else if obj.is_callable() {
        &FUNCTION_CLASS
    } else {
        &PLAIN_CLASS
    };
    let cell = Box::into_raw(Box::new(ObjCell {
        header: shadow::Object { shape: shape(clasp, realm) },
        obj: obj.clone(),
        slots: Default::default(),
    }));
    CELLS.with_borrow_mut(|c| c.objects.insert(obj.clone(), cell));
    cell.cast()
}

/// The `JSObject*` for `obj`, created in the current realm if it is new.
pub fn obj_ptr(obj: &JsObject) -> *mut root::JSObject {
    obj_ptr_with(obj, std::ptr::null(), super::realm::current_raw())
}

/// The Boa object behind a `JSObject*`.
///
/// # Safety
/// `p` came from [`obj_ptr`] (every `JSObject*` this crate hands out does).
pub unsafe fn obj(p: *mut root::JSObject) -> JsObject {
    unsafe { (*p.cast::<ObjCell>()).obj.clone() }
}

/// The cell behind a `JSObject*`.
///
/// # Safety
/// As for [`obj`].
pub unsafe fn cell<'a>(p: *mut root::JSObject) -> &'a ObjCell {
    unsafe { &*p.cast::<ObjCell>() }
}

/// `p`'s class, as mozjs's `get_object_class` reads it.
pub unsafe fn class_of(p: *mut root::JSObject) -> *const root::JSClass {
    unsafe { (*(*(*p.cast::<ObjCell>()).header.shape).base).clasp }
}

/// The realm `p` was first seen in.
pub unsafe fn realm_of(p: *mut root::JSObject) -> *mut root::JS::Realm {
    unsafe { (*(*(*p.cast::<ObjCell>()).header.shape).base).realm }
}

pub fn str_ptr(s: &JsString) -> *mut root::JSString {
    if let Some(p) = CELLS.with_borrow(|c| c.strings.get(s).copied()) {
        return p.cast();
    }
    let cell = Box::into_raw(Box::new(StrCell { s: s.clone() }));
    CELLS.with_borrow_mut(|c| c.strings.insert(s.clone(), cell));
    cell.cast()
}

pub unsafe fn string(p: *mut root::JSString) -> JsString {
    unsafe { (*p.cast::<StrCell>()).s.clone() }
}

pub fn sym_ptr(s: &JsSymbol) -> *mut root::JS::Symbol {
    if let Some(p) = CELLS.with_borrow(|c| c.symbols.get(s).copied()) {
        return p.cast();
    }
    let cell = Box::into_raw(Box::new(SymCell { s: s.clone() }));
    CELLS.with_borrow_mut(|c| c.symbols.insert(s.clone(), cell));
    cell.cast()
}

pub unsafe fn symbol(p: *mut root::JS::Symbol) -> JsSymbol {
    unsafe { (*p.cast::<SymCell>()).s.clone() }
}

pub fn big_ptr(b: &JsBigInt) -> *mut root::JS::BigInt {
    Box::into_raw(Box::new(BigCell { b: b.clone() })).cast()
}

pub unsafe fn bigint(p: *mut root::JS::BigInt) -> JsBigInt {
    unsafe { (*p.cast::<BigCell>()).b.clone() }
}

/// `v` as a `JS::Value`.
pub fn to_raw(v: &JsValue) -> root::JS::Value {
    match v.variant() {
        JsVariant::Null => NullValue(),
        JsVariant::Undefined => UndefinedValue(),
        JsVariant::Boolean(b) => BooleanValue(b),
        JsVariant::Integer32(i) => Int32Value(i),
        JsVariant::Float64(f) => DoubleValue(f),
        JsVariant::String(s) => StringValue(unsafe { &*str_ptr(&s) }),
        JsVariant::Symbol(s) => SymbolValue(unsafe { &*sym_ptr(&s) }),
        JsVariant::BigInt(b) => BigIntValue(unsafe { &*big_ptr(&b) }),
        JsVariant::Object(o) => ObjectValue(obj_ptr(&o)),
    }
}

/// The Boa value behind a `JS::Value`.
pub fn from_raw(v: &root::JS::Value) -> JsValue {
    if v.is_undefined() {
        JsValue::undefined()
    } else if v.is_null() {
        JsValue::null()
    } else if v.is_boolean() {
        JsValue::from(v.to_boolean())
    } else if v.is_int32() {
        JsValue::from(v.to_int32())
    } else if v.is_double() {
        JsValue::from(v.to_double())
    } else if v.is_string() {
        JsValue::from(unsafe { string(v.to_string()) })
    } else if v.is_object() {
        JsValue::from(unsafe { obj(v.to_object()) })
    } else if v.is_symbol() {
        JsValue::from(unsafe { symbol(v.to_symbol()) })
    } else if v.is_bigint() {
        JsValue::from(unsafe { bigint(v.to_bigint()) })
    } else {
        // A magic or private value has no JS meaning.
        JsValue::undefined()
    }
}

// JS::{Null,Undefined,True,False}HandleValue: handles onto constant values. A zeroed static (what
// gen_stubs.py emits for data) is a handle with a null pointer, which mozjs's `Handle::from_raw` unwraps.

const fn tagged(ty: root::JSValueType, payload: u64) -> root::JS::Value {
    root::JS::Value { asBits_: ((0x1FFF0u64 | ty as u64) << 47) | payload }
}

static NULL_VALUE: root::JS::Value = tagged(root::JSValueType::JSVAL_TYPE_NULL, 0);
static UNDEFINED_VALUE: root::JS::Value = tagged(root::JSValueType::JSVAL_TYPE_UNDEFINED, 0);
static TRUE_VALUE: root::JS::Value = tagged(root::JSValueType::JSVAL_TYPE_BOOLEAN, 1);
static FALSE_VALUE: root::JS::Value = tagged(root::JSValueType::JSVAL_TYPE_BOOLEAN, 0);

const fn constant(v: &'static root::JS::Value) -> root::JS::HandleValue {
    root::JS::Handle { ptr: v, _phantom_0: std::marker::PhantomData }
}

#[unsafe(export_name = "_ZN2JS15NullHandleValueE")]
pub static mut NullHandleValue: root::JS::HandleValue = constant(&NULL_VALUE);
#[unsafe(export_name = "_ZN2JS20UndefinedHandleValueE")]
pub static mut UndefinedHandleValue: root::JS::HandleValue = constant(&UNDEFINED_VALUE);
#[unsafe(export_name = "_ZN2JS15TrueHandleValueE")]
pub static mut TrueHandleValue: root::JS::HandleValue = constant(&TRUE_VALUE);
#[unsafe(export_name = "_ZN2JS16FalseHandleValueE")]
pub static mut FalseHandleValue: root::JS::HandleValue = constant(&FALSE_VALUE);
