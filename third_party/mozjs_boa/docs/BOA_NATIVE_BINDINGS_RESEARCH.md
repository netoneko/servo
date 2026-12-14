<!-- Research by Sol (Codex gpt-6.1-sol), 2026-12-14, read-only, against servo boa-js 4cb679d7dd and boa webassembly dc407ff5. Brief: Boa-only Rust backend, SpiderMonkey dropped, never upstreamed. Estimates are the agent's, not measured. -->

# Recommendation

**Generate Boa-native Rust bindings from Servo’s existing WebIDL, retain the DOM implementation traits, and replace SpiderMonkey’s ownership model with a single graph managed by `boa_gc`.** Keep `script_bindings` as the home for Boa-specific binding helpers. Do not introduce a backend trait.

The easiest first milestone is different: turn the existing JSAPI shim into ordinary Rust calls. That removes symbol mangling and the FFI boundary with relatively little disruption, but preserves the translation problems. Treat it as temporary scaffolding.

**Estimated scope, excluding generated output:**

- **Remove the FFI while retaining JSAPI semantics:** approximately **30–80 source files**, **2–4 engineer-weeks**.
- **Complete a Boa-native integration:** approximately **450–750 source files**, **25,000–55,000 existing lines changed or replaced**, and **10,000–20,000 new handwritten lines**, including codegen and runtime support.
- **Effort:** approximately **6–12 engineer-months** for a reasonably solid replacement covering the currently implemented interfaces and runtime integrations. Broad browser conformance and performance work would continue beyond that.

These are planning estimates, not measured patch sizes. Most affected DOM files need mechanical signature or storage changes; the difficult work is concentrated in ownership, generated conversions, exotic objects, and host scheduling.

## Scope and evidence

Research was read-only: no edits, builds, commits, or pushes.

Inspected revisions:

| Repository | Branch | HEAD |
|---|---|---|
| Servo | `boa-js` | `4cb679d7ddffe9fa7ce9ae9af113f92d02ed558c` |
| Boa | `webassembly` | `dc407ff5f9c59fe08886e587eae53efecd6330a8` |

Servo already had a working-tree modification in `third_party/mozjs_boa/src/jobs.rs`; it was left untouched.

Source inspection was confined to the permitted Servo/MPL and Boa/MIT-or-Unlicense trees. Neither `unkernel` nor `jit-host.js` was opened. External prototype implementations were not inspected.

# 1. Surface inventory

## Counting method

Counts below are **lexical occurrences**, including imports, comments, and strings containing generated Rust. They are not counts of distinct functions or executable calls.

The requested patterns were:

```text
js::jsapi::
js::rust::
js::glue::
mozjs::
\brooted!
\bHandle\b
\bJSObject\b
```

Each cell is **files / occurrences**. Patterns such as `HandleValue`, `MutableHandleObject`, `js::context`, `Heap`, and `JSTraceable` are outside this narrow inventory.

This matters substantially: importing a JSAPI function once and calling it twenty times contributes one namespace occurrence.

## Main inventory

| Pattern | Handwritten `script` | Handwritten `script_bindings`¹ | Python generator | Generated `Bindings/` |
|---|---:|---:|---:|---:|
| `js::jsapi::` | 113 / 138 | 31 / 43 | 1 / 1 | 8 / 8 |
| `js::rust::` | 344 / 383 | 27 / 72 | 1 / 4 | 72 / 304 |
| `js::glue::` | 13 / 13 | 10 / 10 | 0 / 0 | 0 / 0 |
| `mozjs::` | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| `rooted!` | 105 / 539 | 16 / 124 | 1 / 42 | 567 / 5,604 |
| standalone `Handle` | 39 / 136 | 9 / 97 | 1 / 14 | 37 / 281 |
| standalone `JSObject` | 61 / 204 | 20 / 156 | 1 / 26 | 562 / 3,558 |
| **Union of matching files** | **382** | **34** | **1** | **568** |
| **Total occurrences** | **1,413** | **502** | **87** | **9,755** |
| Files examined | 879 | 47 | 3 | 571 |
| Source lines examined | 295,093 | 13,513 | 11,417 | 781,379 |

¹ Top-level `.rs` files; excludes the benchmark.

Zero `mozjs::` matches is expected: Servo names the dependency `js` in [Cargo.toml:149](/home/netoneko/github.com/netoneko/servo/Cargo.toml:149).

A broader scan for `js::`, `mozjs::`, `rooted!`, `JSTraceable`, `DomRoot`, `Dom<`, or `Reflector` matched **733 of the 879 `script` Rust files**. That is a better indication of ownership-related coupling, although still not an AST-level dependency analysis.

## Generated bindings

The current generator is **`codegen.py`, not `CodegenRust.py`**:

