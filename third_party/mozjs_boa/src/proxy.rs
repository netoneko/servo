/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): proxies, the window proxy, property descriptors and id vectors.
//!
//! A proxy is a Boa host object whose internal methods call the `ProxyTraps`
//! jsglue's handler would. A trap Servo leaves out behaves as in SpiderMonkey:
//! a wrapper handler (the window proxy's) forwards it to its target, the
//! object in the private slot; any other handler uses the ordinary algorithm,
//! which reaches the provided traps through the object's own methods.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::raw::{c_uint, c_void};
use std::rc::Rc;

use boa_engine::object::host::{HostObject, HostObjectHandler};
use boa_engine::object::JsPrototype;
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::{Context, JsObject, JsResult, JsValue};
use mozjs_sys::glue;
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::{ObjectValue, UndefinedValue};

use crate::exc::{ok, take};
use crate::prop::{id, key};
use crate::realm::current_raw;
use crate::rt::cx;
use crate::val::{class, from_raw, obj, obj_ptr, obj_ptr_with, to_raw};

/// js::ProxyClass, the class of a proxy made with no class of its own: `JSCLASS_IS_PROXY` is what
/// Servo's `is_dom_proxy` checks before the handler family.
#[unsafe(export_name = "_ZN2js10ProxyClassE")]
pub static PROXY_CLASS: root::JSClass = root::JSClass { flags: root::JSCLASS_IS_PROXY, ..class(c"Proxy") };

struct Handler {
    traps: glue::ProxyTraps,
    extra: *const c_void,
    /// A trap the handler leaves out forwards to the target (wrappers and forwarding handlers).
    wrapper: bool,
    /// In the DOM proxy family (`IsProxyHandlerFamily`): every handler but a true wrapper.
    dom: bool,
}

struct ProxyData {
    handler: *const Handler,
    private: root::JS::Value,
}

thread_local! {
    static PROXIES: RefCell<HashMap<usize, ProxyData>> = RefCell::default();
    static WINDOW_PROXY_CLASS: Cell<*const root::JSClass> = const { Cell::new(std::ptr::null()) };
    static WINDOW_PROXIES: RefCell<HashMap<usize, *mut root::JSObject>> = RefCell::default();
}

/// The address `GetProxyHandlerFamily` names; every handler but a true wrapper is in it.
static FAMILY: u8 = 0;

fn data<R>(p: *mut root::JSObject, f: impl FnOnce(&mut ProxyData) -> R) -> Option<R> {
    PROXIES.with_borrow_mut(|m| m.get_mut(&(p as usize)).map(f))
}

fn handler_of(p: *mut root::JSObject) -> *const Handler {
    data(p, |d| d.handler).unwrap_or(std::ptr::null())
}

fn raw_cx() -> *mut root::JSContext {
    (cx() as *mut crate::rt::Cx).cast()
}

fn handle<T>(p: &T) -> root::JS::Handle<T> {
    root::JS::Handle { ptr: p, _phantom_0: std::marker::PhantomData }
}

fn handle_mut<T>(p: &mut T) -> root::JS::MutableHandle<T> {
    root::JS::MutableHandle { ptr: p, _phantom_0: std::marker::PhantomData }
}

/// A trap's `false` return, as the error it left pending.
fn checked<T>(succeeded: bool, value: T) -> JsResult<T> {
    if succeeded { Ok(value) } else { Err(take()) }
}

fn op_ok(r: &root::JS::ObjectOpResult) -> bool {
    r.code_ == root::JS::ObjectOpResult_SpecialCodes::OkCode as usize
}

fn op_result() -> root::JS::ObjectOpResult {
    root::JS::ObjectOpResult { code_: root::JS::ObjectOpResult_SpecialCodes::Uninitialized as usize }
}

// Descriptors.

