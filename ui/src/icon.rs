/// A small picture from the icon font of Windows. It has the colour of the text next to it.
///
/// Windows 11 has "Segoe Fluent Icons" and Windows 10 "Segoe MDL2 Assets", with the same numbers. For other pictures put
/// a font of your own into [`Theme::icon_font`](crate::Theme::icon_font).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon(pub(crate) char);

/// How large it is, and how far from the text.
pub(crate) const SIZE: f32 = 16.0;
pub(crate) const GAP: f32 = 8.0;

impl Icon {
    pub const ADD: Self = Self('\u{E710}');
    pub const BACK: Self = Self('\u{E72B}');
    pub const CLOSE: Self = Self('\u{E711}');
    pub const COPY: Self = Self('\u{E8C8}');
    pub const DELETE: Self = Self('\u{E74D}');
    pub const EDIT: Self = Self('\u{E70F}');
    pub const MORE: Self = Self('\u{E712}');
    pub const REFRESH: Self = Self('\u{E72C}');
    pub const SAVE: Self = Self('\u{E74E}');
    pub const SEARCH: Self = Self('\u{E721}');
    pub const SETTINGS: Self = Self('\u{E713}');

    /// One that has no name here, by its place in the font. Microsoft has
    /// [a list of all](https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font). Some of them are
    /// not in the font of Windows 10, so look there too. The ones with a name here are in both.
    pub const fn new(glyph: char) -> Self {
        Self(glyph)
    }
}
