# @mattnucc/gribberish

![CI](https://github.com/mpiannucci/gribberish/actions/workflows/js.yml/badge.svg)

Node.js and browser bindings for [gribberish](https://crates.io/crates/gribberish), a Rust GRIB2 reader. It only reads GRIB bytes. Your application has to fetch them.

## Install

```bash
yarn add @mattnucc/gribberish
# or
npm install @mattnucc/gribberish
```

## Usage

```ts
import { readFileSync } from 'node:fs'
import { GribMessageFactory } from '@mattnucc/gribberish'

const data = readFileSync('sample.grib2')
const factory = GribMessageFactory.fromBuffer(data)
const first = factory.getMessage(factory.availableMessages[0])

console.log(first.varName, first.gridShape.rows, first.gridShape.cols)
```

Entry points:

- `parseMessagesFromBuffer(buffer)`: parse all messages
- `GribMessage.parseFromBuffer(buffer, offset)`: parse one message at an offset
- `GribMessageFactory.fromBuffer`: scan, then fetch messages by key
- `GribMessageMetadataFactory.fromBuffer`: read metadata first
- `parseGribIndex(text, fileSize?)`: parse a `.idx` / `.index` sidecar file

## Sidecar index files (`.idx` / `.index`)

NOAA's wgrib2-style `.idx` files and ECMWF's JSON-lines `.index` files give each message's byte offset. You can then fetch a single field with an HTTP Range request, including from the browser:

```ts
import { GribMessage, parseGribIndex } from '@mattnucc/gribberish'

const url = 'https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20260612/00/atmos/gfs.t00z.pgrb2.0p25.f012'

// 1. fetch the index (~100 KB) and locate the message you want
const entries = parseGribIndex(await (await fetch(`${url}.idx`)).text())
const entry = entries.find((e) => e.var === 'TMP' && e.level === '2 m above ground')!

// 2. fetch just that message by byte range and parse it standalone
const res = await fetch(url, {
  headers: { Range: `bytes=${entry.offset}-${entry.offset + entry.length! - 1}` },
})
const msg = GribMessage.parseFromBuffer(new Uint8Array(await res.arrayBuffer()), 0)

console.log(msg.varName, msg.gridShape, msg.data.length)
```

- The last entry of a NOAA index has no `length` unless you pass the file size as the second argument. An open-ended `Range: bytes=N-` request also works.
- ECMWF entries always have a `length`, and their MARS metadata is kept as-is under `keys`.
- cfgrib's pickled `.idx` cache files are a different format and aren't supported.

## Zarr codec (`@mattnucc/gribberish/zarr`)

A read-only [zarrita](https://github.com/manzt/zarrita.js) codec for Zarr v3 arrays whose chunks are raw GRIB messages, such as the virtual stores the gribberish VirtualiZarr parser writes. It uses the same `"gribberish"` codec config as the Python and Rust codecs (`var`, `adjust_longitude_range`, `north_up`). It decodes to `float32` or `float64` and works in Node and the browser.

```ts
import * as zarr from 'zarrita'
import { registerGribberishCodec } from '@mattnucc/gribberish/zarr'

registerGribberishCodec(zarr.registry)

const store = new zarr.FetchStore('https://example.com/hrrr.zarr')
const tmp = await zarr.open.v3(zarr.root(store).resolve('TMP'), { kind: 'array' })
const field = await zarr.get(tmp, [0, null, null])
```

- zarrita isn't a dependency of this package. Pass in the registry from your own copy. zarrita 0.5–0.7 are supported, and stores that use `scale_offset` need 0.7.
- The codec can't encode, so writing to these arrays fails.
- This entry point is an ES module. Only `require()` it on Node versions that support `require()` of ES modules.

### In the browser

The browser codec is plain ES modules plus a `.wasm` file, so it works with a bundler or straight from a CDN:

```html
<script type="module">
  import * as zarr from 'https://cdn.jsdelivr.net/npm/zarrita/+esm'
  import { registerGribberishCodec } from 'https://cdn.jsdelivr.net/npm/@mattnucc/gribberish/zarr.browser.mjs'

  registerGribberishCodec(zarr.registry)
  // ...open and read arrays as above
</script>
```

- Pin a version (`@mattnucc/gribberish@<version>`) for anything long-lived.
- The WebAssembly module (~600 KB, ~220 KB gzipped) isn't fetched on import. It's fetched once, when zarrita first opens an array that uses the codec. It's loaded from next to the codec's JS. If your bundler doesn't copy the `.wasm` file, pass `wasmUrl`. With Vite:

```ts
import wasmUrl from '@mattnucc/gribberish/wasm/gribberish_bg.wasm?url'

registerGribberishCodec(zarr.registry, { wasmUrl })
```

- If you call `GribberishCodec#decode` directly instead of going through zarrita, `await loadGribberishCodec()` first.

## Browser (WebAssembly)

In the browser, both entry points resolve (through the `browser` export condition) to a bundled `wasm32-unknown-unknown` build. It has the same API and types as the Node addon. It uses no threads or `SharedArrayBuffer`, so pages don't need COOP/COEP headers.

```ts
import { GribMessage } from '@mattnucc/gribberish'

const bytes = new Uint8Array(await (await fetch('/hrrr.grib2')).arrayBuffer())
const msg = GribMessage.parseFromBuffer(bytes, 0)
```

- The main entry point loads WebAssembly on import, using a top-level `await`, so the API stays synchronous. It finds the `.wasm` file through `new URL(..., import.meta.url)`, which Vite, webpack 5 and Rollup handle. With Vite, exclude the package from pre-bundling:

  ```ts
  // vite.config.ts
  export default { optimizeDeps: { exclude: ['@mattnucc/gribberish'] } }
  ```

- The browser build can't decode JPEG 2000-packed messages (template 5.40), because OpenJPEG is a C library. `parseMessagesFromBuffer` skips them, and the other readers throw an error.

## Build and test

Requires Rust, Node.js (CI uses 20/22, releases use 24) and Yarn 4.

- `yarn build`: Node addon for the current platform
- `yarn build:wasm`: browser module, built into `wasm/`. Needs `rustup target add wasm32-unknown-unknown` and `cargo install wasm-bindgen-cli --version <version in Cargo.lock>`.
- `yarn test` / `yarn test:wasm`: test the Node or browser build

## Release

Pushing a version tag publishes from GitHub Actions (needs the `NPM_TOKEN` secret): `npm version <bump>`, then `git push --follow-tags`.

> Do not run `npm publish` manually.