pub fn desc_to_boa(d: &root::JS::PropertyDescriptor) -> PropertyDescriptor {
    let mut b = PropertyDescriptor::builder();
    if d.hasConfigurable_() {
        b = b.configurable(d.configurable_());
    }
    if d.hasEnumerable_() {
        b = b.enumerable(d.enumerable_());
    }
    if d.hasWritable_() {
        b = b.writable(d.writable_());
    }
    if d.hasValue_() {
        b = b.value(from_raw(&d.value_));
    }
    if d.hasGetter_() {
        b = b.get(if d.getter_.is_null() { JsValue::undefined() } else { unsafe { obj(d.getter_) }.into() });
    }
    if d.hasSetter_() {
        b = b.set(if d.setter_.is_null() { JsValue::undefined() } else { unsafe { obj(d.setter_) }.into() });
    }
    b.build()
}

fn fn_ptr(v: &JsValue) -> *mut root::JSObject {
    v.as_object().map_or(std::ptr::null_mut(), |o| obj_ptr(&o))
}

pub fn desc_from_boa(d: &PropertyDescriptor) -> root::JS::PropertyDescriptor {
    let mut r = root::JS::PropertyDescriptor::default();
    if let Some(c) = d.configurable() {
        r.set_hasConfigurable_(true);
        r.set_configurable_(c);
    }
    if let Some(e) = d.enumerable() {
        r.set_hasEnumerable_(true);
        r.set_enumerable_(e);
    }
    if let Some(w) = d.writable() {
        r.set_hasWritable_(true);
        r.set_writable_(w);
    }
    if let Some(v) = d.value() {
        r.set_hasValue_(true);
        r.value_ = to_raw(v);
    }
    if let Some(g) = d.get() {
        r.set_hasGetter_(true);
        r.getter_ = fn_ptr(g);
    }
    if let Some(s) = d.set() {
        r.set_hasSetter_(true);
        r.setter_ = fn_ptr(s);
    }
    r
}

// The host object handler.

struct Traps(*const Handler);

impl Traps {
    fn h(&self) -> &Handler {
        unsafe { &*self.0 }
    }

    /// The wrapper's target, when this is a wrapper handler.
    fn target(&self, o: &JsObject) -> Option<JsObject> {
        if !self.h().wrapper {
            return None;
        }
        let p = data(obj_ptr(o), |d| d.private)?;
        p.is_object().then(|| unsafe { obj(p.to_object()) })
    }
}

