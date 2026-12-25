//! What each tool does with the pointer, and the commands of its panel.
//!
//! Each tool is an `impl Editor` over a small state of its own.

pub mod add;
pub mod direction;
pub mod link;
pub mod section;
pub mod select;
pub mod text;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Add,
    Text,
    Link,
    Section,
    Direction,
}

impl Tool {
    pub const ALL: [Self; 6] = [
        Self::Select,
        Self::Add,
        Self::Text,
        Self::Link,
        Self::Section,
        Self::Direction,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Add => "Add track or element",
            Self::Text => "Add text",
            Self::Link => "Link",
            Self::Section => "Set speed & length",
            Self::Direction => "Set direction",
        }
    }
}
