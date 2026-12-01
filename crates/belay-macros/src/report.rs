//! `#[derive(Report)]`: the `belay_core::Report` of a result that is always
//! done and has no warnings.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Ident};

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
    if !attr.parse_args::<Ident>().is_ok_and(|key| key == "done") {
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