impl HostObjectHandler for Traps {
    fn get_prototype_of(&self, o: &JsObject, context: &mut Context) -> JsResult<JsPrototype> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.getPrototypeIfOrdinary {
            let (mut ordinary, mut proto) = (false, std::ptr::null_mut());
            let r = unsafe { t(raw_cx(), handle(&p), &mut ordinary, handle_mut(&mut proto)) };
            checked(r, ())?;
            if !ordinary {
                return Ok((!proto.is_null()).then(|| unsafe { obj(proto) }));
            }
        } else if let Some(t) = self.h().traps.getPrototype {
            let mut proto = std::ptr::null_mut();
            let r = unsafe { t(raw_cx(), handle(&p), handle_mut(&mut proto)) };
            return checked(r, (!proto.is_null()).then(|| unsafe { obj(proto) }));
        } else if let Some(t) = self.target(o) {
            return t.get_prototype_of(context);
        }
        Ok(o.prototype())
    }

    fn set_prototype_of(&self, o: &JsObject, proto: JsPrototype, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.setPrototype {
            let pr = proto.as_ref().map_or(std::ptr::null_mut(), obj_ptr);
            let mut res = op_result();
            let r = unsafe { t(raw_cx(), handle(&p), handle(&pr), &mut res) };
            return checked(r, op_ok(&res));
        }
        if let Some(t) = self.target(o) {
            return t.set_prototype_of(proto, context);
        }
        Ok(o.set_prototype(proto))
    }

    fn is_extensible(&self, o: &JsObject, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.isExtensible {
            let mut b = false;
            let r = unsafe { t(raw_cx(), handle(&p), &mut b) };
            return checked(r, b);
        }
        match self.target(o) {
            Some(t) => t.is_extensible(context),
            None => Ok(true),
        }
    }

    fn prevent_extensions(&self, o: &JsObject, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.preventExtensions {
            let mut res = op_result();
            let r = unsafe { t(raw_cx(), handle(&p), &mut res) };
            return checked(r, op_ok(&res));
        }
        match self.target(o) {
            Some(t) => t.prevent_extensions(context),
            None => Ok(false),
        }
    }

    fn get_own_property(&self, o: &JsObject, k: &PropertyKey, context: &mut Context) -> JsResult<Option<PropertyDescriptor>> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.getOwnPropertyDescriptor {
            let i = id(k);
            let mut d = root::JS::PropertyDescriptor::default();
            let mut none = true;
            let r = unsafe { t(raw_cx(), handle(&p), handle(&i), handle_mut(&mut d), &mut none) };
            return checked(r, (!none).then(|| desc_to_boa(&d)));
        }
        match self.target(o) {
            Some(t) => t.get_own_property_descriptor(k, context),
            None => Ok(None),
        }
    }

    fn define_own_property(&self, o: &JsObject, k: &PropertyKey, desc: PropertyDescriptor, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.defineProperty {
            let i = id(k);
            let d = desc_from_boa(&desc);
            let mut res = op_result();
            let r = unsafe { t(raw_cx(), handle(&p), handle(&i), handle(&d), &mut res) };
            return checked(r, op_ok(&res));
        }
        match self.target(o) {
            Some(t) => t.define_own_property(k, desc, context),
            None => Ok(false),
        }
    }

    fn has_property(&self, o: &JsObject, k: &PropertyKey, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.has {
            let i = id(k);
            let mut b = false;
            let r = unsafe { t(raw_cx(), handle(&p), handle(&i), &mut b) };
            return checked(r, b);
        }
        if let Some(t) = self.target(o) {
            return t.has_property(k.clone(), context);
        }
        if self.get_own_property(o, k, context)?.is_some() {
            return Ok(true);
        }
        match self.get_prototype_of(o, context)? {
            Some(proto) => proto.has_property(k.clone(), context),
            None => Ok(false),
        }
    }

    fn get(&self, o: &JsObject, k: &PropertyKey, receiver: JsValue, context: &mut Context) -> JsResult<JsValue> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.get {
            let i = id(k);
            let rv = to_raw(&receiver);
            let mut v = UndefinedValue();
            let r = unsafe { t(raw_cx(), handle(&p), handle(&rv), handle(&i), handle_mut(&mut v)) };
            return checked(r, from_raw(&v));
        }
        if let Some(t) = self.target(o) {
            return t.get_with_receiver(k, receiver, context);
        }
        match self.get_own_property(o, k, context)? {
            Some(d) if d.is_data_descriptor() => Ok(d.value().cloned().unwrap_or_default()),
            Some(d) => match d.get().and_then(JsValue::as_callable) {
                Some(g) => g.call(&receiver, &[], context),
                None => Ok(JsValue::undefined()),
            },
            None => match self.get_prototype_of(o, context)? {
                Some(proto) => proto.get_with_receiver(k, receiver, context),
                None => Ok(JsValue::undefined()),
            },
        }
    }

    fn set(&self, o: &JsObject, k: PropertyKey, value: JsValue, receiver: JsValue, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.set {
            let i = id(&k);
            let (v, rv) = (to_raw(&value), to_raw(&receiver));
            let mut res = op_result();
            let r = unsafe { t(raw_cx(), handle(&p), handle(&i), handle(&v), handle(&rv), &mut res) };
            return checked(r, op_ok(&res));
        }
        if let Some(t) = self.target(o) {
            return t.set_with_receiver(k, value, receiver, context);
        }
        // SpiderMonkey's BaseProxyHandler::set: an own data property, else define on the receiver.
        let Some(r) = receiver.as_object() else { return Ok(false) };
        let d = PropertyDescriptor::builder().value(value).writable(true).enumerable(true).configurable(true).build();
        r.define_own_property(&k, d, context)
    }

    fn delete(&self, o: &JsObject, k: &PropertyKey, context: &mut Context) -> JsResult<bool> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.delete_ {
            let i = id(k);
            let mut res = op_result();
            let r = unsafe { t(raw_cx(), handle(&p), handle(&i), &mut res) };
            return checked(r, op_ok(&res));
        }
        match self.target(o) {
            Some(t) => t.delete_property(k, context),
            None => Ok(true),
        }
    }

    fn own_property_keys(&self, o: &JsObject, context: &mut Context) -> JsResult<Vec<PropertyKey>> {
        let p = obj_ptr(o);
        if let Some(t) = self.h().traps.ownPropertyKeys {
            let mut v: Vec<root::jsid> = Vec::new();
            let mh = root::JS::MutableHandleIdVector { ptr: (&raw mut v).cast() };
            let r = unsafe { t(raw_cx(), handle(&p), mh) };
            return checked(r, v.iter().map(key).collect());
        }
        match self.target(o) {
            Some(t) => t.own_property_keys(context),
            None => Ok(Vec::new()),
        }
    }
}