- [run.py:35](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/run.py:35) selects the existing WebIDL parser and generator.
- [run.py:66](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/run.py:66) enumerates generated support files.
- [codegen.py:2679](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/codegen.py:2679) emits DOM class machinery.
- [codegen.py:3021](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/codegen.py:3021) emits `DomTypes`.
- [codegen.py:6971](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/codegen.py:6971) begins the legacy-platform-object proxy operations.

Measured inputs and existing output:

| Artifact | Files | Lines |
|---|---:|---:|
| WebIDL inputs | 589 | Not counted |
| `codegen.py` | 1 | 10,427 |
| `configuration.py` and `run.py` | 2 | 990 |
| `out/Bindings/` | 571 | 781,379 |
| `out/ConcreteBindings/` | 571 | 34,998 |
| `out/WebGPUConcreteBindings/` | 571 | 4,267 |
| `out/WebCryptoConcreteBindings/` | 571 | 3,109 |

The output directory inspected was:

```text
target/medium/build/servo-script-bindings-94d28fcec08a4259/out/
```

These counts exclude root-level generated support files such as `DomTypes.rs` and union types. They describe the existing build output, not every possible feature configuration.

The generator emits:

| Generated category | What must change |
|---|---|
| Interface implementation traits | Retain their structure; change engine-specific argument and return types |
| Method/getter/setter/constructor callbacks | Replace `CallArgs`, raw contexts, boolean success and out-parameters with Boa native functions and `JsResult` |
| WebIDL conversions | Retain WebIDL algorithms; implement them over `JsValue`, `JsObject` and Boa primitives |
| Constructors, prototypes, properties, exposure checks | Replace JSAPI property specifications and class setup |
| Inheritance/type checks and wrapping | Replace `DOMJSClass`, reserved slots and raw-pointer extraction |
| Dictionaries, enums, records, unions and callbacks | Retain WebIDL structure; replace tracing, rooting and value conversions |
| Named/indexed properties and observable arrays | Emit Boa exotic-object handlers |
| Trace/finalize hooks | Replace with Boa ownership and tracing |
| JIT metadata | Delete SpiderMonkey-specific emissions |

To quantify the generated machinery, the existing `Bindings/` contains:

- **10,465 lines declaring `extern "C" fn`**, across 549 files.
- **53,666 lines mentioning `JSJitInfo`**, across 464 files.
- **37 `ProxyTraps` occurrence lines**, across 37 files.
- **603 `_trace` definitions** and **603 `_finalize` definitions**, each spread across 537 files.

These are textual counts; they are not distinct WebIDL-member counts.

For example, [DocumentBinding.rs:1005](/home/netoneko/github.com/netoneko/servo/target/medium/build/servo-script-bindings-94d28fcec08a4259/out/Bindings/DocumentBinding.rs:1005) implements `createElement` through an unsafe C-ABI callback. **Changing the generator replaces this whole family of callbacks automatically.** Editing generated files individually would be wasted work.

## Handwritten `script_bindings`

The 47 top-level Rust files contain 13,513 lines.

| Category | Files in category | Files matching narrow inventory | Occurrences | Existing lines |
|---|---:|---:|---:|---:|
| GC/ownership: roots, reflectors, cells, weak refs, finalizers | 9 | 8 | 85 | 2,506 |
| Objects: proxies, wrapping, interfaces, constructors, observable arrays | 7 | 7 | 203 | 3,067 |
| Conversions: values, strings, buffers, records, numbers | 7 | 6 | 104 | 4,318 |
| Host/execution: callbacks, settings, realms, tasks, clone, errors | 9 | 7 | 33 | 1,191 |
| Remaining support/import/inheritance files | 15 | 6 | 77 | 2,431 |
| **Total** | **47** | **34** | **502** | **13,513** |

Important concentrations:

| File | Narrow occurrences | Significance |
|---|---:|---|
| `proxyhandler.rs` | 62 | Legacy platform objects and cross-origin operations |
| `buffer_source.rs` | 61 | Typed arrays, buffer ownership, detachment |
| `observablearray.rs` | 59 | Proxy-based observable-array semantics |
| `trace.rs` | 41 | Tracing adapters and rooted containers |
| `utils.rs` | 29 | Interface/prototype caches and engine utilities |
| `js.rs` | 27 | Local JSAPI wrappers |
| `wrap.rs` | 24 | DOM allocation/reflection |
| `constructor.rs` | 24 | Constructor dispatch |
| `reflector.rs` | 22 | DOM-to-JS identity |
| `interface.rs` | 21 | Interface installation |
| `conversions.rs` | 20 | WebIDL value conversion |
| `callback.rs` | 20 | JS callbacks and their lifetime |

Some conceptually critical files barely register in the narrow count. `root.rs`, for example, mostly operates through imported types.

## Handwritten `script`

A partition of the narrow inventory:

