// The lazy-loading contract of the shared codec, with a fake decoder so it is
// independent of the Node addon and the WebAssembly module.
import test from 'ava'

import { createGribberishCodec } from '../zarr-codec.mjs'

const META = { data_type: 'float64', shape: [2] }
const decode = () => new Float64Array([1, 2])

test('a ready decoder decodes without loading', (t) => {
  const { GribberishCodec } = createGribberishCodec({ decode })
  t.deepEqual(GribberishCodec.fromConfig({}, META).decode(new Uint8Array()).data, new Float64Array([1, 2]))
})

test('a lazy decoder is only loaded when the registry entry is used', async (t) => {
  let loads = 0
  const { registerGribberishCodec } = createGribberishCodec({
    load: async () => {
      loads++
      return decode
    },
  })
  const registry = new Map<string, () => Promise<any>>()
  registerGribberishCodec(registry)
  t.is(loads, 0)

  const Codec = await registry.get('gribberish')!()
  t.is(loads, 1)
  t.deepEqual(Codec.fromConfig({}, META).decode(new Uint8Array()).data, new Float64Array([1, 2]))
})

test('decoding before loading throws a helpful error', (t) => {
  const { GribberishCodec } = createGribberishCodec({ load: async () => decode })
  t.throws(() => GribberishCodec.fromConfig({}, META).decode(new Uint8Array()), {
    message: /not loaded yet.*loadGribberishCodec/,
  })
})

test('concurrent loads share one load and pass the options through', async (t) => {
  const seen: unknown[] = []
  const { loadGribberishCodec } = createGribberishCodec({
    load: async (options: unknown) => {
      seen.push(options)
      return decode
    },
  })
  const options = { wasmUrl: 'https://example.com/gribberish_bg.wasm' }
  const [a, b] = await Promise.all([loadGribberishCodec(options), loadGribberishCodec()])
  t.is(a, b)
  t.deepEqual(seen, [options])
  await loadGribberishCodec()
  t.is(seen.length, 1)
})

test('a failed load is retried', async (t) => {
  let attempts = 0
  const { loadGribberishCodec } = createGribberishCodec({
    load: async () => {
      if (++attempts === 1) throw new Error('offline')
      return decode
    },
  })
  await t.throwsAsync(() => loadGribberishCodec(), { message: 'offline' })
  await t.notThrowsAsync(() => loadGribberishCodec())
  t.is(attempts, 2)
})
