//! Command records, errors and identity types shared by belay crates.

mod error;
mod identity;
mod spec;

pub use error::{Categorize, Category, ErrorBody};
pub use identity::{IdentityFlags, Role, ToolInfo};
pub use spec::{CommandSpec, RolesAllowed, Specs};
