use crate::Shadow;
use crate::ui::PALE;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows::core::w;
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
    /// Text on the window, and text that matters less.
    pub on_window: Color,
    pub quiet: Color,
    /// Behind a group on a card.
    pub card: Color,
    /// A thin line along the top of a card, as if light falls on it. For dark windows, where a shadow can't
    /// be seen. See-through for none.
    pub card_shine: Color,
    pub card_shadows: Vec<Shadow>,
    /// An ordinary button, and what is written on it.
    pub fill: Color,
    pub on_fill: Color,
    /// The same under the mouse.
    pub fill_hover: Color,
    pub on_fill_hover: Color,
    /// What the user most likely wants, such as the main button.
    pub accent: Color,
    pub on_accent: Color,
    pub accent_hover: Color,
    pub on_accent_hover: Color,
    /// Under the main button.
    pub main_shadows: Vec<Shadow>,
    /// Inside a box that is not ticked.
    pub field: Color,
    /// The hint in an empty field.
    pub hint: Color,
    /// Behind the knob of a switch that is off, and the knob. When it is on, they have the colours of the
    /// main button.
    pub track: Color,
    pub knob: Color,
    /// Under the knob of a switch and of a slider.
    pub knob_shadows: Vec<Shadow>,
    /// The knob of a slider.
    pub handle: Color,
    /// On the choice that is chosen in a picker, and what is written on it.
    pub pill: Color,
    pub on_pill: Color,
    pub pill_shadows: Vec<Shadow>,
    /// Behind the row of a list that is chosen, and behind the one under the mouse.
    pub row_chosen: Color,
    pub row_hover: Color,
    /// The edge of the chosen row. See-through for none.
    pub row_edge: Color,
    /// Behind the list of a [`Menu`](crate::Menu).
    pub menu: Color,
    pub menu_shadows: Vec<Shadow>,
    /// A tip, and what is written on it.
    pub tip: Color,
    pub on_tip: Color,
    /// The edge of buttons, cards and the like. See-through for none.
    pub border: Color,
    /// For what can't be used now. None makes it pale instead.
    pub off: Option<Color>,
    /// The line around the control that the keyboard is on.
    pub focus: Color,
    /// Whether parts that move leave something behind that catches up, like a drop of water.
    pub flowing: bool,
    pub font: String,
    /// For an [`Icon`](crate::Icon).
    pub icon_font: String,
    pub font_size: f32,
    pub title_size: f32,
    pub small_size: f32,
    pub button_height: f32,
    pub button_radius: f32,
    pub card_radius: f32,
}

impl Color {
    pub const NONE: Self = Self {
        alpha: 0.0,
        ..Self::rgb(0)
    };

    /// From a number such as `0x2F62F0`.
    pub const fn rgb(rgb: u32) -> Self {
        Self {
            red: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            green: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            blue: (rgb & 0xFF) as f32 / 255.0,
            alpha: 1.0,
        }
    }

