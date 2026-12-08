// Build the browser module: compile the crate for wasm32-unknown-unknown and
// generate wasm-bindgen's `--target web` ES module glue into `wasm/`.
//
// Needs the `wasm32-unknown-unknown` Rust target and a `wasm-bindgen` CLI whose
// version matches the `wasm-bindgen` crate in Cargo.lock:
//
//   rustup target add wasm32-unknown-unknown
//   cargo install wasm-bindgen-cli --version <version from Cargo.lock>

import { execFileSync } from 'node:child_process'
import { mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const TARGET = 'wasm32-unknown-unknown'
const OUT_DIR = 'wasm'

function run(command, args) {
  execFileSync(command, args, { stdio: 'inherit' })
}

run('cargo', ['build', '--release', '--target', TARGET])

const targetDir = process.env.CARGO_TARGET_DIR ?? join('..', 'target')
rmSync(OUT_DIR, { recursive: true, force: true })
run('wasm-bindgen', [
  join(targetDir, TARGET, 'release', 'gribberish_js.wasm'),
  '--target',
  'web',
  '--out-dir',
  OUT_DIR,
  '--out-name',
  'gribberish',
  '--no-typescript',
])

// The package itself is CommonJS; mark the generated glue as an ES module so
// Node (tests, SSR) can import it too.
mkdirSync(OUT_DIR, { recursive: true })
writeFileSync(join(OUT_DIR, 'package.json'), '{ "type": "module" }\n')
