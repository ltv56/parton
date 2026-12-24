//! Lightweight building blocks for native Windows apps.
//!
//! The app keeps its window, its message loop and the decision when to draw.

mod surface;

pub use surface::{Frame, Surface};
