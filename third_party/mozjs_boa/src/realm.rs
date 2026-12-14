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
use crate::val::{obj_ptr, obj_ptr_with, realm_of};
use boa_engine::object::host::{HostObject, HostObjectHandler, ordinary};
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::JsResult;
use std::rc::Rc;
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
        let ops = unsafe { (*clasp).cOps };
        if !ops.is_null() && unsafe { (*ops).resolve.is_some() || (*ops).newEnumerate.is_some() } {
            return HostObject::create(Some(proto), Rc::new(Resolving(clasp)));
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

/// A global whose class resolves properties lazily: a miss on an own
/// property runs the class's `resolve` hook (which defines it) and looks
/// again; listing the keys first resolves every name `newEnumerate` reports.
struct Resolving(*const root::JSClass);

impl Resolving {
    fn ops(&self) -> &root::JSClassOps {
        unsafe { &*(*self.0).cOps }
    }
}

impl HostObjectHandler for Resolving {
    fn get_own_property(
        &self,
        o: &JsObject,
        key: &PropertyKey,
        context: &mut boa_engine::Context,
    ) -> JsResult<Option<PropertyDescriptor>> {
        let own = |o: &JsObject, c: &mut boa_engine::Context| ordinary::get_own_property(o, key, c);
        if let Some(d) = own(o, context)? {
            return Ok(Some(d));
        }
        // Boa defines the standard globals while `create_realm` runs, before the object is the realm's
        // global: Servo's hook asserts JS_IsGlobalObject, so it is not called until the realm exists.
        if creating() {
            return Ok(None);
        }
        let Some(resolve) = self.ops().resolve else { return Ok(None) };
        let p = obj_ptr(o);
        // The hook defines the property, and Boa's [[DefineOwnProperty]] looks the key up again: without
        // this guard that lookup re-enters the hook for the same key, unboundedly (a stack overflow).
        let entry = (p as usize, key.clone());
        if RESOLVING.with_borrow(|r| r.contains(&entry)) {
            return Ok(None);
        }
        RESOLVING.with_borrow_mut(|r| r.push(entry.clone()));
        let id = crate::prop::id(key);
        let mut resolved = false;
        let cx = (crate::rt::cx() as *mut crate::rt::Cx).cast();
        let ok = unsafe { resolve(cx, handle(&p), handle(&id), &mut resolved) };
        RESOLVING.with_borrow_mut(|r| r.retain(|e| *e != entry));
        if !ok {
            return Err(crate::exc::take());
        }
        if resolved { own(o, context) } else { Ok(None) }
    }

    fn own_property_keys(&self, o: &JsObject, context: &mut boa_engine::Context) -> JsResult<Vec<PropertyKey>> {
        if let Some(e) = self.ops().newEnumerate.filter(|_| !creating()) {
            let p = obj_ptr(o);
            let mut ids: Vec<root::jsid> = Vec::new();
            let mh = root::JS::MutableHandleIdVector { ptr: (&raw mut ids).cast() };
            let cx = (crate::rt::cx() as *mut crate::rt::Cx).cast();
            if !unsafe { e(cx, handle(&p), mh, false) } {
                return Err(crate::exc::take());
            }
            for id in &ids {
                self.get_own_property(o, &crate::prop::key(id), context)?;
            }
        }
        ordinary::own_property_keys(o, context)
    }
}

thread_local! {
    /// (object, key) pairs whose resolve hook is running.
    static RESOLVING: std::cell::RefCell<Vec<(usize, PropertyKey)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Inside `JS_NewGlobalObject`'s `create_realm`.
fn creating() -> bool {
    !NEXT_GLOBAL.with(std::cell::Cell::get).is_null()
}

fn handle<T>(p: &T) -> root::JS::Handle<T> {
    root::JS::Handle { ptr: p, _phantom_0: std::marker::PhantomData }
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
    let Ok(realm) = realm else {
        NEXT_GLOBAL.with(|c| c.set(std::ptr::null()));
        return std::ptr::null_mut();
    };
    let old = cx.boa.enter_realm(realm.clone());
    let global = cx.boa.global_object();
    // Still `creating()`: the WebAssembly binding below is defined like the standard ones, without the resolve hook.
    // The WebAssembly namespace (wasmtime-backed, memory64 on), one engine for every global in the process.
    static WASM: std::sync::OnceLock<Option<boa_webassembly::Engine>> = std::sync::OnceLock::new();
    let engine = WASM.get_or_init(|| boa_webassembly::Engine::new(&boa_webassembly::default_config()).ok());
    if let Some(engine) = engine
        && let Err(e) = boa_webassembly::register_with_engine(engine.clone(), &mut cx.boa)
    {
        eprintln!("mozjs_boa: WebAssembly not registered: {e}");
    }
    NEXT_GLOBAL.with(|c| c.set(std::ptr::null()));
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

// Boa defines the standard classes when a realm is made: nothing is lazy.

#[unsafe(export_name = "_Z23JS_ResolveStandardClassP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEEPb")]
pub unsafe extern "C" fn JS_ResolveStandardClass(
    _cx: *mut root::JSContext,
    _obj: root::JS::HandleObject,
    _id: root::JS::HandleId,
    resolved: *mut bool,
) -> bool {
    unsafe { *resolved = false };
    true
}

#[unsafe(export_name = "_Z26JS_MayResolveStandardClassRK11JSAtomStateN2JS11PropertyKeyEP8JSObject")]
pub unsafe extern "C" fn JS_MayResolveStandardClass(
    _names: *const root::JSAtomState,
    _id: root::jsid,
    _maybe_obj: *mut root::JSObject,
) -> bool {
    false
}

#[unsafe(export_name = "_Z27JS_EnumerateStandardClassesP9JSContextN2JS6HandleIP8JSObjectEE")]
pub unsafe extern "C" fn JS_EnumerateStandardClasses(_cx: *mut root::JSContext, _obj: root::JS::HandleObject) -> bool {
    true
}

#[unsafe(export_name = "_Z30JS_NewEnumerateStandardClassesP9JSContextN2JS6HandleIP8JSObjectEENS1_13MutableHandleINS1_13StackGCVectorINS1_11PropertyKeyEN2js15TempAllocPolicyEEEEEb")]
pub unsafe extern "C" fn JS_NewEnumerateStandardClasses(
    _cx: *mut root::JSContext,
    _obj: root::JS::HandleObject,
    _properties: root::JS::MutableHandleIdVector,
    _enumerable_only: bool,
) -> bool {
    true
}
