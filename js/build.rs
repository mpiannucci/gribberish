fn main() {
  // The wasm32 build uses wasm-bindgen rather than Node-API.
  if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
    napi_build::setup();
  }
}
