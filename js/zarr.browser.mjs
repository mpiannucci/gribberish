import { decodeZarrChunk } from './browser.mjs'
import codec from './zarr-codec.cjs'

export const { GribberishCodec, registerGribberishCodec } = codec.createGribberishCodec(decodeZarrChunk)
