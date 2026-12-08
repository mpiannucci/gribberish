#![deny(clippy::all)]

//! JavaScript bindings for gribberish.
//!
//! Native targets build a Node-API addon with napi-rs (`node`). `wasm32` builds
//! a wasm-bindgen module (`wasm`) for `wasm32-unknown-unknown`, which runs in
//! browsers without threads or `SharedArrayBuffer`. Both expose the same API,
//! described by `index.d.ts`.

mod common;

#[cfg(not(target_arch = "wasm32"))]
mod node;

#[cfg(target_arch = "wasm32")]
mod wasm;
