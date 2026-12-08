import binding from './index.js'
import { createGribberishCodec } from './zarr-codec.mjs'

export const { GribberishCodec, loadGribberishCodec, registerGribberishCodec } = createGribberishCodec({
  decode: binding.decodeZarrChunk,
})