// Handlers and proxy objects.

#[unsafe(export_name = "CreateProxyHandler")]
pub unsafe extern "C" fn CreateProxyHandler(traps: *const glue::ProxyTraps, extra: *const c_void) -> *const c_void {
    Box::into_raw(Box::new(Handler { traps: unsafe { *traps }, extra, wrapper: false, dom: true })).cast()
}

/// js::ForwardingProxyHandler: a trap the handler leaves out forwards to the target, as a wrapper's does.
#[unsafe(export_name = "CreateForwardingProxyHandler")]
pub unsafe extern "C" fn CreateForwardingProxyHandler(traps: *const glue::ProxyTraps, extra: *const c_void) -> *const c_void {
    Box::into_raw(Box::new(Handler { traps: unsafe { *traps }, extra, wrapper: true, dom: true })).cast()
}

#[unsafe(export_name = "CreateWrapperProxyHandler")]
pub unsafe extern "C" fn CreateWrapperProxyHandler(traps: *const glue::ProxyTraps) -> *const c_void {
    Box::into_raw(Box::new(Handler { traps: unsafe { *traps }, extra: std::ptr::null(), wrapper: true, dom: false })).cast()
}

fn new_proxy(handler: *const c_void, private: root::JS::Value, proto: *mut root::JSObject, clasp: *const root::JSClass) -> *mut root::JSObject {
    let handler = handler.cast::<Handler>();
    let proto = (!proto.is_null()).then(|| unsafe { obj(proto) });
    let o = HostObject::create(proto, Rc::new(Traps(handler)));
    let clasp = if clasp.is_null() { &raw const PROXY_CLASS } else { clasp };
    let p = obj_ptr_with(&o, clasp, current_raw());
    PROXIES.with_borrow_mut(|m| m.insert(p as usize, ProxyData { handler, private }));
    p
}

#[unsafe(export_name = "NewProxyObject")]
pub unsafe extern "C" fn NewProxyObject(
    _cx: *mut root::JSContext,
    handler: *const c_void,
    private: root::JS::HandleValue,
    proto: *mut root::JSObject,
    clasp: *const root::JSClass,
    _lazy_proto: bool,
) -> *mut root::JSObject {
    new_proxy(handler, unsafe { *private.ptr }, proto, clasp)
}

#[unsafe(export_name = "NewWindowProxy")]
pub unsafe extern "C" fn NewWindowProxy(
    _cx: *mut root::JSContext,
    global: root::JS::HandleObject,
    handler: *const c_void,
) -> *mut root::JSObject {
    let g = unsafe { *global.ptr };
    new_proxy(handler, ObjectValue(g), std::ptr::null_mut(), WINDOW_PROXY_CLASS.with(Cell::get))
}

#[unsafe(export_name = "_ZN2js19SetWindowProxyClassEP9JSContextPK7JSClass")]
pub unsafe extern "C" fn SetWindowProxyClass(_cx: *mut root::JSContext, clasp: *const root::JSClass) {
    WINDOW_PROXY_CLASS.with(|c| c.set(clasp));
}

#[unsafe(export_name = "_ZN2js14SetWindowProxyEP9JSContextN2JS6HandleIP8JSObjectEES6_")]
pub unsafe extern "C" fn SetWindowProxy(
    _cx: *mut root::JSContext,
    global: root::JS::Handle<*mut root::JSObject>,
    proxy: root::JS::Handle<*mut root::JSObject>,
) {
    let (g, p) = unsafe { (*global.ptr, *proxy.ptr) };
    WINDOW_PROXIES.with_borrow_mut(|m| m.insert(g as usize, p));
}

