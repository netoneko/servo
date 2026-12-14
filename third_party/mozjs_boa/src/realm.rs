/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): realms and their globals.
//!
//! A `JS::Realm*` is a [`RealmCell`] holding the Boa `Realm`. `JS_NewGlobalObject`
//! creates a Boa realm whose global object is made by [`Hooks`] with the
//! embedder's class, so the global carries reserved slots like any class object.
//! Entering a realm switches the Boa context's realm and `RootingContext::realm_`
//! together.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::Cell;
use std::ffi::c_void;

use boa_engine::context::HostHooks;
use boa_engine::context::intrinsics::Intrinsics;
use boa_engine::realm::Realm;
use boa_engine::JsObject;

use crate::obj::Native;
use crate::rt::{cx, from_raw};
use crate::val::{obj_ptr_with, realm_of};
use mozjs_sys::jsapi as root;

pub struct RealmCell {
    pub realm: Realm,
    pub global: *mut root::JSObject,
    pub principals: *mut root::JSPrincipals,
    pub private: *mut c_void,
}

thread_local! {
    /// The class `JS_NewGlobalObject` is creating a global of, for [`Hooks`].
    static NEXT_GLOBAL: Cell<*const root::JSClass> = const { Cell::new(std::ptr::null()) };
}

/// Makes each new realm's global an object of the class being created.
pub struct Hooks;

impl HostHooks for Hooks {
    fn create_global_object(&self, intrinsics: &Intrinsics) -> JsObject {
        let clasp = NEXT_GLOBAL.with(Cell::get);
        let proto = intrinsics.constructors().object().prototype();
        if clasp.is_null() {
            return JsObject::from_proto_and_data(Some(proto), ()).upcast();
        }
        JsObject::from_proto_and_data(Some(proto), Native::new(clasp)).upcast()
    }

    fn promise_rejection_tracker(
        &self,
        promise: &JsObject<boa_engine::builtins::promise::Promise>,
        operation: boa_engine::builtins::promise::OperationType,
        _context: &mut boa_engine::Context,
    ) {
        crate::jobs::track(&promise.clone().upcast(), operation);
    }
}

/// The realm the current context is in.
pub fn current_raw() -> *mut root::JS::Realm {
    cx().rooting.realm_
}

pub unsafe fn cell<'a>(realm: *mut root::JS::Realm) -> &'a mut RealmCell {
    unsafe { &mut *realm.cast::<RealmCell>() }
}

#[unsafe(export_name = "_Z18JS_NewGlobalObjectP9JSContextPK7JSClassP12JSPrincipalsN2JS21OnNewGlobalHookOptionERKNS6_12RealmOptionsE")]
pub unsafe extern "C" fn JS_NewGlobalObject(
    cx: *mut root::JSContext,
    clasp: *const root::JSClass,
    principals: *mut root::JSPrincipals,
    _hook: root::JS::OnNewGlobalHookOption,
    _options: *const root::JS::RealmOptions,
) -> *mut root::JSObject {
    let cx = unsafe { from_raw(cx) };
    NEXT_GLOBAL.with(|c| c.set(clasp));
    let realm = cx.boa.create_realm();
    NEXT_GLOBAL.with(|c| c.set(std::ptr::null()));
    let Ok(realm) = realm else {
        return std::ptr::null_mut();
    };
    let old = cx.boa.enter_realm(realm.clone());
    let global = cx.boa.global_object();
    cx.boa.enter_realm(old);
    let rc = Box::into_raw(Box::new(RealmCell {
        realm,
        global: std::ptr::null_mut(),
        principals,
        private: std::ptr::null_mut(),
    }));
    let p = obj_ptr_with(&global, clasp, rc.cast());
    unsafe { (*rc).global = p };
    p
}

#[unsafe(export_name = "_Z24JS_FireOnNewGlobalObjectP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_FireOnNewGlobalObject(_cx: *mut root::JSContext, _global: root::JS::HandleObject) {}

#[unsafe(export_name = "_ZN2JS10EnterRealmEP9JSContextP8JSObject")]
pub unsafe extern "C" fn EnterRealm(cx: *mut root::JSContext, target: *mut root::JSObject) -> *mut root::JS::Realm {
    let realm = unsafe { realm_of(target) };
    let old = unsafe { from_raw(cx) }.rooting.realm_;
    unsafe { set_realm(cx, realm) };
    old
}

#[unsafe(export_name = "_ZN2JS10LeaveRealmEP9JSContextPNS_5RealmE")]
pub unsafe extern "C" fn LeaveRealm(cx: *mut root::JSContext, old: *mut root::JS::Realm) {
    unsafe { set_realm(cx, old) };
}

unsafe fn set_realm(cx: *mut root::JSContext, realm: *mut root::JS::Realm) {
    let cx = unsafe { from_raw(cx) };
    cx.rooting.realm_ = realm;
    if !realm.is_null() {
        let r = unsafe { cell(realm) }.realm.clone();
        cx.boa.enter_realm(r);
    }
}

#[unsafe(export_name = "_ZN2JS21GetCurrentRealmOrNullEP9JSContext")]
pub unsafe extern "C" fn GetCurrentRealmOrNull(cx: *mut root::JSContext) -> *mut root::JS::Realm {
    unsafe { from_raw(cx) }.rooting.realm_
}

#[unsafe(export_name = "_ZN2JS20GetObjectRealmOrNullEP8JSObject")]
pub unsafe extern "C" fn GetObjectRealmOrNull(obj: *mut root::JSObject) -> *mut root::JS::Realm {
    unsafe { realm_of(obj) }
}

#[unsafe(export_name = "_ZN2JS20GetRealmGlobalOrNullEPNS_5RealmE")]
pub unsafe extern "C" fn GetRealmGlobalOrNull(realm: *mut root::JS::Realm) -> *mut root::JSObject {
    if realm.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { cell(realm) }.global
}

#[unsafe(export_name = "_ZN2JS19CurrentGlobalOrNullEP9JSContext")]
pub unsafe extern "C" fn CurrentGlobalOrNull(cx: *mut root::JSContext) -> *mut root::JSObject {
    unsafe { GetRealmGlobalOrNull(from_raw(cx).rooting.realm_) }
}

#[unsafe(export_name = "_ZN2JS21GetNonCCWObjectGlobalEP8JSObject")]
pub unsafe extern "C" fn GetNonCCWObjectGlobal(obj: *mut root::JSObject) -> *mut root::JSObject {
    unsafe { GetRealmGlobalOrNull(realm_of(obj)) }
}

#[unsafe(export_name = "_ZN2JS18GetRealmPrincipalsEPNS_5RealmE")]
pub unsafe extern "C" fn GetRealmPrincipals(realm: *mut root::JS::Realm) -> *mut root::JSPrincipals {
    unsafe { cell(realm) }.principals
}

#[unsafe(export_name = "_ZN2JS18SetRealmPrincipalsEPNS_5RealmEP12JSPrincipals")]
pub unsafe extern "C" fn SetRealmPrincipals(realm: *mut root::JS::Realm, principals: *mut root::JSPrincipals) {
    unsafe { cell(realm) }.principals = principals;
}