    /// 0 for see-through, 1 for solid.
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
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
    /// What the user chose in the settings of Windows: light, dark, or a contrast theme.
    ///
    /// Ask again on `WM_SETTINGCHANGE` and `WM_SYSCOLORCHANGE`.
    pub fn system() -> Self {
        if wants_contrast() {
            Self::contrast()
        } else if wants_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// Dark text on a light window.
    pub fn light() -> Self {
        Self {
            window: Color::rgb(0xF0EFF2),
            on_window: Color::rgb(0x17171B),
            quiet: Color::rgb(0x5F5E68),
            card: Color::rgb(0xFFFFFF),
            card_shine: Color::NONE,
            card_shadows: vec![
                Shadow {
                    color: Color::NONE.with_alpha(0.06),
                    down: 1.0,
                    blur: 2.0,
                },
                Shadow {
                    color: Color::NONE.with_alpha(0.04),
                    down: 6.0,
                    blur: 20.0,
                },
            ],
            fill: Color::rgb(0xE2E1E8),
            on_fill: Color::rgb(0x17171B),
            fill_hover: Color::rgb(0xD7D6DE),
            on_fill_hover: Color::rgb(0x17171B),
            accent: Color::rgb(0x2F62F0),
            on_accent: Color::rgb(0xFFFFFF),
            accent_hover: Color::rgb(0x2553D6),
            on_accent_hover: Color::rgb(0xFFFFFF),
            main_shadows: glow(0x2F62F0),
            field: Color::rgb(0xF3F2F5),
            hint: Color::rgb(0x5F5E68),
            track: Color::rgb(0xD3D2DA),
            handle: Color::rgb(0xFFFFFF),
            row_chosen: Color::rgb(0x2F62F0).with_alpha(0.15),
            row_hover: Color::rgb(0xD7D6DE),
            menu: Color::rgb(0xFFFFFF),
            menu_shadows: under_menu(0.2),
            tip: Color::rgb(0x2B2B31),
            on_tip: Color::rgb(0xF4F3F7),
            pill: Color::rgb(0xFFFFFF),
            on_pill: Color::rgb(0x17171B),
            pill_shadows: vec![Shadow {
                color: Color::rgb(0).with_alpha(0.2),
                down: 1.0,
                blur: 3.0,
            }],
            focus: Color::rgb(0x17171B),
            ..Self::dark()
        }
    }

    /// Only the colours that the user picked in Windows, for people who need strong contrast.
    pub fn contrast() -> Self {
        Self {
            window: system_color(COLOR_WINDOW),
            on_window: system_color(COLOR_WINDOWTEXT),
            quiet: system_color(COLOR_WINDOWTEXT),
            card: system_color(COLOR_WINDOW),
            card_shine: Color::NONE,
            fill: system_color(COLOR_BTNFACE),
            on_fill: system_color(COLOR_BTNTEXT),
            fill_hover: system_color(COLOR_HIGHLIGHT),
            on_fill_hover: system_color(COLOR_HIGHLIGHTTEXT),
            accent: system_color(COLOR_HIGHLIGHT),
            on_accent: system_color(COLOR_HIGHLIGHTTEXT),
            accent_hover: system_color(COLOR_BTNFACE),
            on_accent_hover: system_color(COLOR_BTNTEXT),
            main_shadows: Vec::new(),
            field: system_color(COLOR_WINDOW),
            // In the colour of a text it looks like something that the user wrote.
            hint: system_color(COLOR_GRAYTEXT),
            track: system_color(COLOR_BTNFACE),
            knob: system_color(COLOR_BTNTEXT),
            handle: system_color(COLOR_HIGHLIGHT),
            // What is in a row keeps its colours, so the ones behind it have to stay too.
            row_chosen: Color::NONE,
            row_hover: Color::NONE,
            row_edge: system_color(COLOR_HIGHLIGHT),
            menu: system_color(COLOR_WINDOW),
            menu_shadows: Vec::new(),
            tip: system_color(COLOR_WINDOW),
            on_tip: system_color(COLOR_WINDOWTEXT),
            knob_shadows: Vec::new(),
            pill: system_color(COLOR_HIGHLIGHT),
            on_pill: system_color(COLOR_HIGHLIGHTTEXT),
            pill_shadows: Vec::new(),
            border: system_color(COLOR_BTNTEXT),
            off: Some(system_color(COLOR_GRAYTEXT)),
            focus: system_color(COLOR_WINDOWTEXT),
            ..Self::dark()
        }
    }

    /// Whether the window is dark, for `DWMWA_USE_IMMERSIVE_DARK_MODE`, so the title bar fits.
    pub fn is_dark(&self) -> bool {
        let Color {
            red, green, blue, ..
        } = self.window;
        // the eye sees green as the brightest
        0.3 * red + 0.6 * green + 0.1 * blue < 0.5
    }

    /// The colours of a control that can't be used now. None when it is only pale.
    pub(crate) fn turned_off(&self) -> Option<Self> {
        let off = self.off?;
        Some(Self {
            on_window: off,
            quiet: off,
            hint: off,
            on_fill: off,
            accent: off,
            on_accent: self.window,
            pill: off,
            on_pill: self.window,
            knob: off,
            handle: off,
            border: off,
            main_shadows: Vec::new(),
            knob_shadows: Vec::new(),
            pill_shadows: Vec::new(),
            ..self.clone()
        })
    }

    /// What is written in a field that can't be used now.
    pub(crate) fn off_ink(&self, ink: Color) -> Color {
        self.off.unwrap_or(self.field.mix(ink, PALE))
    }

    /// Light text on a dark window.
    pub fn dark() -> Self {
        Self {
            window: Color::rgb(0x151518),
            on_window: Color::rgb(0xF4F3F7),
            quiet: Color::rgb(0xA3A2AC),
            card: Color::rgb(0x202024),
            card_shine: Color::rgb(0xFFFFFF).with_alpha(0.06),
            card_shadows: Vec::new(),
            fill: Color::rgb(0x2E2E34),
            on_fill: Color::rgb(0xF4F3F7),
            fill_hover: Color::rgb(0x3A3A41),
            on_fill_hover: Color::rgb(0xF4F3F7),
            accent: Color::rgb(0x5A85F8),
            on_accent: Color::rgb(0x0C0C10),
            accent_hover: Color::rgb(0x7295F8),
            on_accent_hover: Color::rgb(0x0C0C10),
            main_shadows: glow(0x5A85F8),
            field: Color::rgb(0x17171A),
            hint: Color::rgb(0xA3A2AC),
            track: Color::rgb(0x46464F),
            handle: Color::rgb(0x5A85F8),
            row_chosen: Color::rgb(0x5A85F8).with_alpha(0.15),
            row_hover: Color::rgb(0x3A3A41),
            row_edge: Color::NONE,
            menu: Color::rgb(0x2A2A30),
            menu_shadows: under_menu(0.45),
            tip: Color::rgb(0x3A3A42),
            on_tip: Color::rgb(0xF4F3F7),
            knob: Color::rgb(0xFFFFFF),
            knob_shadows: vec![Shadow {
                color: Color::rgb(0).with_alpha(0.27),
                down: 1.0,
                blur: 4.0,
            }],
            pill: Color::rgb(0x4A4A53),
            on_pill: Color::rgb(0xFFFFFF),
            pill_shadows: vec![Shadow {
                color: Color::rgb(0).with_alpha(0.4),
                down: 2.0,
                blur: 6.0,
            }],
            border: Color::NONE,
            off: None,
            focus: Color::rgb(0xF4F3F7),
            flowing: false,
            font: font(),
            icon_font: icon_font(),
            font_size: 14.5,
            title_size: 25.0,
            small_size: 12.5,
            button_height: 36.0,
            button_radius: 11.0,
            card_radius: 16.0,
        }
    }
}

/// The first one is only a thin edge, so the list does not melt into what is behind it.
fn under_menu(alpha: f32) -> Vec<Shadow> {
    let shadow = |alpha, down, blur| Shadow {
        color: Color::NONE.with_alpha(alpha),
        down,
        blur,
    };
    vec![shadow(0.12, 0.0, 2.0), shadow(alpha, 10.0, 32.0)]
}

/// As if the colour shines on the window.
fn glow(accent: u32) -> Vec<Shadow> {
    vec![Shadow {
        color: Color::rgb(accent).with_alpha(0.34),
        down: 4.0,
        blur: 14.0,
    }]
}

/// Windows 10 does not have the newer one.
fn font() -> String {
    one_of("Segoe UI Variable Text", "Segoe UI")
}

fn icon_font() -> String {
    one_of("Segoe Fluent Icons", "Segoe MDL2 Assets")
}

fn one_of(newer: &str, older: &str) -> String {
    let found = FontCollection::system().find(newer, FontWeight::NORMAL, FontStyle::Normal);
    if found.is_some() { newer } else { older }.into()
}

fn system_color(index: SYS_COLOR_INDEX) -> Color {
    // SAFETY: it only reads a setting.
    let bgr = unsafe { GetSysColor(index) };
    Color::rgb((bgr & 0xFF) << 16 | (bgr & 0xFF00) | (bgr >> 16) & 0xFF)
}

fn wants_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let into = Some((&raw mut contrast).cast());
    // SAFETY: Windows fills in the struct, which is as large as we say. We don't read the text in it.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            into,
            Default::default(),
        )
    };
    read.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// There is no plain Win32 call for it. Apps are light when the value is missing, as in Windows itself.
