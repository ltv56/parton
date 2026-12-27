//! Controls for windows drawn with [`parton`].
//!
//! The app says which controls there are, and does something when one is used. [`Ui`] draws them.

#![cfg_attr(not(test), warn(clippy::undocumented_unsafe_blocks))]

mod accessibility;
mod button;
mod checkbox;
mod decode;
mod field;
mod fields;
mod flow;
mod host;
mod icon;
mod image;
mod label;
mod layout;
mod list;
mod menu;
mod menus;
mod picker;
mod picture;
mod progress;
mod scroll;
mod shadow;
mod slider;
mod stale;
mod switch;
mod text;
mod theme;
mod tip;
mod ui;

pub use accessibility::{Accessibility, Answer, Events};
pub use button::Button;
pub use checkbox::Checkbox;
pub use field::Field;
pub use fields::{FieldChanges, FieldEvent, Fields};
pub use host::{Event, Host};
pub use icon::Icon;
pub use image::Image;
pub use label::Label;
pub use layout::{Area, Group, Item};
pub use list::List;
pub use menu::Menu;
pub use menus::{MenuChanges, Menus};
pub use picker::Picker;
pub use picture::Picture;
pub use progress::Progress;
pub use shadow::Shadow;
pub use slider::Slider;
pub use switch::Switch;
pub use theme::{Color, Theme};
pub use ui::{Key, Ui};

/// Compiles the code in the README.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
