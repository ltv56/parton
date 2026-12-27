# parton-shader

Compiles the effects of an app that uses `EffectSurface` from [Parton](https://github.com/ltv56/parton). An effect is a pixel shader in HLSL, and Parton runs it on the CPU.

Put the crate into the `[build-dependencies]` of your app, and call it in `build.rs`:

```rust,ignore
fn main() {
    parton_shader::build("src/glow.hlsl");
}
```

The app then has the effect in it, and does not need the compiler:

```rust,ignore
const GLOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/glow.effect"));
```

The [documentation](https://docs.rs/parton-shader) says what a shader can use. The compiler comes with Windows, so your app is built on Windows.
