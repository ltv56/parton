use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows_text::{FontCollection, FontStyle, FontWeight};

/// Each part goes from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

/// The colours and sizes of all controls. Change any of them for a look of your own.
///
/// Sizes are in units of 1/96 inch.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Behind the controls. The app draws this itself.
    pub window: Color,
    pub text: Color,
    /// An ordinary button.
    pub fill: Color,
    /// An ordinary button under the mouse.
    pub fill_hover: Color,
    /// What the user most likely wants, such as the main button.
    pub accent: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    /// The line around the control that the keyboard is on.
    pub focus: Color,
    pub font: String,
    pub font_size: f32,
    pub button_height: f32,
    pub button_radius: f32,
}

impl Color {
    /// From a number such as `0x2F62F0`.
    pub const fn rgb(rgb: u32) -> Self {
        Self {
            red: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            green: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            blue: (rgb & 0xFF) as f32 / 255.0,
            alpha: 1.0,
        }
    }

    /// From this colour at 0 to `other` at 1.
    pub(crate) fn mix(self, other: Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        Self {
            red: mix(self.red, other.red),
            green: mix(self.green, other.green),
            blue: mix(self.blue, other.blue),
            alpha: mix(self.alpha, other.alpha),
        }
    }

    pub(crate) fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.red,
            g: self.green,
            b: self.blue,
            a: self.alpha,
        }
    }
}

impl Theme {
    /// Light text on a dark window.
    pub fn dark() -> Self {
        Self {
            window: Color::rgb(0x151518),
            text: Color::rgb(0xF4F3F7),
            fill: Color::rgb(0x2E2E34),
            fill_hover: Color::rgb(0x3A3A41),
            accent: Color::rgb(0x5A85F8),
            accent_hover: Color::rgb(0x7295F8),
            on_accent: Color::rgb(0x0C0C10),
            focus: Color::rgb(0xF4F3F7),
            font: font(),
            font_size: 14.5,
            button_height: 36.0,
            button_radius: 11.0,
        }
    }
}

/// Windows 10 does not have the newer one.
fn font() -> String {
    let newer = "Segoe UI Variable Text";
    let found = FontCollection::system().find(newer, FontWeight::NORMAL, FontStyle::Normal);
    if found.is_some() { newer } else { "Segoe UI" }.into()
}
