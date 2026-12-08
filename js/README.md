# @mattnucc/gribberish

![CI](https://github.com/mpiannucci/gribberish/actions/workflows/js.yml/badge.svg)

Node.js and browser bindings for [gribberish](https://crates.io/crates/gribberish), a Rust GRIB2 reader.

This package is a **reader only**. Loading GRIB2 bytes from local files, object stores, or network sources is intentionally left to your application.

## Install

```bash
yarn add @mattnucc/gribberish
```

or

```bash
npm install @mattnucc/gribberish
```

## Usage

Read the first message in a GRIB2 file:

```ts
import { readFileSync } from 'node:fs'
import { GribMessageFactory } from '@mattnucc/gribberish'

const data = readFileSync('sample.grib2')
const factory = GribMessageFactory.fromBuffer(data)
const first = factory.getMessage(factory.availableMessages[0])

console.log(first.varName, first.gridShape.rows, first.gridShape.cols)
```

Common entry points:

- `parseMessagesFromBuffer(buffer)` to parse all messages.
- `GribMessage.parseFromBuffer(buffer, offset)` to parse one message at a known offset.
- `GribMessageFactory.fromBuffer` to scan and fetch messages by key.
- `GribMessageMetadataFactory.fromBuffer` for metadata-first access.
- `parseGribIndex(text, fileSize?)` to parse a sidecar index file.

## Sidecar index files (`.idx` / `.index`)

Most NOAA models publish a wgrib2-style `.idx` text file next to every GRIB2
file, and ECMWF open data publishes a JSON-lines `.index` file. Both list each
message's byte offset, so a single field can be fetched with an HTTP Range
request instead of downloading the whole multi-hundred-MB file — including
from the browser:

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

The last entry of a NOAA index has no `length` unless you pass the GRIB file
size as the second argument (an open-ended `Range: bytes=N-` request also
works). ECMWF entries always carry explicit lengths, plus their MARS metadata
verbatim under `keys`. Note that cfgrib's pickled `.idx` cache files are an
unrelated format and not supported.

## Zarr codec (`@mattnucc/gribberish/zarr`)

A read-only [zarrita](https://github.com/manzt/zarrita.js) codec for Zarr v3
arrays whose chunks are raw GRIB messages, like the virtual stores written by
the gribberish VirtualiZarr parser. It reads the same `"gribberish"` codec
metadata as the Python `gribberish.zarr.GribberishCodec` and the Rust `zarrs`
codec (`var`, `adjust_longitude_range`, `north_up`) and decodes to `float32` or
`float64`.

```ts
import * as zarr from 'zarrita'
import { registerGribberishCodec } from '@mattnucc/gribberish/zarr'

registerGribberishCodec(zarr.registry)

const store = new zarr.FetchStore('https://example.com/hrrr.zarr')
const tmp = await zarr.open.v3(zarr.root(store).resolve('TMP'), { kind: 'array' })
const field = await zarr.get(tmp, [0, null, null])
```

zarrita is not a dependency of this package; pass in the registry of the copy
you use. The codec only decodes, so writing to these arrays fails.

## Browser (WebAssembly)

In the browser, `@mattnucc/gribberish` and `@mattnucc/gribberish/zarr` resolve
(through the `browser` export condition) to a WebAssembly build compiled for
`wasm32-unknown-unknown` with wasm-bindgen. It ships inside this package, so
there is nothing extra to install, and it exposes the same API and types as the
Node addon. It uses no threads, workers or `SharedArrayBuffer`, so pages don't
need cross-origin isolation (COOP/COEP) headers.

```ts
import { GribMessage } from '@mattnucc/gribberish'

const bytes = new Uint8Array(await (await fetch('/hrrr.grib2')).arrayBuffer())
const msg = GribMessage.parseFromBuffer(bytes, 0)
```

The entry point fetches and instantiates `wasm/gribberish_bg.wasm` with a
top-level `await` when first imported, locating it with
`new URL(..., import.meta.url)`. Bundlers that handle both (Vite, webpack 5,
Rollup, esbuild with a `.wasm` file loader) copy the `.wasm` into your build.
With Vite, exclude the package from dependency pre-bundling so the URL still
points at the `.wasm` during development:

```ts
// vite.config.ts
export default { optimizeDeps: { exclude: ['@mattnucc/gribberish'] } }
```

JPEG 2000-packed messages (data representation template 5.40) can't be decoded
in the browser build, because the decoder (OpenJPEG) is a C library:
`parseMessagesFromBuffer` skips them and the other readers throw.

## Build and test

- `yarn install`
- `yarn build` builds the Node addon for the current platform
- `yarn build:wasm` builds the browser module into `wasm/` (needs
  `rustup target add wasm32-unknown-unknown` and a `wasm-bindgen` CLI matching
  the `wasm-bindgen` version in `Cargo.lock`:
  `cargo install wasm-bindgen-cli --version <version>`)
- `yarn test` tests the Node addon; `yarn test:wasm` runs the same tests
  against the browser module

## Requirements

- Rust toolchain
- Node.js (CI validates on 20/22; release jobs run on 24)
- Yarn 4.x (`packageManager: yarn@4.12.0`)

## Release workflow

The `js` workflow publishes artifacts from GitHub Actions when you push a version tag.

1. `npm version [major | minor | patch | ...]`
2. `git push --follow-tags`

Make sure `NPM_TOKEN` is set in repository secrets.

> Do not run `npm publish` manually.
