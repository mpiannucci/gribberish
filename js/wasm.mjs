// Loads the browser build's WebAssembly module (wasm/gribberish.js) once and
// shares it between `browser.mjs` and `zarr.browser.mjs`. wasm-bindgen's init
// is not safe to call concurrently (each call would instantiate its own module),
// so every caller goes through this one promise.
import init from './wasm/gribberish.js'

let loading = null

/** @param {string | URL} [wasmUrl] Where to fetch `gribberish_bg.wasm` from; defaults to next to the glue. */
export function loadWasm(wasmUrl) {
  loading ??= init(wasmUrl === undefined ? undefined : { module_or_path: wasmUrl }).catch((error) => {
    loading = null
    throw error
  })
  return loading
}
