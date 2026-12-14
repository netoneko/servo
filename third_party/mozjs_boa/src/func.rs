/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): native functions, the spec arrays that define them, and JIT info.
//!
//! A `JSNative` is `fn(cx, argc, vp) -> bool` over SpiderMonkey's call layout:
//! `vp[0]` the callee (and on return the result), `vp[1]` `this` (or the magic
//! `JS_IS_CONSTRUCTING`), the arguments, and under `new` the new target after
//! them. [`native`] wraps one as a Boa function that builds that array. A DOM
//! method's `JSJitInfo` is looked up by its callee, so each wrapped function
//! records its own.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::rc::Rc;

use boa_engine::object::FunctionObjectBuilder;
use boa_engine::property::{PropertyDescriptor, PropertyKey};
use boa_engine::{js_string, Context, JsObject, JsResult, JsString, JsValue, NativeFunction};
use boa_gc::{Finalize, Trace};
use mozjs_sys::jsapi as root;
use mozjs_sys::jsval::{ObjectValue, UndefinedValue};

use crate::exc::{ok, take};
use crate::rt::cx;
use crate::val::{from_raw, obj, obj_ptr, to_raw};

thread_local! {
    /// Each wrapped native's `JSJitInfo` (null for none), by its `JSObject*`.
    static JIT_INFO: RefCell<HashMap<usize, *const root::JSJitInfo>> = RefCell::default();
    /// Each wrapped native's `JSNative`, for `JS_IsNativeFunction`.
    static OPS: RefCell<HashMap<usize, usize>> = RefCell::default();
}

type Op = unsafe extern "C" fn(*mut root::JSContext, u32, *mut root::JS::Value) -> bool;

#[derive(Trace, Finalize)]
struct Captures {
    #[unsafe_ignore_trace]
    op: Op,
    /// The class's `construct` hook, when it differs from its `call` hook.
    #[unsafe_ignore_trace]
    construct_op: Option<Op>,
    #[unsafe_ignore_trace]
    constructor: bool,
    /// The function's own `JSObject*`, set once it exists: the callee in `vp[0]`.
    #[unsafe_ignore_trace]
    callee: Rc<Cell<*mut root::JSObject>>,
}

/// `JS_IS_CONSTRUCTING` as a magic `JS::Value`.
fn constructing() -> root::JS::Value {
    let tag = 0x1FFF0u64 | root::JSValueType::JSVAL_TYPE_MAGIC as u64;
    root::JS::Value {
        asBits_: (tag << 47) | root::JSWhyMagic::JS_IS_CONSTRUCTING as u64,
    }
}

fn call(this: &JsValue, args: &[JsValue], c: &Captures, _context: &mut Context) -> JsResult<JsValue> {
    // A Boa native constructor sees `this` = undefined when called and the new
    // target when constructed.
    let new_target = (c.constructor && !this.is_undefined()).then(|| this.clone());
    let mut vp = Vec::with_capacity(args.len() + 3);
    vp.push(ObjectValue(c.callee.get()));
    vp.push(if new_target.is_some() { constructing() } else { to_raw(this) });
    vp.extend(args.iter().map(to_raw));
    if let Some(t) = &new_target {
        vp.push(to_raw(t));
    }
    let cx_ptr = (cx() as *mut crate::rt::Cx).cast();
    // `_context` is this thread's `cx().boa`: the native reaches it again
    // through the API, so it is not used across the call.
    let op = match (new_target.is_some(), c.construct_op) {
        (true, Some(construct)) => construct,
        _ => c.op,
    };
    if unsafe { op(cx_ptr, args.len() as u32, vp.as_mut_ptr()) } {
        Ok(from_raw(&vp[0]))
    } else {
        Err(take())
    }
}

/// `op` as a Boa function object named `name`, with `nargs` as its length.
pub fn native(
    name: JsString,
    nargs: u32,
    op: root::JSNative,
    info: *const root::JSJitInfo,
    constructor: bool,
) -> JsObject {
    native_with(name, nargs, op, None, info, constructor, std::ptr::null())
}

/// An object of `clasp` whose class hooks make it callable: Servo's interface
/// objects are such, with `call` and `construct` hooks rather than a JSNative.
pub fn class_function(clasp: *const root::JSClass, ops: &root::JSClassOps) -> JsObject {
    let name = unsafe { std::ffi::CStr::from_ptr((*clasp).name) }.to_string_lossy();
    let call = ops.call.or(ops.construct);
    native_with(JsString::from(&*name), 0, call, ops.construct, std::ptr::null(), ops.construct.is_some(), clasp)
}