| Area | Matching files | Occurrences |
|---|---:|---:|
| `dom/` | 366 | 1,200 |
| `scripting/` | 3 | 90 |
| `runtime/` | 2 | 42 |
| `event_loop/` | 3 | 36 |
| `fetch/` | 3 | 21 |
| `window_named_properties.rs` | 1 | 12 |
| `engine/` | 2 | 6 |
| `layout_dom/` | 1 | 5 |
| `drag/` | 1 | 1 |
| **Total** | **382** | **1,413** |

Selected subdivisions of `dom/`:

| DOM area | Matching files | Occurrences |
|---|---:|---:|
| Streams | 21 | 235 |
| Window | 4 | 67 |
| IndexedDB | 9 | 61 |
| Events | 26 | 51 |
| Node/custom elements | 4 | 43 |
| Console | 1 | 43 |
| WebGL | 6 | 35 |
| Parser | 3 | 34 |
| Global scopes | 6 | 33 |
| Audio | 22 | 25 |
| Document | 8 | 25 |
| Promises | 2 | 24 |
| Service workers | 8 | 23 |
| Workers | 6 | 21 |
| Worklets | 2 | 18 |

Concrete entry points:

| Subsystem | Verified location | Required replacement |
|---|---|---|
| Runtime setup | [script_runtime.rs:615](/home/netoneko/github.com/netoneko/servo/components/script/runtime/script_runtime.rs:615) | Root callbacks, security hooks, GC/JIT configuration |
| Script execution | [script_execution.rs:22](/home/netoneko/github.com/netoneko/servo/components/script/scripting/script_execution.rs:22) | Compilation/evaluation and exception handling |
| Module loading | [module_loading.rs](/home/netoneko/github.com/netoneko/servo/components/script/scripting/module_loading.rs) | Module records, fetch completion, resolution hooks |
| Promise capabilities | [promise.rs:253](/home/netoneko/github.com/netoneko/servo/components/script/dom/promise/promise.rs:253) | Creation, resolving functions, reactions and roots |
| Timers | [timers.rs:16](/home/netoneko/github.com/netoneko/servo/components/script/event_loop/timers.rs:16) | Stored JS values, callbacks and scripted-caller metadata |
| Structured clone | [structuredclone.rs:643](/home/netoneko/github.com/netoneko/servo/components/script/dom/bindings/structuredclone.rs:643) | SpiderMonkey serializer, transfer hooks and DOM payloads |
| WindowProxy | [windowproxy.rs:235](/home/netoneko/github.com/netoneko/servo/components/script/dom/window/windowproxy.rs:235) | Proxy creation, reserved slots and transplantation |
| Realms | [realms.rs:9](/home/netoneko/github.com/netoneko/servo/components/script/realms.rs:9) | Replace `AutoRealm` delegation with Boa realm entry |

Wasm integration is partly in runtime configuration and partly implicit in the engine-provided `WebAssembly` object. It therefore has no useful standalone “Wasm call-site count.”

## Beyond those two crates

Two additional DOM implementation crates need explicit inclusion:

| Crate | Narrow matching files / occurrences | Files containing `js::` or `mozjs::` |
|---|---:|---:|
| `script_webcrypto` | 29 / 544 | 30 |
| `script_webgpu` | 12 / 17 | 39 |
| `dom_struct` | 2 / 10 | 2 |
| `jstraceable_derive` | 1 / 3 | 1 |

The broader scan also found unrelated Rust types named `Handle` in networking, layout and other components. Those should **not** be counted as JS integration.

A namespace scan found no `js::`/`mozjs::` matches in the inspected `ports`, `tests/unit`, or `support` Rust sources.

# 2. Existing seams: useful boundaries, not engine independence

| Existing seam | What it actually abstracts | Use in a Boa-only rewrite |
|---|---|---|
| `DomTypes` | Concrete DOM types behind generated associated types | Keep initially; rewrite its engine-specific bounds |
| Generated `*Methods` traits | Calling Servo’s native WebIDL implementations | Preserve as the main implementation boundary |
| `script_bindings` crate | Generated bindings and shared support code | Excellent home for the replacement |
| `JSContext` wrappers | SpiderMonkey context and GC/borrowing rules | Keep explicit context passing; replace the implementation |
| `crate::realms` | Thin forwarding into SpiderMonkey realm machinery | Keep call-site organization, replace internals |
| `Reflector`, `Dom`, `DomRoot` | JS identity and lifetime of native DOM objects | Keep concepts; redesign representations |
| `JSTraceable` derive | Visiting fields for SpiderMonkey’s tracer | Rework for Boa’s additional tracing/finalization obligations |

`DomTypes` is **not an engine abstraction**. Its generator explicitly includes `js::rust::Trace`, and its associated types carry JS conversion and reflection requirements. See [codegen.py:3029](/home/netoneko/github.com/netoneko/servo/components/script_bindings/codegen/codegen.py:3029).

Likewise:

