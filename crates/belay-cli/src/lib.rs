//! Command-line support for belay.

mod text;

pub use text::{
    ByteSource, Input, MIB, OptionalPositionalText, PositionalText, RepeatedText, Source, TextArg,
    TextError, TextName, TitleFlag, TitlePositional,
};
