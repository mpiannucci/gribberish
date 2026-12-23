// Shared implementation of the `gribberish` Zarr codec. `zarr.mjs` (Node) binds
// it to the native addon's `decodeZarrChunk`, which is ready immediately;
// `zarr.browser.mjs` binds it to the WebAssembly module's, which is loaded the
// first time an array using the codec is opened.

const CONFIG_KEYS = new Set(['var', 'adjust_longitude_range', 'north_up'])

function cStrides(shape) {
  const stride = Array.from({ length: shape.length }, () => 0)
  let step = 1
  for (let i = shape.length - 1; i >= 0; i--) {
    stride[i] = step
    step *= shape[i]
  }
  return stride
}

/**
 * @param {object} decoder
 * @param {Function} [decoder.decode] A `decodeZarrChunk` that is ready to use.
 * @param {(options?: object) => Promise<Function>} [decoder.load] Loads and
 *   resolves to `decodeZarrChunk`. Called at most once at a time; a failed load
 *   is retried on the next call.
 */
export function createGribberishCodec({ decode, load }) {
  let decodeZarrChunk = decode ?? null
  let loading = null

  /**
   * A read-only zarrita array-to-bytes codec that decodes each chunk (the raw
   * bytes of one GRIB message) with gribberish. Reads the same `"gribberish"`
   * codec metadata as the Python `gribberish.zarr.GribberishCodec` and the Rust
   * `zarrs` codec.
   */
  class GribberishCodec {
    constructor(configuration, meta) {
      const config = configuration ?? {}
      for (const key of Object.keys(config)) {
        if (!CONFIG_KEYS.has(key)) {
          throw new Error(`Unknown gribberish codec configuration key: ${key}`)
        }
      }
      // zarrita 0.7+ passes `dataType`; 0.5 and 0.6 passed `data_type`.
      const dataType = meta.dataType ?? meta.data_type
      if (dataType !== 'float64' && dataType !== 'float32') {
        throw new Error(`The gribberish codec only decodes to float32 or float64, not ${dataType}`)
      }
      this.kind = 'array_to_bytes'
      this.configuration = {
        var: config.var ?? null,
        adjust_longitude_range: Boolean(config.adjust_longitude_range),
        north_up: Boolean(config.north_up),
      }
      this.dataType = dataType
      this.shape = meta.shape
      this.stride = cStrides(meta.shape)
    }

    static fromConfig(configuration, meta) {
      return new GribberishCodec(configuration, meta)
    }

    encode() {
      throw new Error('The gribberish codec is read-only and does not support encoding')
    }

    decode(bytes) {
      if (!decodeZarrChunk) {
        throw new Error(
          'The gribberish WebAssembly module is not loaded yet: open arrays through a registry set up with ' +
            'registerGribberishCodec, or await loadGribberishCodec() before decoding directly',
        )
      }
      const { var: variable, adjust_longitude_range, north_up } = this.configuration
      // The shape is checked before the message is decoded, so that a small message
      // claiming a huge grid cannot exhaust memory.
      const values = decodeZarrChunk(bytes, variable, adjust_longitude_range, north_up, this.shape)
      const expected = this.shape.reduce((a, b) => a * b, 1)
      if (values.length !== expected) {
        throw new Error(
          `GRIB message decoded to ${values.length} values, but the chunk shape [${this.shape}] holds ${expected}`,
        )
      }
      return {
        data: this.dataType === 'float32' ? new Float32Array(values) : values,
        shape: this.shape,
        stride: this.stride,
      }
    }
  }

  /** Make the codec ready to decode (loading WebAssembly if needed) and return it. */
  async function loadGribberishCodec(options) {
    if (!decodeZarrChunk) {
      loading ??= load(options).finally(() => {
        loading = null
      })
      decodeZarrChunk = await loading
    }
    return GribberishCodec
  }

  /**
   * Register the codec under `"gribberish"` in a zarrita codec registry. Any
   * WebAssembly is only loaded once an array using the codec is opened.
   */
  function registerGribberishCodec(registry, options) {
    registry.set('gribberish', () => loadGribberishCodec(options))
  }

  return { GribberishCodec, loadGribberishCodec, registerGribberishCodec }
}
