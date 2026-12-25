//! Lightweight building blocks for native Windows apps.
//!
//! The app keeps its window, its message loop and the decision when to draw.

#![cfg_attr(not(test), warn(clippy::undocumented_unsafe_blocks))]

mod effect;
mod frame_timer;
mod layered;
mod motion;
#[cfg(test)]
mod same_pixels;
mod surface;
mod system;

pub use effect::{EffectFrame, EffectSurface, Shape};
pub use frame_timer::FrameTimer;
pub use layered::LayeredSurface;
pub use motion::{Motion, Spring};
pub use surface::{Frame, Surface};
pub use system::animations_enabled;

/// Compiles the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
