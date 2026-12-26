/// A text that only tells something.
///
/// It goes on in the next line when there is too little room.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub(crate) text: String,
    pub(crate) title: bool,
    pub(crate) small: bool,
    pub(crate) quiet: bool,
    pub(crate) one_line: bool,
    pub(crate) fill: bool,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            title: false,
            small: false,
            quiet: false,
            one_line: false,
            fill: false,
        }
    }

    /// Larger, for the name of what is below it.
    pub fn title(mut self) -> Self {
        self.title = true;
        self
    }

    /// Smaller, for a note below or beside another text.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// In a softer colour, for what matters less.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    /// Ends in "…" when there is too little room. For text that can be long, such as the name of a file.
    pub fn one_line(mut self) -> Self {
        self.one_line = true;
        self
    }

    /// Takes all the room that the others in the row leave, so what comes next is at the right edge.
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }
}
