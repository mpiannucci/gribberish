// Browser entry point: the wasm32-unknown-unknown build (src/wasm.rs) with
// wasm-bindgen glue. It uses no threads, workers or SharedArrayBuffer, so pages
// need no cross-origin isolation (COOP/COEP) headers. The module is fetched and
// instantiated here, on import, so every export is usable synchronously, as in
// Node. (The Zarr codec, `zarr.browser.mjs`, loads it lazily instead.)
import { loadWasm } from './wasm.mjs'

await loadWasm()

export {
  GribMessage,
  GribMessageFactory,
  GribMessageMetadataFactory,
  adjustLatitudeValues,
  adjustLongitudeValues,
  decodeZarrChunk,
  parseGribIndex,
  parseMessagesFromBuffer,
} from './wasm/gribberish.js'