fn native_with(
    name: JsString,
    nargs: u32,
    op: root::JSNative,
    construct_op: root::JSNative,
    info: *const root::JSJitInfo,
    constructor: bool,
    clasp: *const root::JSClass,
) -> JsObject {
    let op = op.expect("mozjs_sys (Boa): a native without a function");
    let callee = Rc::new(Cell::new(std::ptr::null_mut()));
    let f = NativeFunction::from_copy_closure_with_captures(
        call,
        Captures {
            op,
            construct_op,
            constructor,
            callee: callee.clone(),
        },
    );
    let context = &mut cx().boa;
    let f: JsObject = FunctionObjectBuilder::new(context.realm(), f)
        .name(name)
        .length(nargs as usize)
        .constructor(constructor)
        .build()
        .into();
    let p = crate::val::obj_ptr_with(&f, clasp, crate::realm::current_raw());
    callee.set(p);
    JIT_INFO.with_borrow_mut(|m| m.insert(p as usize, info));
    OPS.with_borrow_mut(|m| m.insert(p as usize, op as usize));
    f
}

/// A spec name (`JSPropertySpec::Name`): a C string, or a well-known symbol's
/// code plus one when the value is below `SymbolCode::Limit`.
pub unsafe fn spec_key(name: root::JSPropertySpec_Name) -> Option<PropertyKey> {
    let bits = unsafe { name.symbol_ };
    if bits == 0 {
        return None;
    }
    if bits <= root::JS::SymbolCode::Limit as usize {
        return Some(well_known(bits - 1).into());
    }
    let s = unsafe { CStr::from_ptr(name.string_) }.to_string_lossy();
    Some(JsString::from(&*s).into())
}

/// The well-known symbol with `SymbolCode` `code`.
pub fn well_known(code: usize) -> boa_engine::JsSymbol {
    use boa_engine::JsSymbol as S;
    match code {
        0 => S::is_concat_spreadable(),
        1 => S::iterator(),
        2 => S::r#match(),
        3 => S::replace(),
        4 => S::search(),
        5 => S::species(),
        6 => S::has_instance(),
        7 => S::split(),
        8 => S::to_primitive(),
        9 => S::to_string_tag(),
        10 => S::unscopables(),
        11 => S::async_iterator(),
        12 => S::match_all(),
        _ => crate::missing("a well-known symbol Boa does not have"),
    }
}

fn key_name(key: &PropertyKey) -> JsString {
    match key {
        PropertyKey::Symbol(s) => {
            let d = s.description().unwrap_or_default();
            JsString::concat_array(&[js_string!("[").as_str(), d.as_str(), js_string!("]").as_str()])
        }
        other => JsString::from(other.to_string().as_str()),
    }
}

/// The function a self-hosted spec name stands for, where Boa has one.
fn self_hosted(name: &CStr) -> Option<JsObject> {
    let context = &mut cx().boa;
    let array_proto = context.intrinsics().constructors().array().prototype();
    let key = match name.to_bytes() {
        b"ArrayValues" | b"$ArrayValues" => "values",
        b"ArrayKeys" | b"$ArrayKeys" => "keys",
        b"ArrayEntries" | b"$ArrayEntries" => "entries",
        b"ArrayForEach" | b"$ArrayForEach" => "forEach",
        _ => return None,
    };
    array_proto.get(js_string!(key), context).ok()?.as_object()
}

fn attrs(flags: u32) -> (bool, bool, bool) {
    (
        flags & root::JSPROP_READONLY as u32 == 0,
        flags & root::JSPROP_ENUMERATE as u32 != 0,
        flags & root::JSPROP_PERMANENT as u32 == 0,
    )
}

#[unsafe(export_name = "_Z14JS_NewFunctionP9JSContextPFbS0_jPN2JS5ValueEEjjPKc")]
pub unsafe extern "C" fn JS_NewFunction(
    _cx: *mut root::JSContext,
    call: root::JSNative,
    nargs: u32,
    flags: u32,
    name: *const std::os::raw::c_char,
) -> *mut root::JSFunction {
    let name = if name.is_null() {
        JsString::default()
    } else {
        JsString::from(&*unsafe { CStr::from_ptr(name) }.to_string_lossy())
    };
    let constructor = flags & root::JSFUN_CONSTRUCTOR != 0;
    obj_ptr(&native(name, nargs, call, std::ptr::null(), constructor)).cast()
}

