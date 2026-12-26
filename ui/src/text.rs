use std::ops::Deref;

use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_text::TextLayout;

/// Wider than any screen, so a text stays on one line.
pub(crate) const ONE_LINE: f32 = 100_000.0;
/// A word that is longer may be cut in two, so it does not push the next control out of the window.
const LONG_WORD: f32 = 120.0;
/// A layout asks about the same few widths each time. More than this only pile up while the user resizes the
/// window.
const KEPT: usize = 8;

/// A text that remembers how large it was. DirectWrite breaks the lines again for each width, and that takes most of
/// the time when an app says what it shows.
pub(crate) struct Text {
    layout: TextLayout,
    /// Before the text.
    pub(crate) icon: Option<TextLayout>,
    /// How wide it can be now.
    width: f32,
    least: Option<f32>,
    /// The room it got, and the size that it took.
    sizes: Vec<(f32, (f32, f32))>,
}

impl Text {
    /// `layout` is on one line.
    pub(crate) fn new(layout: TextLayout) -> Self {
        Self {
            layout,
            icon: None,
            width: ONE_LINE,
            least: None,
            sizes: Vec::new(),
        }
    }

    pub(crate) fn set_width(&mut self, width: f32) {
        if self.width != width {
            self.width = width;
            self.layout.set_max_size(width, ONE_LINE);
        }
    }

    /// The size in whole numbers, so the left edge of what comes next is sharp. With `cut` it can be narrower than its
    /// longest word.
    pub(crate) fn measure(&mut self, room: f32, cut: bool) -> (f32, f32) {
        let least = if cut { 0.0 } else { self.least() };
        let room = room.clamp(least, ONE_LINE);
        if let Some((_, size)) = self.sizes.iter().find(|(known, _)| *known == room) {
            return *size;
        }
        self.set_width(room);
        let size = self.layout.metrics();
        let size = (size.width.max(least).ceil(), size.height.ceil());
        if self.sizes.len() == KEPT {
            self.sizes.clear();
        }
        self.sizes.push((room, size));
        size
    }

    fn least(&mut self) -> f32 {
        *self.least.get_or_insert_with(|| {
            let layout = self.layout.as_interface::<IDWriteTextLayout>();
            // SAFETY: it only asks.
            let word = unsafe { layout.DetermineMinWidth() };
            word.expect("DirectWrite measures a text").min(LONG_WORD)
        })
    }
}

impl Deref for Text {
    type Target = TextLayout;

    fn deref(&self) -> &TextLayout {
        &self.layout
    }
}
