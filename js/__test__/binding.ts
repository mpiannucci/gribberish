// The build under test: the Node-API addon by default, or with
// GRIBBERISH_TEST_WASM=1 the browser entry points (`browser.mjs`,
// `zarr.browser.mjs`) backed by the wasm32-unknown-unknown module.
import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'

type Binding = typeof import('../index')
type Zarr = typeof import('../zarr.mjs')

export const WASM = process.env.GRIBBERISH_TEST_WASM === '1'

if (WASM) {
  // The browser entry fetches its .wasm next to itself (a file: URL under
  // Node), which Node's fetch does not support.
  const fetch = globalThis.fetch
  globalThis.fetch = async (input, init) => {
    const url = input instanceof URL ? input : new URL(input instanceof Request ? input.url : input)
    if (url.protocol !== 'file:') return fetch(input, init)
    return new Response(await readFile(fileURLToPath(url)), { headers: { 'Content-Type': 'application/wasm' } })
  }
}

export const binding: Binding = WASM ? await import('../browser.mjs') : await import('../index')
export const zarrCodec: Zarr = WASM ? await import('../zarr.browser.mjs') : await import('../zarr.mjs')