/// A `JSFunction*` is the function's `JSObject*`.
#[unsafe(export_name = "_Z20JS_GetFunctionObjectP10JSFunction")]
pub unsafe extern "C" fn JS_GetFunctionObject(fun: *mut root::JSFunction) -> *mut root::JSObject {
    fun.cast()
}

#[unsafe(export_name = "_Z19JS_ObjectIsFunctionP8JSObject")]
pub unsafe extern "C" fn JS_ObjectIsFunction(o: *mut root::JSObject) -> bool {
    unsafe { obj(o) }.is_callable()
}

#[unsafe(export_name = "_Z16JS_IsConstructorP10JSFunction")]
pub unsafe extern "C" fn JS_IsConstructor(fun: *mut root::JSFunction) -> bool {
    unsafe { obj(fun.cast()) }.is_constructor()
}

#[unsafe(export_name = "_Z19JS_IsNativeFunctionP8JSObjectPFbP9JSContextjPN2JS5ValueEE")]
pub unsafe extern "C" fn JS_IsNativeFunction(funobj: *mut root::JSObject, call: root::JSNative) -> bool {
    let want = call.map_or(0, |f| f as usize);
    OPS.with_borrow(|m| m.get(&(funobj as usize)) == Some(&want))
}

#[unsafe(export_name = "_Z18JS_DefineFunctionsP9JSContextN2JS6HandleIP8JSObjectEEPK14JSFunctionSpec")]
pub unsafe extern "C" fn JS_DefineFunctions(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    fs: *const root::JSFunctionSpec,
) -> bool {
    let target = unsafe { obj(*o.ptr) };
    let mut f = fs;
    loop {
        let spec = unsafe { &*f };
        let Some(key) = (unsafe { spec_key(spec.name) }) else {
            return true;
        };
        let func = if spec.selfHostedName.is_null() {
            native(key_name(&key), spec.nargs as u32, spec.call.op, spec.call.info, false)
        } else {
            let name = unsafe { CStr::from_ptr(spec.selfHostedName) };
            match self_hosted(name) {
                Some(f) => f,
                None => {
                    eprintln!("mozjs_sys (Boa): skipping self-hosted {name:?}");
                    f = unsafe { f.add(1) };
                    continue;
                }
            }
        };
        let (writable, enumerable, configurable) = attrs(spec.flags as u32);
        let desc = PropertyDescriptor::builder()
            .value(func)
            .writable(writable)
            .enumerable(enumerable)
            .configurable(configurable);
        if ok(target.define_property_or_throw(key, desc, &mut cx().boa)).is_none() {
            return false;
        }
        f = unsafe { f.add(1) };
    }
}

#[unsafe(export_name = "_Z19JS_DefinePropertiesP9JSContextN2JS6HandleIP8JSObjectEEPK14JSPropertySpec")]
pub unsafe extern "C" fn JS_DefineProperties(
    _cx: *mut root::JSContext,
    o: root::JS::Handle<*mut root::JSObject>,
    ps: *const root::JSPropertySpec,
) -> bool {
    let target = unsafe { obj(*o.ptr) };
    let mut p = ps;
    loop {
        let spec = unsafe { &*p };
        let Some(key) = (unsafe { spec_key(spec.name) }) else {
            return true;
        };
        let (writable, enumerable, configurable) = attrs(spec.attributes_ as u32);
        let desc = match spec.kind_ {
            root::JSPropertySpec_Kind::Value => {
                let v = unsafe { &spec.u.value };
                let value: JsValue = match v.type_ {
                    root::JSPropertySpec_ValueWrapper_Type::String => {
                        let s = unsafe { CStr::from_ptr(v.__bindgen_anon_1.string) };
                        JsString::from(&*s.to_string_lossy()).into()
                    }
                    root::JSPropertySpec_ValueWrapper_Type::Int32 => unsafe { v.__bindgen_anon_1.int32 }.into(),
                    root::JSPropertySpec_ValueWrapper_Type::Double => unsafe { v.__bindgen_anon_1.double_ }.into(),
                };
                PropertyDescriptor::builder()
                    .value(value)
                    .writable(writable)
                    .enumerable(enumerable)
                    .configurable(configurable)
            }
            root::JSPropertySpec_Kind::NativeAccessor => {
                let acc = unsafe { &spec.u.accessors };
                let name = key_name(&key);
                let get = unsafe { acc.getter.native };
                let set = unsafe { acc.setter.native };
                let mut b = PropertyDescriptor::builder().enumerable(enumerable).configurable(configurable);
                if get.op.is_some() {
                    b = b.get(native(JsString::concat(js_string!("get ").as_str(), name.as_str()), 0, get.op, get.info, false));
                }
                if set.op.is_some() {
                    b = b.set(native(JsString::concat(js_string!("set ").as_str(), name.as_str()), 1, set.op, set.info, false));
                }
                b
            }
            root::JSPropertySpec_Kind::SelfHostedAccessor => {
                eprintln!("mozjs_sys (Boa): skipping a self-hosted accessor");
                p = unsafe { p.add(1) };
                continue;
            }
        };
        if ok(target.define_property_or_throw(key, desc, &mut cx().boa)).is_none() {
            return false;
        }
        p = unsafe { p.add(1) };
    }
}

