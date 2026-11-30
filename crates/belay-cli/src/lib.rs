//! Command-line support for belay.

mod global;
mod text;

pub use global::{GlobalFlags, Globals, SharedArgs};
pub use text::{
    ByteSource, Input, MIB, OptionalPositionalText, PositionalText, RepeatedText, Source, TextArg,
    TextError, TextName, TitleFlag, TitlePositional,
};
