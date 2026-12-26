use crate::Icon;

/// A button with a text on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<Id> {
    pub(crate) id: Id,
    pub(crate) text: String,
    pub(crate) main: bool,
    pub(crate) enabled: bool,
    pub(crate) tip: String,
    pub(crate) icon: Option<Icon>,
    /// The text is only for screen readers.
    pub(crate) no_text: bool,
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
            tip: String::new(),
            icon: None,
            no_text: false,
        }
    }

    /// With only a picture on it. `name` is for screen readers, and shows up as its [`tip`](Self::tip): not everybody
    /// knows what a picture means.
    pub fn only_icon(id: Id, icon: Icon, name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            icon: Some(icon),
            no_text: true,
            ..Self::new(id, name.clone()).tip(name)
        }
    }

    /// Puts a picture before the text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// False when it can't be used now. It is there, but pale, and neither the mouse nor the keyboard reaches it.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows up when the mouse rests on the button, also when it can't be used now. It needs
    /// [`Ui::tick`](crate::Ui::tick).
    pub fn tip(mut self, tip: impl Into<String>) -> Self {
        self.tip = tip.into();
        self
    }

    /// Makes it stand out. For the one button that the user most likely wants.
    pub fn main(mut self) -> Self {
        self.main = true;
        self
    }
}