#[unsafe(export_name = "RUST_FUNCTION_VALUE_TO_JITINFO")]
pub unsafe extern "C" fn RUST_FUNCTION_VALUE_TO_JITINFO(v: root::JS::Value) -> *const root::JSJitInfo {
    let p = v.to_object() as usize;
    JIT_INFO.with_borrow(|m| m.get(&p).copied().unwrap_or(std::ptr::null()))
}

#[unsafe(export_name = "RUST_SET_JITINFO")]
pub unsafe extern "C" fn RUST_SET_JITINFO(func: *mut root::JSFunction, info: *const root::JSJitInfo) {
    JIT_INFO.with_borrow_mut(|m| m.insert(func as usize, info));
}

/// `CallArgs` over `vp`, as `JS::CallArgsFromVp` makes them.
unsafe fn call_args(argc: u32, vp: *mut root::JS::Value) -> root::JS::CallArgs {
    unsafe { root::JS::CallArgs::from_vp(vp, argc) }
}

#[unsafe(export_name = "CallJitGetterOp")]
pub unsafe extern "C" fn CallJitGetterOp(
    info: *const root::JSJitInfo,
    cx: *mut root::JSContext,
    this: root::JS::HandleObject,
    specialized: *mut std::ffi::c_void,
    _argc: u32,
    vp: *mut root::JS::Value,
) -> bool {
    let getter = unsafe { (*info).__bindgen_anon_1.getter }.expect("a getter");
    let args = root::JSJitGetterCallArgs {
        _base: root::JS::MutableHandle { ptr: vp, _phantom_0: std::marker::PhantomData },
    };
    unsafe { getter(cx, this, specialized, args) }
}

#[unsafe(export_name = "CallJitSetterOp")]
pub unsafe extern "C" fn CallJitSetterOp(
    info: *const root::JSJitInfo,
    cx: *mut root::JSContext,
    this: root::JS::HandleObject,
    specialized: *mut std::ffi::c_void,
    argc: u32,
    vp: *mut root::JS::Value,
) -> bool {
    let setter = unsafe { (*info).__bindgen_anon_1.setter }.expect("a setter");
    // WebIDL: the value is undefined when no argument was passed.
    let mut undef = UndefinedValue();
    let ptr = if argc == 0 { &raw mut undef } else { unsafe { vp.add(2) } };
    let args = root::JSJitSetterCallArgs {
        _base: root::JS::MutableHandle { ptr, _phantom_0: std::marker::PhantomData },
    };
    unsafe { setter(cx, this, specialized, args) }
}

#[unsafe(export_name = "CallJitMethodOp")]
pub unsafe extern "C" fn CallJitMethodOp(
    info: *const root::JSJitInfo,
    cx: *mut root::JSContext,
    this: root::JS::HandleObject,
    specialized: *mut std::ffi::c_void,
    argc: u32,
    vp: *mut root::JS::Value,
) -> bool {
    let method = unsafe { (*info).__bindgen_anon_1.method }.expect("a method");
    let args = unsafe { call_args(argc, vp) };
    // JSJitMethodCallArgs has CallArgs's layout.
    let args = (&raw const args).cast::<root::JSJitMethodCallArgs>();
    unsafe { method(cx, this, specialized, args) }
}