- [Reflector:46](/home/netoneko/github.com/netoneko/servo/components/script_bindings/reflector.rs:46) stores `Heap<*mut JSObject>`.
- [script_bindings/realms.rs:13](/home/netoneko/github.com/netoneko/servo/components/script_bindings/realms.rs:13) constructs SpiderMonkey `AutoRealm`.
- [script_runtime.rs:40](/home/netoneko/github.com/netoneko/servo/components/script_bindings/script_runtime.rs:40) reconstructs a context from SpiderMonkey’s thread-local runtime.

Delete the SpiderMonkey representations, class flags, reserved-slot conventions, JIT metadata, barriers, compartments, principals callbacks and tracer registration. Preserve the browser concepts they currently implement: identity, realm association, origin checks, settings objects and lifetime.

## What upstream discussions establish

There is historical interest, but I found **no adopted, concrete plan for a pluggable engine API**:

- In the 2022 [Boa support discussion](https://github.com/servo/servo/discussions/29100), jdm described the integration as deep and a switch as substantial work.
- [Issue #30862](https://github.com/servo/servo/issues/30862) proposes removing direct JSAPI use, expanding safe wrappers, and eventually introducing Servo-specific abstractions. That is a modularity direction, not a completed alternative-engine interface.
- The [Servo Book](https://book.servo.org/design-documentation/project-structure.html) explicitly describes `script_bindings` as SpiderMonkey glue split out to improve incremental builds.
- The [March 2025 Servo update](https://servo.org/blog/2025/03/10/this-month-in-servo/) likewise identifies build-time reduction as the motivation for moving code into `script_bindings`.
- The [Servo–SpiderMonkey report](https://github.com/servo/servo/wiki/Servo-and-SpiderMonkey-Report) documents the mixture of low-level bindings, higher-level wrappers, generated code and handwritten support.

There is also a newer, relevant precedent: [issue #49095](https://github.com/servo/servo/issues/49095) discusses an out-of-tree QuickJS integration implemented through a replacement `mozjs` crate. Participants revisit abstraction possibilities but describe the required Servo changes as substantial. Its author’s reported results are evidence of the compatibility-crate strategy, not independent validation of full correctness.

The [OpenDeno Servo/Boa prototype](https://github.com/kanryu/opendeno-servo-boa) describes ordinary page JS continuing to use SpiderMonkey, with Boa running separate script blocks. It does not demonstrate replacement DOM bindings.

Searches of indexed Zulip material, Servo updates, Boa material and V8-related discussions did not establish another reusable full-engine replacement. That is a search limitation, not proof that none exists.

For this fork, there is no reason to wait for an upstream abstraction effort.

# 3. What Boa already provides

## Native embedding facilities

| Requirement | Verified Boa facility | Assessment |
|---|---|---|
| Native object data | `NativeObject`, `JsData`, `JsObject::from_proto_and_data` | Suitable foundation |
| Class/prototype construction | `Class`, `ClassBuilder`, `ObjectInitializer`, constructor/function builders | Useful primitives; WebIDL needs additional policy |
| Native calls | `NativeFunction` with explicit `this`, arguments and mutable context | Direct replacement for generated JSAPI callbacks |
| Traced captured state | `from_copy_closure_with_captures`, requiring `T: Trace` | Use for captured DOM/JS state |
| Realm-local host data | `Realm::host_defined[_mut]` | Suitable for prototype caches and global association |
| Global object versus global `this` | Separate `HostHooks` methods | Supports Window/WindowProxy separation |
| Promise capabilities | `JsPromise::new_pending` returning resolving functions | Avoid reconstructing SpiderMonkey promise semantics |
| Job scheduling | `JobExecutor` | Integrate with Servo’s event loop |
| Promise/callback host policy | `HostHooks` | Rejection tracking, callbacks and compilation policy |
| Modules | Async `ModuleLoader`, `init_import_meta` | Reuse Servo fetching and module-map logic |

Local anchors include [class.rs:125](/home/netoneko/github.com/netoneko/boa/core/engine/src/class.rs:125), [object/mod.rs:69](/home/netoneko/github.com/netoneko/boa/core/engine/src/object/mod.rs:69), [native_function/mod.rs:245](/home/netoneko/github.com/netoneko/boa/core/engine/src/native_function/mod.rs:245), [realm.rs:125](/home/netoneko/github.com/netoneko/boa/core/engine/src/realm.rs:125), and [jspromise.rs:219](/home/netoneko/github.com/netoneko/boa/core/engine/src/object/builtins/jspromise.rs:219).

These capabilities are also documented upstream: [Class](https://docs.rs/boa_engine/0.22.0/boa_engine/class/trait.Class.html), [HostHooks](https://docs.rs/boa_engine/latest/boa_engine/context/trait.HostHooks.html), [JobExecutor](https://docs.rs/boa_engine/latest/boa_engine/job/trait.JobExecutor.html), and [ModuleLoader](https://docs.rs/boa_engine/0.22.0/boa_engine/module/trait.ModuleLoader.html).

**Do not equate Boa’s convenient conversions with WebIDL conversions.** WebIDL overload resolution, nullable/optional distinctions, string handling, integer policies, dictionaries and interface brand checks still belong in generated binding support.

## Exotic objects: the fork already has an important addition

The local Boa HEAD adds [object/host.rs](/home/netoneko/github.com/netoneko/boa/core/engine/src/object/host.rs), exposing `HostObjectHandler` for:

- Prototype access and mutation.
- Extensibility operations.
- Property descriptors and definitions.
- Property presence, get, set and delete.
- Own-property-key enumeration.
- Receiver-aware forwarded gets and sets.

This is a much better starting point for `HTMLCollection`, `Storage`, named properties and `WindowProxy` than translating SpiderMonkey proxy handlers.

**However, it is not yet an ownership solution.** At [host.rs:203](/home/netoneko/github.com/netoneko/boa/core/engine/src/object/host.rs:203), the handler is an `Rc<dyn HostObjectHandler>` marked `unsafe_ignore_trace`. The constructor explicitly says the handler must not contain GC-managed values.

Recommended small Boa extension:

> Keep handlers stateless, and add a traced, per-object native payload owned by `HostObject`.

That payload can contain the DOM owner, current Window target, metadata and other GC edges. Simply implementing recursive tracing over shared `Rc` handlers would create additional aliasing/counting problems.

The underlying internal-method module is currently crate-private, so the public host-object facility is the practical extension point. Its implementation is verified locally; I would not assume this fork addition is part of an upstream release.

## WindowProxy without object transplantation

Use one stable Boa exotic object per browsing context:

```text
stable WindowProxy JsObject
    └── traced mutable target → current Window JsObject
```

On navigation, change the target. Preserve the proxy’s identity and perform origin-sensitive operations against the current target and caller.

Boa already distinguishes the realm’s global object from global `this` in [realm.rs:90](/home/netoneko/github.com/netoneko/boa/core/engine/src/realm.rs:90). The fork’s receiver-aware host operations provide forwarding primitives.

This avoids reproducing `JS_TransplantObject`. That function currently remains a `missing()` stub in [stubs_jsapi.rs:2686](/home/netoneko/github.com/netoneko/servo/third_party/mozjs_boa/src/stubs_jsapi.rs:2686).

The browser semantics still require work: same-origin transitions, cross-origin property rules, descriptors, child-frame indices and old-realm references. The [WHATWG explanation](https://blog.whatwg.org/windowproxy-window-and-location) explains why WindowProxy and Location require specialized internal methods.

## Remaining gaps and estimated difficulty

These are integration estimates, not claims that Boa lacks the entire feature.

| Area | Existing foundation | Remaining work | Difficulty |
|---|---|---|---|
| WebIDL | Native objects/functions | All WebIDL-specific conversion and installation rules | Medium–high |
| DOM GC | `boa_gc`, traced native data | Ownership conversion, roots, weak references, finalization | **Very high** |
| Legacy platform objects | Fork’s host handlers | Generated named/indexed-property algorithms, expandos and visibility | High |
| WindowProxy/Location | Realms, distinct global `this`, host objects | Navigation identity and complete origin-sensitive behavior | High |
| Microtasks | Jobs, callbacks, rejection hooks | HTML checkpoints, incumbent settings, task ordering and teardown | Medium–high |
| Modules | Async loader and module records | Import maps, fetch policy, module maps, TLA/dynamic-import integration | Medium–high |
| Structured clone | Existing WinterTC clone/store implementation | Browser-native serialization and transfer hooks | High |
| Buffers | Typed arrays, detachment; fork external buffers | Servo buffer ownership and reentrancy audit | Medium–high |
| Workers/worklets | Thread-local contexts and serializable stores | Lifecycle, messaging, interruption and teardown | High |
| Debugging/profiling | Boa facilities rather than JSAPI equivalents | Replace SpiderMonkey-specific debugger integrations | High |
| Wasm | Local `boa_webassembly` crate | Complete missing JS API behavior and browser integration | High |

Two qualifications are especially important:

**Structured clone is not absent.** The local runtime delegates `structuredClone` to `boa_wintertc`, and [store/mod.rs:139](/home/netoneko/github.com/netoneko/boa/core/wintertc/src/store/mod.rs:139) provides a context-independent store intended for transfer between threads. However, [store/from.rs:32](/home/netoneko/github.com/netoneko/boa/core/wintertc/src/store/from.rs:32) currently identifies ArrayBuffer as its only supported transferable. Servo needs its own serializable/transferable DOM types and storage semantics.

**Wasm is not a greenfield task in this fork.** [webassembly/src/lib.rs:1](/home/netoneko/github.com/netoneko/boa/core/webassembly/src/lib.rs:1) documents the Wasmtime-backed implementation and its omissions: streaming compilation/instantiation, exception objects, shared memories, `v128` boundary values and some identity behavior. Upstream [issue #4379](https://github.com/boa-dev/boa/issues/4379) remains an open feature tracker. Register and extend the fork’s implementation directly instead of routing it through JSAPI.

# 4. Options compared

All sizes below exclude generated Rust output and overlap substantially; they should not be added together.

| Option | Estimated source scope | Estimated authored change | Risk and incremental path |
|---|---|---|---|
| **A. Boa-native WebIDL backend using the existing Python frontend** | 450–750 files | 25–55k existing lines changed/replaced; 10–20k new | Best final architecture. Generate native callbacks by interface/member category while temporarily retaining Rust compatibility calls |
| **A variant: Rust emitter** | Similar DOM scope, plus generator infrastructure | Roughly 4–10k additional lines, depending on frontend reuse | Reasonable if preferred, but adds work without reducing the difficult browser semantics |
| **B. Hand-maintained Rust macros/proc-macros** | Approximately 500–900 files | Roughly 25–60k new lines of declarations/support, potentially more | Easy for a small API subset; expensive and error-prone across the existing WebIDL surface |
| **C. JSAPI-compatible ordinary Rust crate on Boa** | Approximately 30–80 files initially | 5–15k existing lines changed; 1–4k new support/tooling | Easiest no-FFI milestone. Preserves current semantic mismatch and GC debt |
| **D. Incremental A using shared Rust algorithms and existing generated traits** | Same eventual scope as A | Same general size as A | **Recommended implementation strategy:** minimize generated algorithms and temporary compatibility machinery |

## A: keep the parser; replace the engine emissions

Retain:

- The existing MPL WebIDL parser.
- `Bindings.conf` and descriptor/configuration knowledge.
- Interface implementation traits.
- WebIDL inheritance, overload and exposure information.

Replace:

- Callback signatures and argument handling.
- JSAPI object/property installation.
- Engine-dependent conversions and stored values.
- Proxy tables and class metadata.
- Trace/finalize emissions.

Prefer shared Rust functions for common WebIDL algorithms, with codegen supplying interface/member metadata and thin native callbacks.

A new Rust emitter can consume a serialized descriptor model from the existing parser. **Writing a new WebIDL parser is unnecessary.**

## B: macros are useful below the WebIDL layer

Boa’s macros can simplify native function/module registration, but do not replace Servo’s binding specification.

A hand-maintained macro description would have to repeat information already present in 589 WebIDL files: overloads, inheritance, dictionaries, callbacks, exposure, legacy behavior and extended attributes.

If a proc-macro reads WebIDL or a generated descriptor representation, it is effectively option A packaged differently. That is acceptable, but offers little inherent reduction in work.

Use macros for repetitive Rust support; keep WebIDL as the source of truth.

## C: remove the ABI, keeping the current contract temporarily

The shim currently contains **1,235 `pub ... extern` function definitions**, including **774 in the generated stub files**. The remaining 461 definitions include both implementations and setup/no-op functions; they are not 461 fully implemented browser features.

This option requires more than deleting `export_name`:

1. Replace external declarations with ordinary Rust definitions/re-exports.
2. Update the higher-level `mozjs` wrappers that depend on those declarations.
3. Convert callback function types and generated callback declarations.
4. Preserve correct namespace/name resolution.
5. Keep one shared Boa context/object identity representation.

The workspace currently patches `mozjs_sys`, while `js` still names the higher-level `mozjs` dependency. Both levels matter.

This eliminates a source of ABI/layout mistakes. It does **not** eliminate reserved slots, fake classes, SpiderMonkey handle semantics, proxy translation or promise emulation.

## Upstream merges

A native rewrite means reconciling future changes to binding signatures, generator logic and engine integrations. Changes to ordinary DOM algorithms should remain comparatively straightforward.

That is a maintenance cost, not a reason to preserve SpiderMonkey architecture in this fork.

# 5. GC and rooting: the critical design

## Current ownership is not functioning GC integration

Servo’s original model is:

1. A JS reflector holds a native DOM pointer.
2. The reflector’s trace hook visits native fields.
3. `Dom<T>` fields trace other reflectors.
4. Explicit roots keep reflectors alive.
5. The reflector’s finalizer destroys the native allocation.

Verified anchors:

- [root.rs:153](/home/netoneko/github.com/netoneko/servo/components/script_bindings/root.rs:153): `Dom<T>` is a pointer-sized `NonNull<T>`.
- [root.rs:232](/home/netoneko/github.com/netoneko/servo/components/script_bindings/root.rs:232): tracing a `Dom<T>` traces its reflector.
- [root.rs:301](/home/netoneko/github.com/netoneko/servo/components/script_bindings/root.rs:301): `DomRoot<T>` is `Root<Dom<T>>`.
- [finalize.rs:35](/home/netoneko/github.com/netoneko/servo/components/script_bindings/finalize.rs:35): finalization reconstructs and drops the native `Box`.

The Boa shim deliberately bypasses collection:

- [val.rs:15](/home/netoneko/github.com/netoneko/servo/third_party/mozjs_boa/src/val.rs:15) says cells are never freed and retain strong Boa handles.
- [rt.rs:106](/home/netoneko/github.com/netoneko/servo/third_party/mozjs_boa/src/rt.rs:106) deliberately avoids dropping the context.
- [inert.txt:2](/home/netoneko/github.com/netoneko/servo/third_party/mozjs_boa/inert.txt:2) explains why tracing, barriers and rooting currently do nothing.

Therefore, “classic scripts run” does not establish that DOM lifetime or collection works.

## Boa rooting is materially different

The inspected `boa_gc`:

- Uses thread-local collector state.
- Counts total handles and handles found inside GC-owned objects.
- Treats the remaining handles as roots.
- Traces reachable allocations and collects cycles.

See [gc/lib.rs:49](/home/netoneko/github.com/netoneko/boa/core/gc/src/lib.rs:49), [gc/lib.rs:351](/home/netoneko/github.com/netoneko/boa/core/gc/src/lib.rs:351), and [gc_header.rs:10](/home/netoneko/github.com/netoneko/boa/core/gc/src/internals/gc_header.rs:10).

Its `Trace` contract includes:

```text
trace
trace_non_roots
run_finalizer
```

It is unsafe, as documented by [Boa’s Trace API](https://docs.rs/boa_gc/latest/boa_gc/trait.Trace.html).

**Renaming `JSTraceable` to `Trace` and forwarding only the mark operation is insufficient.** Incorrect non-root accounting can leak graphs or incorrectly classify live objects.

## Recommended ownership graph

A unified collector is possible. A reference-counted bridge between independent DOM and JS heaps is unnecessary.

A practical design preserves native DOM structs in stable boxes:

```text
Boa JsObject
    └── native payload owns Box<ConcreteDom>
            ├── Reflector → same JsObject
            ├── Dom<Child> → child JsObject
            └── JS-valued fields → JsValue / JsObject
```

All those GC edges participate in `boa_gc`. The native `Box` is uniquely owned data beneath a GC allocation, not a second independently collected heap.

### Concrete representation changes

**Reflector**

Store the canonical Boa `JsObject` after reflection, plus DOM metadata. Preserve one JS identity per native object.

**`Dom<T>`**

The simplest safe initial representation owns a `JsObject` handle and retains a validated native pointer:

```rust
// Schematic, not a proposed complete implementation.
struct Dom<T> {
    owner: JsObject,
    ptr: NonNull<T>,
}
```

The handle keeps the native owner alive; the pointer supports Servo’s existing Rust-facing object model. Its `Trace` implementation visits the owner handle, not the native object recursively.

**`DomRoot<T>`**

Can retain its public role as a stack-owned wrapper. Its owned Boa handle supplies rooting through RAII; it no longer needs SpiderMonkey’s root-list registration.

**Native payload**

Own the concrete allocation once and trace its fields once. Provide inheritance metadata and validated casts, since Boa’s exact Rust-type downcast alone does not implement DOM inheritance.

**Unreflected objects**

Keep a distinct construction state that owns the native box and any JS handles until the reflector is installed. Construction, failure and allocation-triggered GC need explicit treatment.

**Finalization**

Let the GC-owned payload destroy its native box. Remove the old `Box::from_raw` JSClass finalizers. Resource cleanup must not execute JS or follow potentially dead peer objects during collection.

## Why merely tracing raw DOM pointers is dangerous

Boa counts **physical handle instances** during its non-root pass.

If several raw DOM references recursively visit the same native object, they may count its internal handles repeatedly. Conversely, a DOM edge represented only by a raw pointer gives Boa no owning handle to count.

The required invariant is:

> Each GC-owned payload’s fields are visited once per collector pass; references to another DOM object visit that object’s owning GC handle.

Likewise, do not recursively trace arbitrary shared `Rc<Promise>` or shared handler storage as though each alias owned a separate copy of its fields. Prefer GC-backed shared records or one explicitly owned traced payload.

## Representation changes reach layout

Adding an owner handle changes `Dom<T>`’s size. Existing code assumes pointer-sized layout:

- [dom/bindings/root.rs:78](/home/netoneko/github.com/netoneko/servo/components/script/dom/bindings/root.rs:78) transmutes slices between `Dom<T>` and `LayoutDom<T>`.
- [script_bindings/root.rs:305](/home/netoneko/github.com/netoneko/servo/components/script_bindings/root.rs:305) transmutes rooted handles during inheritance casts.

These operations need explicit replacements. Keep layout views as borrowed native pointers with a clear lifetime; do not move Boa handles onto layout threads.

Retaining pointer-sized `Dom<T>` is possible through a more specialized ownership scheme, but is harder to justify safely. I would accept the representation change first.

## Additional ownership rules

- Replace JS `Heap` fields with traced Boa values or small Boa-specific wrappers.
- Keep prototype caches in traced realm data; avoid permanent global strong-object maps.
- Use Boa weak handles/ephemerons for weak caches and weak DOM relationships.
- Keep worker messages serialized; Boa’s GC handles are thread-affine.
- Rework `Trusted<T>` so cross-thread tokens resolve to script-thread-owned roots.
- Release mutable DOM/Boa borrows before invoking JS, property accessors or coercions.
- Use traced capture APIs for native closures.
- Audit roots in timers, pending jobs, listeners and async operations.
- Distinguish realm-traced host data from `Context`’s `HostDefined<dyn Any>` storage. The latter is not an automatically traced heap graph.

Boa’s collector is thread-local, so multiple contexts on one thread do not imply independent collectors. Prefer a context with multiple realms where it matches Servo’s agent model.

Finally, pin the Boa GC revision during this work: Boa’s [2026 roadmap](https://boajs.dev/roadmap) explicitly identifies GC redesign and rooting as active architectural work.

# 6. Recommended migration plan

The plan below keeps Boa as the only engine. Temporary old/new APIs both operate on the **same Boa context and canonical objects**.

“Working servoshell” means preserving an agreed smoke-test baseline. It does not mean each intermediate milestone has complete browser conformance.

| Stage | Work | Working milestone | Estimate |
|---|---|---|---:|
| **0. Establish baseline** | Record current behavior and known stubs; define ownership invariants and comparison pages | Existing shell behavior is reproducible | ½–1 week |
| **1. Optional Rust compatibility crate** | Replace mangled exports/external declarations and callback ABI types with ordinary Rust calls | Same classic-script baseline, no JSAPI FFI boundary | 2–4 weeks |
| **2. Ownership foundation** | Traced DOM payload, canonical reflector, native class metadata, handle/root types, host-object payload support | Native ownership pilot works under forced collection; existing shell remains operational | 3–5 weeks |
| **3. Boa-native generator** | Preserve traits/parser; emit constructors, accessors, methods and core conversions; migrate by binding category | Ordinary DOM manipulation and callbacks use native Boa bindings | 4–7 weeks |
| **4. Runtime and exotics** | Realms, globals, WindowProxy, named/indexed properties, promises, jobs, timers and script/module execution | Navigation, collections, asynchronous scripts and modules work | 4–7 weeks |
| **5. Remaining integrations** | Streams, workers/worklets, clone/transfer, buffer consumers, WebCrypto/WebGPU, Wasm registration | Cross-thread messaging and major API integrations run through native APIs | 4–8 weeks |
| **6. Complete collection** | Remove retention maps; finish roots, weak edges, async captures, finalization and teardown | Repeated navigation/worker creation releases unreachable DOM/JS graphs | 3–6 weeks |
| **7. Delete compatibility code** | Remove JSAPI types, stubs, old generator emissions, `mozjs` dependencies and obsolete preferences | Fork runs exclusively through Boa-native Rust interfaces | 2–4 weeks |

Stages overlap in practice. Their sequential total is approximately **5–10 months before contingency**; **6–12 engineer-months** is the safer planning range.

## Keeping intermediate versions operational

Three rules make incremental migration practical:

1. **One identity map.** Temporary compatibility handles must unwrap to the same Boa objects used by native bindings.
2. **One owner per native DOM allocation.** Move ownership into the new payload once; never leave both the old finalizer and the new payload responsible for destruction.
3. **Retain conservatively until ownership is complete.** During migration, unconverted objects may remain retained. Validate the new ownership model early in an isolated pilot, then enable complete reclamation only after all participating edges have been audited.

This avoids forcing the generator, every DOM signature, and full GC reclamation into one enormous change.

## Validation milestones

Before removing the corresponding compatibility path, exercise:

- Constructors, subclassing, brand checks and borrowed methods.
- WebIDL overloads, dictionaries, unions and string edge cases.
- Receiver-sensitive accessors and named/indexed property enumeration.
- WindowProxy identity through navigation and origin changes.
- Promise resolution, thenables, rejection reporting and microtask ordering.
- Module cycles, dynamic import and top-level await.
- JS↔DOM cycles, weak relationships and native callbacks under forced GC.
- Buffer detachment, transfer, worker termination and repeated teardown.

These are proposed implementation checks; none were run during this research.

## Final choice

**Best final design:** option A, implemented incrementally as D—existing WebIDL frontend, Boa-native callbacks, shared Rust WebIDL helpers, existing DOM implementation traits, and one `boa_gc` ownership graph.

**Easiest immediate change:** option C—ordinary Rust JSAPI compatibility calls. Use it only if an early no-FFI milestone is valuable.

**Best first substantial experiment:** make one ordinary DOM interface and one exotic object own and trace their native payload correctly under forced GC. That resolves the largest architectural uncertainty before investing in the full generator rewrite.