/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

//! STAGE(akuma): SpiderMonkey's C++ API, implemented in Rust over Boa.
//!
//! Every function the bindgen output declares is defined in Rust under the same
//! symbol: by hand in this module, or as a stub (`src/stubs_*.rs`, written by
//! `gen_stubs.py`) that aborts naming the function, so the first run of a page
//! says which function to write next.
//!
//! AI-generated with Claude Opus 5.5 (Anthropic).

#![allow(non_snake_case, dead_code)]

pub mod buffers;
pub mod conv;
pub mod exc;
pub mod func;
pub mod jobs;
pub mod misc;
pub mod modules;
pub mod obj;
pub mod prop;
pub mod proxy;
pub mod realm;
pub mod rt;
pub mod script;
pub mod str;
pub mod val;

mod stubs_glue;
mod stubs_jsapi;


/// Aborts: `name` is a SpiderMonkey function this crate does not implement yet.
#[cold]
#[inline(never)]
pub(crate) fn missing(name: &str) -> ! {
    eprintln!("mozjs_sys (Boa): `{name}` is not implemented");
    std::process::abort()
}
