/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): objects of the embedder's classes, and their reserved slots.
//!
//! An object made with a `JSClass` carries [`Native`] data: the class, and its
//! reserved slots as `JS::Value`s (Servo keeps a DOM object's Rust pointer in
//! slot 0 as a private value). Slots grow on demand rather than being sized from
//! the class flags, because globals add `JSCLASS_GLOBAL_SLOT_COUNT` to theirs.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::RefCell;

use boa_engine::{JsData, JsObject};
use boa_gc::{Finalize, Trace};

use crate::realm::{cell, current_raw};
use crate::rt::cx;
use crate::val::{obj, obj_ptr, obj_ptr_with};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::UndefinedValue;

/// The data behind an object of one of the embedder's classes.
#[derive(Trace, Finalize, JsData)]
pub struct Native {
    #[unsafe_ignore_trace]
    pub class: *const root::JSClass,
    /// Values here are kept alive by their cells, which are never freed.
    #[unsafe_ignore_trace]
    pub slots: RefCell<Vec<root::JS::Value>>,
}

impl Native {
    pub fn new(class: *const root::JSClass) -> Self {
        Self {
            class,
            slots: RefCell::new(Vec::new()),
        }
    }
}

/// A new object of `clasp` whose prototype is `proto` (or `Object.prototype`).
pub fn new_object(clasp: *const root::JSClass, proto: Option<JsObject>) -> *mut root::JSObject {
    let cx = cx();
    let proto = proto.unwrap_or_else(|| cx.boa.intrinsics().constructors().object().prototype());
    if clasp.is_null() {
        return obj_ptr(&JsObject::from_proto_and_data(Some(proto), ()).upcast());
    }
    let o = JsObject::from_proto_and_data(Some(proto), Native::new(clasp)).upcast();
    obj_ptr_with(&o, clasp, current_raw())
}

#[unsafe(export_name = "_Z12JS_NewObjectP9JSContextPK7JSClass")]
pub unsafe extern "C" fn JS_NewObject(_cx: *mut root::JSContext, clasp: *const root::JSClass) -> *mut root::JSObject {
    new_object(clasp, None)
}

#[unsafe(export_name = "_Z26JS_NewObjectWithGivenProtoP9JSContextPK7JSClassN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_NewObjectWithGivenProto(
    _cx: *mut root::JSContext,
    clasp: *const root::JSClass,
    proto: root::JS::Handle<*mut root::JSObject>,
) -> *mut root::JSObject {
    let p = unsafe { *proto.ptr };
    let o = new_object(clasp, None);
    let target = unsafe { obj(o) };
    // A null proto is an object without one, unlike `JS_NewObject`'s default.
    let proto = (!p.is_null()).then(|| unsafe { obj(p) });
    target.set_prototype(proto);
    o
}

#[unsafe(export_name = "_Z17JS_NewPlainObjectP9JSContext")]
pub unsafe extern "C" fn JS_NewPlainObject(_cx: *mut root::JSContext) -> *mut root::JSObject {
    new_object(std::ptr::null(), None)
}

#[unsafe(export_name = "JS_GetReservedSlot")]
pub unsafe extern "C" fn JS_GetReservedSlot(o: *mut root::JSObject, index: u32, dest: *mut root::JS::Value) {
    let o = unsafe { obj(o) };
    let v = o
        .downcast_ref::<Native>()
        .and_then(|n| n.slots.borrow().get(index as usize).copied())
        .unwrap_or_else(UndefinedValue);
    unsafe { *dest = v };
}

#[unsafe(export_name = "_Z18JS_SetReservedSlotP8JSObjectjRKN2JS5ValueE")]
pub unsafe extern "C" fn JS_SetReservedSlot(o: *mut root::JSObject, index: u32, v: *const root::JS::Value) {
    let o = unsafe { obj(o) };
    let Some(n) = o.downcast_ref::<Native>() else {
        crate::missing("JS_SetReservedSlot on an object without a class");
    };
    let mut slots = n.slots.borrow_mut();
    let i = index as usize;
    if slots.len() <= i {
        slots.resize(i + 1, UndefinedValue());
    }
    slots[i] = unsafe { *v };
}

#[unsafe(export_name = "_ZN2JS15GetRealmPrivateEPNS_5RealmE")]
pub unsafe extern "C" fn GetRealmPrivate(realm: *mut root::JS::Realm) -> *mut std::ffi::c_void {
    unsafe { cell(realm) }.private
}

#[unsafe(export_name = "_ZN2JS15SetRealmPrivateEPNS_5RealmEPv")]
pub unsafe extern "C" fn SetRealmPrivate(realm: *mut root::JS::Realm, data: *mut std::ffi::c_void) {
    unsafe { cell(realm) }.private = data;
}

