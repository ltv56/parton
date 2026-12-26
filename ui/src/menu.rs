use std::time::{Duration, Instant};

use windows::Foundation::Numerics::Vector2;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_CAP_STYLE_ROUND, D2D1_STROKE_STYLE_PROPERTIES, ID2D1DCRenderTarget, ID2D1SolidColorBrush,
};
use windows::core::Result;

use crate::{Area, Key};

/// Between the text and the arrow.
const GAP: f32 = 12.0;
/// The arrow, from its middle to its sides.
const ARROW: (f32, f32) = (4.0, 2.0);
const ARROW_LINE: f32 = 1.6;
/// How much wider it makes the button.
pub(crate) const MORE: f32 = GAP + 2.0 * ARROW.0;
/// After this long the next letter is a new word.
const PAUSE: Duration = Duration::from_secs(1);
/// How far Page Up and Page Down go.
const PAGE: usize = 8;

/// A button that opens a list, to choose one of many. For two to four choices that fit next to each other a
/// [`Picker`](crate::Picker) is better: the user sees them all.
///
/// The list is a window of its own, so it needs [`Menus`](crate::Menus) next to the [`Ui`](crate::Ui). When the user
/// chose something, [`Ui::new_row`](crate::Ui::new_row) has it. Nothing changes by itself: the app says with
/// [`Ui::show`](crate::Ui::show) what is chosen now.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu<Id> {
    pub(crate) id: Id,
    pub(crate) name: String,
    pub(crate) chosen: Option<usize>,
    pub(crate) choices: Vec<String>,
    pub(crate) enabled: bool,
}

/// The one that is open.
pub(crate) struct Open<Id> {
    pub(crate) id: Id,
    /// Where the mouse or the keyboard is.
    pub(crate) row: Option<usize>,
    /// Stands for the list outside of the app, and the numbers after it for its rows. Not used again.
    pub(crate) number: usize,
    /// Where the list is, in the units of the window. None when it is not known, or when it scrolls.
    pub(crate) card: Option<Area>,
    /// What the user wrote to find a choice, and when.
    pub(crate) written: Option<(String, Instant)>,
}

impl<Id> Open<Id> {
    pub(crate) fn row_number(&self, row: usize) -> usize {
        self.number + 1 + row
    }

    /// Where the user wants to go with one more letter.
    pub(crate) fn write(&mut self, letter: char, choices: &[String], now: Instant) {
        let before = self.written.take();
        let before = before.filter(|(_, then)| now.saturating_duration_since(*then) < PAUSE);
        let (mut word, _) = before.unwrap_or((String::new(), now));
        word.extend(letter.to_lowercase());
        // The same letter again and again goes from one to the next.
        let first: String = letter.to_lowercase().collect();
        let again = word.replace(&first, "").is_empty();
        let (begin, from) = match self.row {
            Some(row) if again => (&first, row + 1),
            row => (&word, row.unwrap_or(0)),
        };
        let count = choices.len();
        let mut rows = (0..count).map(|at| (from + at) % count);
        let found = rows.find(|row| choices[*row].to_lowercase().starts_with(begin.as_str()));
        self.row = found.or(self.row);
        self.written = Some((word, now));
    }
}

impl<Id> Menu<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. `name` is for screen readers: most
    /// often it is the text of the label next to it. `chosen` counts the choices from 0.
    pub fn new(id: Id, name: impl Into<String>, chosen: Option<usize>) -> Self {
        Self {
            id,
            name: name.into(),
            chosen,
            choices: Vec::new(),
            enabled: true,
        }
    }

    pub fn choice(mut self, text: impl Into<String>) -> Self {
        self.choices.push(text.into());
        self
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// What the button says. Empty when nothing is chosen.
    pub(crate) fn text(&self) -> &str {
        let chosen = self.chosen.and_then(|chosen| self.choices.get(chosen));
        chosen.map_or("", String::as_str)
    }

    /// Where a key goes from the row `from`. None when it is not for a menu.
    pub(crate) fn after(&self, from: Option<usize>, key: Key) -> Option<usize> {
        let last = self.choices.len().checked_sub(1)?;
        let to = match (key, from) {
            (Key::Left | Key::Right, _) => return None,
            (Key::Home, _) | (Key::Down | Key::PageDown, None) => 0,
            (Key::End, _) | (Key::Up | Key::PageUp, None) => last,
            (Key::Up, Some(row)) => row.saturating_sub(1),
            (Key::Down, Some(row)) => row + 1,
            (Key::PageUp, Some(row)) => row.saturating_sub(PAGE),
            (Key::PageDown, Some(row)) => row + PAGE,
        };
        Some(to.min(last))
    }
}

/// At the right of the button. `open` is from 0 to 1, and then it points up.
pub(crate) fn draw_arrow(
    area: D2D_RECT_F,
    side: f32,
    open: f32,
    brush: &ID2D1SolidColorBrush,
    target: &ID2D1DCRenderTarget,
) -> Result<()> {
    let (x, y) = (area.right - side - ARROW.0, (area.top + area.bottom) / 2.0);
    let down = ARROW.1 * (1.0 - 2.0 * open);
    let tip = Vector2::new(x, y + down);
    let round = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        ..Default::default()
    };
    // SAFETY: the points and the style outlive the calls, and the frame is open.
    unsafe {
        let round = target.GetFactory()?.CreateStrokeStyle(&round, None)?;
        for side in [-ARROW.0, ARROW.0] {
            let end = Vector2::new(x + side, y - down);
            target.DrawLine(end, tip, brush, ARROW_LINE, &round);
        }
    }
    Ok(())
}