fn wants_dark() -> bool {
    let mut light = 1u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value goes into `light`, and `size` says how much room there is.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As in WCAG 2: 4.5 is enough for text of this size, 3 for a line.
    fn contrast(a: Color, b: Color) -> f32 {
        let light = |color: Color| {
            let part = |part: f32| {
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(color.red) + 0.7152 * part(color.green) + 0.0722 * part(color.blue) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn everything_can_be_read() {
        for theme in [Theme::light(), Theme::dark()] {
            for (ink, paper) in [
                (theme.on_fill, theme.fill),
                (theme.on_fill_hover, theme.fill_hover),
                (theme.on_accent, theme.accent),
                (theme.on_accent_hover, theme.accent_hover),
            ] {
                assert!(contrast(ink, paper) >= 4.5, "{ink:?} on {paper:?}");
            }
            assert!(contrast(theme.focus, theme.window) >= 3.0);
        }
    }

    #[test]
    fn a_light_window_is_not_dark() {
        assert!(Theme::dark().is_dark());
        assert!(!Theme::light().is_dark());
    }

    #[test]
    fn the_system_theme_is_one_of_the_three() {
        let theme = Theme::system();
        assert!([Theme::light(), Theme::dark(), Theme::contrast()].contains(&theme));
    }

    #[test]
    fn system_colors_keep_red_and_blue_apart() {
        // SAFETY: it only reads a setting.
        let bgr = unsafe { GetSysColor(COLOR_HIGHLIGHT) }.to_le_bytes();
        let color = system_color(COLOR_HIGHLIGHT);
        let part = |part: f32| (part * 255.0).round() as u8;
        let parts = [part(color.red), part(color.green), part(color.blue), 0];
        assert_eq!(parts, bgr);
    }
}
