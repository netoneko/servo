# mozjs_boa

Servo's `mozjs` API implemented in Rust on [Boa](https://github.com/netoneko/boa/tree/webassembly), so Servo runs
with no SpiderMonkey. `../mozjs_sys_boa` carries SpiderMonkey's bindgen types (no C++); this crate exports the
functions those types declare (`export_name` with the C++ mangled names), linked only by servoshell.

**Status (2026-12-15):** servoshell on Boa boots https://live.akuma.sh (its 64-bit WebAssembly kernel, through
`boa_webassembly` on wasmtime) to the shell prompt and runs commands, on Linux, on Akuma under KVM and on Akuma on
a Lenovo Yoga's panel. Record and timings: `docs/archive/SERVO_ON_BOA_AKUMA.md` in
[netoneko/akuma](https://github.com/netoneko/akuma) (branch `linux-tid`).

Not yet: memory is never reclaimed (every object is kept), JavaScript is interpreted, and many JSAPI functions abort
with their name when first called. The way forward without this shim: `docs/BOA_NATIVE_BINDINGS_RESEARCH.md`.

Working on it: write a function with `export_name = "?Name"`, run `fill_syms.py` then `gen_stubs.py` (every other
export aborts through `missing()`; names in `inert.txt` become no-ops); `sig.py NAME` prints a signature.
