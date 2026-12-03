//! `#[derive(Report)]`: the `belay_core::Report` of a result that is always
//! done and has no warnings.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Ident, punctuated::Punctuated, token::Comma};

const MESSAGE: &str =
    "#[derive(Report)] accepts exactly one #[report(done)]; implement belay_core::Report by hand";

pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    // `attributes(report)` lets the compiler accept the attribute on variants
    // and fields too, where it would otherwise be ignored without a word.
    let nested: Vec<&Attribute> = match &input.data {
        Data::Struct(data) => data.fields.iter().flat_map(|field| &field.attrs).collect(),
        Data::Enum(data) => data
            .variants
            .iter()
            .flat_map(|variant| {
                let fields = variant.fields.iter().flat_map(|field| &field.attrs);
                variant.attrs.iter().chain(fields)
            })
            .collect(),
        Data::Union(_) => {
            return Err(syn::Error::new_spanned(
                &input.ident,
                "`Report` can only be derived for a struct or an enum",
            ));
        }
    };

    let is_report = |attr: &&Attribute| attr.path().is_ident("report");
    let mut on_type = input.attrs.iter().filter(is_report);
    let Some(attr) = on_type.next() else {
        return Err(syn::Error::new_spanned(&input.ident, MESSAGE));
    };
    if let Some(extra) = on_type.chain(nested.into_iter().filter(is_report)).next() {
        return Err(syn::Error::new_spanned(extra, MESSAGE));
    }
    // syn's own parse error is dropped: every wrong spelling gets one message.
    // A trailing comma is the same spelling, because `rustfmt` deletes one it
    // finds in an attribute, so no tool can keep the form this would refuse.
    let keys = attr.parse_args_with(Punctuated::<Ident, Comma>::parse_terminated);
    let one_done = keys
        .as_ref()
        .is_ok_and(|keys| keys.len() == 1 && keys.iter().any(|key| key == "done"));
    if !one_done {
        return Err(syn::Error::new_spanned(attr, MESSAGE));
    }

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::belay_core::Report for #name #type_generics #where_clause {
            fn status(&self) -> ::belay_core::Status {
                ::belay_core::Status::Done
            }

            fn warnings(&self) -> &[::belay_core::Warning] {
                &[]
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::derive;
    use syn::DeriveInput;

    /// Whether the derive accepts the attributes of `source`, which stands for a
    /// type declaration. The spelling lives in a string because `rustfmt` deletes
    /// a trailing comma it finds on an attribute line.
    fn accepted(source: &str) -> bool {
        let input: DeriveInput = syn::parse_str(source).expect("a type declaration");
        derive(&input).is_ok()
    }

    #[test]
    fn done_is_accepted_with_or_without_a_trailing_comma() {
        assert!(accepted("#[report(done)] struct S;"));
        assert!(accepted("#[report(done,)] struct S;"));
    }

    #[test]
    fn any_other_spelling_is_refused() {
        assert!(!accepted("#[report(findings)] struct S;"));
        assert!(!accepted("#[report(done, done)] struct S;"));
        assert!(!accepted("#[report(done = true)] struct S;"));
        assert!(!accepted("struct S;"));
    }
}
