/// A button with a text on it.
#[derive(Clone, Debug)]
pub struct Button<Id> {
    pub(crate) id: Id,
    pub(crate) text: String,
    pub(crate) main: bool,
    pub(crate) enabled: bool,
}

impl<Id> Button<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. It gets as wide as its
    /// text needs.
    pub fn new(id: Id, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            main: false,
            enabled: true,
        }
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Makes it stand out. For the one button that the user most likely wants.
    pub fn main(mut self) -> Self {
        self.main = true;
        self
    }
}