#[unsafe(export_name = "_ZN2js6detail25ToWindowProxyIfWindowSlowEP8JSObject")]
pub unsafe extern "C" fn ToWindowProxyIfWindowSlow(o: *mut root::JSObject) -> *mut root::JSObject {
    WINDOW_PROXIES.with_borrow(|m| m.get(&(o as usize)).copied()).unwrap_or(o)
}

#[unsafe(export_name = "GetProxyHandler")]
pub unsafe extern "C" fn GetProxyHandler(o: *mut root::JSObject) -> *const c_void {
    handler_of(o).cast()
}

#[unsafe(export_name = "GetProxyHandlerExtra")]
pub unsafe extern "C" fn GetProxyHandlerExtra(o: *mut root::JSObject) -> *const c_void {
    let h = handler_of(o);
    if h.is_null() { std::ptr::null() } else { unsafe { (*h).extra } }
}

#[unsafe(export_name = "GetProxyHandlerFamily")]
pub unsafe extern "C" fn GetProxyHandlerFamily() -> *const c_void {
    (&raw const FAMILY).cast()
}

#[unsafe(export_name = "IsProxyHandlerFamily")]
pub unsafe extern "C" fn IsProxyHandlerFamily(o: *mut root::JSObject) -> bool {
    let h = handler_of(o);
    !h.is_null() && unsafe { (*h).dom }
}

#[unsafe(export_name = "GetProxyPrivate")]
pub unsafe extern "C" fn GetProxyPrivate(o: *mut root::JSObject, dest: *mut root::JS::Value) {
    unsafe { *dest = data(o, |d| d.private).unwrap_or_else(UndefinedValue) };
}

#[unsafe(export_name = "SetProxyPrivate")]
pub unsafe extern "C" fn SetProxyPrivate(o: *mut root::JSObject, v: *const root::JS::Value) {
    data(o, |d| d.private = unsafe { *v });
}

#[unsafe(export_name = "GetProxyReservedSlot")]
pub unsafe extern "C" fn GetProxyReservedSlot(o: *mut root::JSObject, slot: u32, dest: *mut root::JS::Value) {
    unsafe { crate::obj::JS_GetReservedSlot(o, slot, dest) }
}

#[unsafe(export_name = "SetProxyReservedSlot")]
pub unsafe extern "C" fn SetProxyReservedSlot(o: *mut root::JSObject, slot: u32, v: *const root::JS::Value) {
    unsafe { crate::obj::JS_SetReservedSlot(o, slot, v) }
}

/// One compartment, so no cross-compartment wrappers; the only wrapper is the window proxy (a handler from
/// `CreateWrapperProxyHandler`), whose target is its private value, the Window. Servo unwraps `this` with
/// these before its DOM class check, so `window.addEventListener` reaches the Window.
fn wrapper_target(o: *mut root::JSObject) -> Option<*mut root::JSObject> {
    let h = handler_of(o);
    if h.is_null() || unsafe { !(*h).wrapper || (*h).dom } {
        return None;
    }
    data(o, |d| d.private).filter(|v| v.is_object()).map(|v| v.to_object())
}

fn unwrap(mut o: *mut root::JSObject, stop_at_window_proxy: bool) -> *mut root::JSObject {
    while let Some(t) = wrapper_target(o) {
        if stop_at_window_proxy && unsafe { crate::misc::IsWindowProxy(o) } {
            break;
        }
        o = t;
    }
    o
}

#[unsafe(export_name = "IsWrapper")]
pub unsafe extern "C" fn IsWrapper(o: *mut root::JSObject) -> bool {
    wrapper_target(o).is_some()
}

#[unsafe(export_name = "UnwrapObjectStatic")]
pub unsafe extern "C" fn UnwrapObjectStatic(o: *mut root::JSObject) -> *mut root::JSObject {
    unwrap(o, true)
}

#[unsafe(export_name = "UnwrapObjectDynamic")]
pub unsafe extern "C" fn UnwrapObjectDynamic(o: *mut root::JSObject, _cx: *mut root::JSContext, stop: bool) -> *mut root::JSObject {
    unwrap(o, stop)
}

