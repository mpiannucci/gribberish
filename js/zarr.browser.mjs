// Browser Zarr codec. Importing this loads nothing: the WebAssembly module is
// fetched the first time zarrita opens an array that uses the codec (or on
// `loadGribberishCodec()`), from `options.wasmUrl` if given.
import { decodeZarrChunk } from './wasm/gribberish.js'
import { loadWasm } from './wasm.mjs'
import { createGribberishCodec } from './zarr-codec.mjs'

export const { GribberishCodec, loadGribberishCodec, registerGribberishCodec } = createGribberishCodec({
  load: async (options) => {
    await loadWasm(options?.wasmUrl)
    return decodeZarrChunk
  },
})
