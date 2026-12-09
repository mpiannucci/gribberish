/** The `"gribberish"` codec configuration, shared with the Python and Rust codecs. */
export interface GribberishCodecConfiguration {
  /** `"latitude"` or `"longitude"` decodes that coordinate instead of the data values. */
  var?: string | null
  /** Rewrap global 0–360° longitude grids to a monotonic −180…180° range. */
  adjust_longitude_range?: boolean
  /** Reorder rows so the 0th row is the northern-most. */
  north_up?: boolean
}

export interface GribberishChunk<T extends Float32Array | Float64Array = Float32Array | Float64Array> {
  data: T
  shape: number[]
  stride: number[]
}

/**
 * A read-only zarrita array-to-bytes codec that decodes each chunk (the raw
 * bytes of one GRIB message) with gribberish. Reads the same `"gribberish"`
 * codec metadata as the Python and Rust codecs, so virtual stores written by
 * the gribberish VirtualiZarr parser can be read from JavaScript.
 */
/**
 * The chunk metadata zarrita passes to `fromConfig`: `dataType` from zarrita
 * 0.7 onward, `data_type` in 0.5 and 0.6.
 */
export type GribberishCodecMeta = ({ dataType: string } | { data_type: string }) & { shape: number[] }

export declare class GribberishCodec {
  readonly kind: 'array_to_bytes'
  readonly configuration: Required<GribberishCodecConfiguration>
  constructor(configuration: GribberishCodecConfiguration | undefined, meta: GribberishCodecMeta)
  static fromConfig(
    configuration: GribberishCodecConfiguration | undefined,
    meta: GribberishCodecMeta,
  ): GribberishCodec
  /** Always throws: the codec is read-only. */
  encode(): never
  decode(bytes: Uint8Array): GribberishChunk
}

/** Options for loading the codec. Only used by the browser build. */
export interface GribberishCodecOptions {
  /**
   * Where to fetch the WebAssembly module from, for when your bundler or host
   * doesn't serve `gribberish_bg.wasm` next to the package's JavaScript. The
   * file is exported as `@mattnucc/gribberish/wasm/gribberish_bg.wasm`. Only
   * the first load uses it: the module is loaded once per page.
   */
  wasmUrl?: string | URL
}

/**
 * Make the codec ready to decode and resolve to it. In the browser this loads
 * the WebAssembly module (once); in Node it resolves immediately. Only needed
 * before calling `GribberishCodec#decode` directly; arrays opened through a
 * registry set up with `registerGribberishCodec` load it themselves.
 */
export declare function loadGribberishCodec(options?: GribberishCodecOptions): Promise<typeof GribberishCodec>

/**
 * Register the codec under `"gribberish"` in a zarrita codec registry:
 *
 * ```ts
 * import * as zarr from 'zarrita'
 * import { registerGribberishCodec } from '@mattnucc/gribberish/zarr'
 *
 * registerGribberishCodec(zarr.registry)
 * ```
 *
 * In the browser, the WebAssembly module is only fetched once an array that
 * uses the codec is opened.
 */
export declare function registerGribberishCodec(
  registry: Map<string, () => Promise<unknown>>,
  options?: GribberishCodecOptions,
): void