#[unsafe(export_name = "UncheckedUnwrapObject")]
pub unsafe extern "C" fn UncheckedUnwrapObject(o: *mut root::JSObject, stop: bool) -> *mut root::JSObject {
    unwrap(o, stop)
}

#[unsafe(export_name = "_ZN2js19CheckedUnwrapStaticEP8JSObject")]
pub unsafe extern "C" fn CheckedUnwrapStatic(o: *mut root::JSObject) -> *mut root::JSObject {
    unwrap(o, true)
}

#[unsafe(export_name = "_Z16JS_IsDeadWrapperP8JSObject")]
pub unsafe extern "C" fn JS_IsDeadWrapper(_o: *mut root::JSObject) -> bool {
    false
}

#[unsafe(export_name = "_ZN2JS22SetDOMProxyInformationEPKvPFNS_21DOMProxyShadowsResultEP9JSContextNS_6HandleIP8JSObjectEENS5_INS_11PropertyKeyEEEES1_")]
pub unsafe extern "C" fn SetDOMProxyInformation(
    _family: *const c_void,
    _check: root::JS::DOMProxyShadowsCheck,
    _remote_family: *const c_void,
) {
}

#[unsafe(export_name = "InvokeGetOwnPropertyDescriptor")]
pub unsafe extern "C" fn InvokeGetOwnPropertyDescriptor(
    handler: *const c_void,
    c: *mut root::JSContext,
    proxy: root::JS::HandleObject,
    i: root::JS::HandleId,
    desc: root::JS::MutableHandle<root::JS::PropertyDescriptor>,
    none: *mut bool,
) -> bool {
    let h = unsafe { &*handler.cast::<Handler>() };
    match h.traps.getOwnPropertyDescriptor {
        Some(t) => unsafe { t(c, proxy, i, desc, none) },
        None => unsafe { JS_GetOwnPropertyDescriptorById(c, proxy, i, desc, none) },
    }
}

#[unsafe(export_name = "InvokeHasOwn")]
pub unsafe extern "C" fn InvokeHasOwn(
    handler: *const c_void,
    c: *mut root::JSContext,
    proxy: root::JS::HandleObject,
    i: root::JS::HandleId,
    bp: *mut bool,
) -> bool {
    let h = unsafe { &*handler.cast::<Handler>() };
    match h.traps.hasOwn {
        Some(t) => unsafe { t(c, proxy, i, bp) },
        None => {
            let (mut d, mut none) = (root::JS::PropertyDescriptor::default(), true);
            let r = unsafe { InvokeGetOwnPropertyDescriptor(handler, c, proxy, i, handle_mut(&mut d), &mut none) };
            unsafe { *bp = !none };
            r
        }
    }
}

// Descriptor-level property operations.

#[unsafe(export_name = "_ZN4glue31JS_GetOwnPropertyDescriptorByIdEP9JSContextN2JS6HandleIP8JSObjectEENS3_INS2_11PropertyKeyEEENS2_13MutableHandleINS2_18PropertyDescriptorEEEPb")]
pub unsafe extern "C" fn JS_GetOwnPropertyDescriptorById(
    _cx: *mut root::JSContext,
    o: root::JS::HandleObject,
    i: root::JS::HandleId,
    desc: root::JS::MutableHandle<root::JS::PropertyDescriptor>,
    none: *mut bool,
) -> bool {
    let r = unsafe { obj(*o.ptr) }.get_own_property_descriptor(&key(unsafe { &*i.ptr }), &mut cx().boa);
    ok(r)
        .map(|d| unsafe {
            *none = d.is_none();
            if let Some(d) = d {
                *desc.ptr = desc_from_boa(&d);
            }
        })
        .is_some()
}

