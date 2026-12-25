/// A button with a text on it.
#[derive(Clone, Debug)]
pub struct Button<Id> {
    pub(crate) id: Id,
    pub(crate) text: String,
    pub(crate) at: (f32, f32),
    pub(crate) main: bool,
}

impl<Id> Button<Id> {
    /// `id` is how the app knows it from the others, so no two may have the same. `at` is its top left corner, in units of 1/96 inch.
    /// It gets as wide as its text needs.
    pub fn new(id: Id, text: impl Into<String>, at: (f32, f32)) -> Self {
        Self {
            id,
            text: text.into(),
            at,
            main: false,
        }
    }

    /// Makes it stand out. For the one button that the user most likely wants.
    pub fn main(mut self) -> Self {
        self.main = true;
        self
    }
}
