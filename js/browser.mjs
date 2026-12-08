// Browser entry point: the wasm32-unknown-unknown build (src/wasm.rs) with
// wasm-bindgen glue. It uses no threads, workers or SharedArrayBuffer, so pages
// need no cross-origin isolation (COOP/COEP) headers. The module is fetched and
// instantiated once, here, so every export is usable synchronously on import.
import init from './wasm/gribberish.js'

await init()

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
