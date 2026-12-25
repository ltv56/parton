//! Compiles effects for `parton::EffectSurface`, in the build script of an app.
//!
//! An effect is a file in HLSL with these two functions:
//!
//! ```hlsl
//! float soft(float2 p, uint shapes) { ... }
//! float4 effect(float2 p, uint shapes, float layer) { ... }
//! ```
//!
//! `p` is the middle of a pixel in units of 1/96 inch, from the top left corner of the frame. The
//! result of `effect` is red, green, blue and alpha from 0 to 1, with the colours already multiplied
//! by alpha. `shapes` are the shapes that can be seen there, as the app told `EffectSurface::draw`. Go
//! through them with a loop, and leave out all others:
//!
//! ```hlsl
//! float nearest = 1000;
//! EACH_SHAPE(i, shapes) { nearest = min(nearest, distance(p, Middle[i].xy) - Radius); }
//! ```
//!
//! `soft` is for what has no edges, such as a shadow. It runs for a small part of the pixels, which
//! makes it much cheaper, and `layer` is its result, filled in between them. It goes from 0 to 1. Return
//! 0 when there is nothing soft. It has its own `shapes`, because a shadow reaches further than its shape. So
//! `effect` can get a `layer` and no shapes: leave early then.
//!
//! Two values are there to use: `float2 FrameSize`, and `float FramePixel`, the side of one pixel, for
//! soft edges. The numbers that the app gives for every frame are in the constant buffer `b1`:
//!
//! ```hlsl
//! cbuffer App : register(b1) { float4 Colour; float Radius; float4 Middle[12]; };
//! ```

#![warn(clippy::undocumented_unsafe_blocks)]

use std::path::{Path, PathBuf};
use std::{env, fs};

mod compiler;

const BEFORE: &str = include_str!("before.hlsl");
const AFTER: &str = include_str!("after.hlsl");

/// Compiles the file at `path` for the crate that is being built, and tells Cargo to watch it.
///
/// `shaders/glow.hlsl` becomes `glow.effect` in the `OUT_DIR` of the crate:
///
/// ```ignore
/// const GLOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/glow.effect"));
/// ```
///
/// Panics when the file is missing or does not compile, which fails the build with the reason.
pub fn build(path: impl AsRef<Path>) {
    let path = path.as_ref();
    println!("cargo::rerun-if-changed={}", path.display());
    let source = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let name = path.display().to_string();
    let (effect, warnings) = programs(&source, &name).unwrap_or_else(|e| panic!("\n{e}"));
    for warning in warnings.lines() {
        println!("cargo::warning={warning}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("only for build scripts"));
    let file = path.with_extension("effect");
    let out = out.join(
        file.file_name()
            .expect("it was just read, so it has a name"),
    );
    fs::write(&out, effect).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
}

/// Compiles `source` for `EffectSurface::new`. The errors of the compiler use `name` for the file.
pub fn compile(source: &str, name: &str) -> Result<Vec<u8>, String> {
    programs(source, name).map(|(effect, _warnings)| effect)
}

/// The effect, and the warnings of the compiler.
fn programs(source: &str, name: &str) -> Result<(Vec<u8>, String), String> {
    // forward slashes: the compiler reads a backslash as an escape
    let name = name.replace('\\', "/").replace('"', "");
    let whole = format!(
        "#define PARTON_TILE 16\n{BEFORE}#line 1 \"{name}\"\n{source}\n#line 1 \"parton\"\n{AFTER}"
    );
    // Parton checks these, and refuses an effect made for another version.
    let mut effect = b"PARTON\x00\x01".to_vec();
    let mut warnings = String::new();
    for (function, profile) in [
        (c"parton_vertex", c"vs_5_0"),
        (c"parton_soft", c"ps_5_0"),
        (c"parton_pixel", c"ps_5_0"),
    ] {
        let (program, messages) = compiler::run(&whole, function, profile)?;
        effect.extend((program.len() as u32).to_le_bytes());
        effect.extend(program);
        // every program holds the whole file, so they all say the same
        warnings = messages;
    }
    Ok((effect, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOFT: &str = "float soft(float2 p, uint shapes) { return 0; } ";

    #[test]
    fn an_effect_compiles() {
        let source = "cbuffer App : register(b1) { float4 Colour; };
            float4 effect(float2 p, uint shapes, float layer) {
                return Colour * saturate(p.x / FrameSize.x / FramePixel) * layer;
            }";
        let effect = compile(&(SOFT.to_string() + source), "test.hlsl").unwrap();
        assert!(effect.starts_with(b"PARTON\x00\x01"));
        assert_eq!(
            effect.windows(4).filter(|bytes| bytes == b"DXBC").count(),
            3
        );
    }

    #[test]
    fn a_function_can_go_through_the_shapes_twice() {
        let source = "float4 effect(float2 p, uint shapes, float layer) {
                float sum = 0;
                EACH_SHAPE(i, shapes) { sum += i; }
                EACH_SHAPE(i, shapes) sum *= i;
                EACH_SHAPE(a, shapes) { EACH_SHAPE(b, shapes) { sum += a * b; } }
                return sum;
            }";
        let (_, warnings) = programs(&(SOFT.to_string() + source), "test.hlsl").unwrap();
        assert_eq!(warnings, "");
    }

    #[test]
    fn errors_tell_the_file_and_the_line() {
        let source =
            "// one\nfloat4 effect(float2 p, uint shapes, float layer) { return nothing; }";
        let error = compile(&(SOFT.to_string() + source), "src\\glow.hlsl").unwrap_err();
        assert!(error.contains("glow.hlsl(2,"), "{error}");
        assert!(error.contains("nothing"), "{error}");
        let error = compile(SOFT, "test.hlsl").unwrap_err();
        assert!(error.contains("'effect'"), "{error}");
        let error = compile("", "test.hlsl").unwrap_err();
        assert!(error.contains("'soft'"), "{error}");
    }

    #[test]
    fn warnings_do_not_stop_the_effect() {
        let source =
            "float4 effect(float2 p, uint shapes, float layer) { return pow(p.x - 9, 2.5); }";
        let (effect, warnings) = programs(&(SOFT.to_string() + source), "test.hlsl").unwrap();
        assert!(!effect.is_empty());
        assert!(warnings.contains("test.hlsl(1,"), "{warnings}");
    }
}