#[unsafe(export_name = "_ZN4glue28JS_GetPropertyDescriptorByIdEP9JSContextN2JS6HandleIP8JSObjectEENS3_INS2_11PropertyKeyEEENS2_13MutableHandleINS2_18PropertyDescriptorEEENS9_IS5_EEPb")]
pub unsafe extern "C" fn JS_GetPropertyDescriptorById(
    c: *mut root::JSContext,
    o: root::JS::HandleObject,
    i: root::JS::HandleId,
    desc: root::JS::MutableHandle<root::JS::PropertyDescriptor>,
    holder: root::JS::MutableHandleObject,
    none: *mut bool,
) -> bool {
    let mut cur = unsafe { *o.ptr };
    while !cur.is_null() {
        if !unsafe { JS_GetOwnPropertyDescriptorById(c, handle(&cur), i, desc, none) } {
            return false;
        }
        if !unsafe { *none } {
            unsafe { *holder.ptr = cur };
            return true;
        }
        let Some(p) = ok(unsafe { obj(cur) }.get_prototype_of(&mut cx().boa)) else { return false };
        cur = p.as_ref().map_or(std::ptr::null_mut(), obj_ptr);
    }
    unsafe { *holder.ptr = std::ptr::null_mut() };
    true
}

fn define_by_id(o: *mut root::JSObject, i: &root::jsid, d: &root::JS::PropertyDescriptor) -> Option<bool> {
    ok(unsafe { obj(o) }.define_own_property(&key(i), desc_to_boa(d), &mut cx().boa))
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_18PropertyDescriptorEEERNS1_14ObjectOpResultE")]
pub unsafe extern "C" fn JS_DefinePropertyById(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    i: root::JS::Handle<root::jsid>,
    desc: root::JS::Handle<root::JS::PropertyDescriptor>,
    result: *mut root::JS::ObjectOpResult,
) -> bool {
    match unsafe { define_by_id(*o.ptr, &*i.ptr, &*desc.ptr) } {
        Some(done) => {
            unsafe {
                (*result).code_ = if done {
                    root::JS::ObjectOpResult_SpecialCodes::OkCode as usize
                } else {
                    root::JSErrNum::JSMSG_CANT_DEFINE_PROP_OBJECT_NOT_EXTENSIBLE as usize
                };
            }
            true
        }
        None => false,
    }
}

#[unsafe(export_name = "_Z21JS_DefinePropertyByIdP9JSContextN2JS6HandleIP8JSObjectEENS2_INS1_11PropertyKeyEEENS2_INS1_18PropertyDescriptorEEE")]
pub unsafe extern "C" fn JS_DefinePropertyById1(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    i: root::JS::Handle<root::jsid>,
    desc: root::JS::Handle<root::JS::PropertyDescriptor>,
) -> bool {
    match unsafe { define_by_id(*o.ptr, &*i.ptr, &*desc.ptr) } {
        Some(true) => true,
        Some(false) => crate::exc::throw(boa_engine::JsNativeError::typ().with_message("cannot define property").into()),
        None => false,
    }
}

#[unsafe(export_name = "SetDataPropertyDescriptor")]
pub unsafe extern "C" fn SetDataPropertyDescriptor(
    desc: root::JS::MutableHandle<root::JS::PropertyDescriptor>,
    value: root::JS::HandleValue,
    attrs: u32,
) {
    let mut d = root::JS::PropertyDescriptor::default();
    d.set_hasConfigurable_(true);
    d.set_configurable_(attrs & root::JSPROP_PERMANENT as u32 == 0);
    d.set_hasEnumerable_(true);
    d.set_enumerable_(attrs & root::JSPROP_ENUMERATE as u32 != 0);
    d.set_hasWritable_(true);
    d.set_writable_(attrs & root::JSPROP_READONLY as u32 == 0);
    d.set_hasValue_(true);
    d.value_ = unsafe { *value.ptr };
    unsafe { *desc.ptr = d };
}

#[unsafe(export_name = "SetAccessorPropertyDescriptor")]
pub unsafe extern "C" fn SetAccessorPropertyDescriptor(
    desc: root::JS::MutableHandle<root::JS::PropertyDescriptor>,
    getter: root::JS::HandleObject,
    setter: root::JS::HandleObject,
    attrs: u32,
) {
    let mut d = root::JS::PropertyDescriptor::default();
    d.set_hasConfigurable_(true);
    d.set_configurable_(attrs & root::JSPROP_PERMANENT as u32 == 0);
    d.set_hasEnumerable_(true);
    d.set_enumerable_(attrs & root::JSPROP_ENUMERATE as u32 != 0);
    d.set_hasGetter_(true);
    d.getter_ = unsafe { *getter.ptr };
    d.set_hasSetter_(true);
    d.setter_ = unsafe { *setter.ptr };
    unsafe { *desc.ptr = d };
}

// Id vectors: a `Vec<jsid>` behind every pointer mozjs holds.

#[unsafe(export_name = "CreateRootedIdVector")]
pub unsafe extern "C" fn CreateRootedIdVector(_cx: *mut root::JSContext) -> *mut root::JS::PersistentRootedIdVector {
    Box::into_raw(Box::new(Vec::<root::jsid>::new())).cast()
}

#[unsafe(export_name = "GetIdVectorAddress")]
pub unsafe extern "C" fn GetIdVectorAddress(v: *mut root::JS::PersistentRootedIdVector) -> *mut c_void {
    v.cast()
}

#[unsafe(export_name = "SliceRootedIdVector")]
pub unsafe extern "C" fn SliceRootedIdVector(v: *const root::JS::PersistentRootedIdVector, length: *mut usize) -> *const root::jsid {
    let v = unsafe { &*v.cast::<Vec<root::jsid>>() };
    unsafe { *length = v.len() };
    v.as_ptr()
}

#[unsafe(export_name = "DestroyRootedIdVector")]
pub unsafe extern "C" fn DestroyRootedIdVector(v: *mut root::JS::PersistentRootedIdVector) {
    drop(unsafe { Box::from_raw(v.cast::<Vec<root::jsid>>()) });
}

#[unsafe(export_name = "AppendToIdVector")]
pub unsafe extern "C" fn AppendToIdVector(v: root::JS::MutableHandleIdVector, i: root::JS::HandleId) -> bool {
    unsafe { (*v.ptr.cast::<Vec<root::jsid>>()).push(*i.ptr) };
    true
}

const JSITER_OWNONLY: c_uint = 0x8;
const JSITER_HIDDEN: c_uint = 0x10;
const JSITER_SYMBOLS: c_uint = 0x20;
const JSITER_SYMBOLSONLY: c_uint = 0x40;

#[unsafe(export_name = "_ZN2js15GetPropertyKeysEP9JSContextN2JS6HandleIP8JSObjectEEjNS2_13MutableHandleINS2_13StackGCVectorINS2_11PropertyKeyENS_15TempAllocPolicyEEEEE")]
pub unsafe extern "C" fn GetPropertyKeys(
    _cx: *mut root::JSContext,
    o: root::JS::HandleObject,
    flags: c_uint,
    props: root::JS::MutableHandleIdVector,
) -> bool {
    let out = unsafe { &mut *props.ptr.cast::<Vec<root::jsid>>() };
    let context = &mut cx().boa;
    let mut cur = Some(unsafe { obj(*o.ptr) });
    let mut seen = std::collections::HashSet::new();
    while let Some(c) = cur {
        let Some(keys) = ok(c.own_property_keys(context)) else { return false };
        for k in keys {
            let symbol = matches!(k, PropertyKey::Symbol(_));
            if (symbol && flags & (JSITER_SYMBOLS | JSITER_SYMBOLSONLY) == 0) || (!symbol && flags & JSITER_SYMBOLSONLY != 0) {
                continue;
            }
            if !seen.insert(k.clone()) {
                continue;
            }
            if flags & JSITER_HIDDEN == 0 {
                let Some(d) = ok(c.get_own_property_descriptor(&k, context)) else { return false };
                if !d.is_some_and(|d| d.enumerable() == Some(true)) {
                    continue;
                }
            }
            out.push(id(&k));
        }
        if flags & JSITER_OWNONLY != 0 {
            break;
        }
        let Some(p) = ok(c.get_prototype_of(context)) else { return false };
        cur = p;
    }
    true
}

/// The class `SetWindowProxyClass` registered.
pub fn window_proxy_class() -> *const root::JSClass {
    WINDOW_PROXY_CLASS.with(Cell::get)
}

/// A window is a global with a window proxy.
#[unsafe(export_name = "_ZN2js6detail12IsWindowSlowEP8JSObject")]
pub unsafe extern "C" fn IsWindowSlow(o: *mut root::JSObject) -> bool {
    WINDOW_PROXIES.with_borrow(|m| m.contains_key(&(o as usize)))
}
