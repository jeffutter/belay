//! Derive macros for belay.

mod report;
mod specs;

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

/// Derives `belay_core::Specs` for a `clap` command enum: one record per
/// command. Use it through `belay_core::Specs`.
///
/// | Variant shape | `#[belay(...)]` | Records |
/// |---|---|---|
/// | No subcommand | required, with exactly one of `reads`, `writes`, `local` | itself |
/// | Group: `#[command(subcommand)]` on a newtype variant, or on its only named field when that is not an `Option` | none, or only `hidden_from_skill` | its children |
/// | Named variant with an `Option` subcommand field, with or without other fields | required, with exactly one of `reads`, `writes`, `local` | itself, then its children |
///
/// A required subcommand field next to other fields is a build error.
///
/// Optional keys are `mcp`, `needs_dir`, `human_only`, `agent_only` and
/// `hidden_from_skill`. On a group, `hidden_from_skill` takes every command
/// below it out of the skill. On a command with its own record it hides only
/// that command.
///
/// Records come in declaration order, a parent before its children. Names are
/// the variant name in kebab case, or `#[command(name = "...")]`. `rename_all`,
/// flattened or external subcommands, skipped variants, aliases (on the enum or
/// on a variant), `id` and the legacy `#[clap]` and `#[structopt]` spellings are
/// build errors.
///
/// Known limit: the macro sees only the enum. A subcommand declared inside the
/// `Args` struct of a newtype variant is invisible to it, as is a builder
/// setting such as `subcommand_required = false` that changes whether a command
/// runs by itself. Compare the records with the `clap` command tree in a test.
#[proc_macro_derive(Specs, attributes(belay))]
pub fn derive_specs(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    specs::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Derives `belay_core::Report` for a struct or an enum that always ends well:
/// status `Done`, no warnings. Use it through `belay_core::Report`.
///
/// The type needs exactly one `#[report(done)]`, on the type itself. Any other
/// `report` attribute, on the type, a variant or a field, is a build error. For
/// another status or for warnings, implement the trait by hand.
///
/// Type parameters get no added bounds.
#[proc_macro_derive(Report, attributes(report))]
pub fn derive_report(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    report::derive(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
