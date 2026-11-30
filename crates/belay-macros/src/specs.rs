//! `#[derive(Specs)]`: one command record per command of a `clap` command enum.
//!
//! The command paths must be the ones `clap` builds, so every rule about names
//! and subcommand fields here follows `clap_derive`. A spelling that could make
//! the two differ is a build error.

use heck::ToKebabCase;
use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Expr, ExprLit, Field, Fields, GenericArgument, Ident, Lit, Meta,
    PathArguments, Token, Type, Variant,
};

const ACCESS_KEYS: [&str; 3] = ["reads", "writes", "local"];
const OPTIONAL_KEYS: [&str; 5] = [
    "mcp",
    "needs_dir",
    "human_only",
    "agent_only",
    "hidden_from_skill",
];

pub(crate) fn derive(input: &DeriveInput) -> syn::Result<TokenStream> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            &input.ident,
            "`Specs` can only be derived for an enum of commands",
        ));
    };

    let mut errors = Errors::default();
    check_enum_attrs(&input.attrs, &mut errors);
    let commands: Vec<TokenStream> = data
        .variants
        .iter()
        .map(|variant| expand_variant(variant, &mut errors))
        .collect();
    errors.finish()?;

    let name = &input.ident;
    let (impl_generics, type_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::belay_core::Specs for #name #type_generics #where_clause {
            fn specs() -> ::std::vec::Vec<::belay_core::CommandSpec> {
                #[allow(unused_mut)]
                let mut specs = ::std::vec::Vec::new();
                #(#commands)*
                specs
            }
        }
    })
}

/// Every error in the input, so one build reports them all.
#[derive(Default)]
struct Errors(Option<syn::Error>);

impl Errors {
    fn at(&mut self, spanned: &impl Spanned, message: impl std::fmt::Display) {
        self.push(syn::Error::new(spanned.span(), message));
    }

    fn push(&mut self, error: syn::Error) {
        match &mut self.0 {
            Some(errors) => errors.combine(error),
            None => self.0 = Some(error),
        }
    }

    fn finish(self) -> syn::Result<()> {
        self.0.map_or(Ok(()), Err)
    }
}

/// What a variant is, judged by where its subcommand is.
enum Shape<'a> {
    /// A command without subcommands.
    Leaf,
    /// Only its subcommands can run.
    Group(&'a Type),
    /// Runs by itself or with one of its subcommands.
    OptionalGroup(&'a Type),
}

/// The code that appends the records of one variant to `specs`.
fn expand_variant(variant: &Variant, errors: &mut Errors) -> TokenStream {
    let attrs = read_variant_attrs(variant, errors);
    let shape = shape(variant, &attrs, errors);
    let name = attrs.name;
    let keys = Keys::read(&variant.attrs, errors);

    let Some(shape) = shape else {
        return TokenStream::new();
    };
    let (record, children) = match shape {
        Shape::Leaf => (Some(keys.record(variant, &name, errors)), None),
        Shape::Group(ty) => {
            let hidden = keys.group(errors);
            (None, Some(children(ty, &name, hidden)))
        }
        Shape::OptionalGroup(ty) => (
            Some(keys.record(variant, &name, errors)),
            // `hidden_from_skill` on a command's own record leaves its children.
            Some(children(ty, &name, false)),
        ),
    };
    quote!(#record #children)
}

/// The records of the subcommand type, moved under `parent`.
fn children(ty: &Type, parent: &str, hide: bool) -> TokenStream {
    // Only ever clears `in_skill`, so a hidden group hides every level below it.
    let hide = hide.then(|| quote!(child.in_skill = false;));
    // The type's span puts a "`Specs` is not implemented" error on the type.
    // The local names keep their own span, so that they still resolve.
    let records = quote_spanned!(ty.span()=> <#ty as ::belay_core::Specs>::specs());
    quote! {
        specs.extend(#records.into_iter().map(|mut child| {
            child.path.insert(0, #parent);
            #hide
            child
        }));
    }
}

fn check_enum_attrs(attrs: &[Attribute], errors: &mut Errors) {
    for attr in attrs {
        if attr.path().is_ident("belay") {
            errors.at(attr, "`#[belay]` goes on a variant, not on the enum");
        } else if is_legacy(attr) {
            errors.at(attr, LEGACY);
        } else if attr.path().is_ident("command") {
            for meta in metas(attr, errors) {
                let Some(key) = meta.path().get_ident().map(Ident::to_string) else {
                    continue;
                };
                // `clap` applies these to the parent command, so an alias here
                // renames the group that holds this enum.
                match key.as_str() {
                    "rename_all" => errors.at(&meta, RENAME_ALL),
                    key if is_alias(key) => errors.at(&meta, ALIAS),
                    _ => {}
                }
            }
        }
    }
}

const RENAME_ALL: &str = "`rename_all` is not supported by `Specs`; remove it and name single \
                          commands with `#[command(name = \"...\")]`";
const ALIAS: &str = "command aliases are not supported by `Specs`; remove the alias";
const LEGACY: &str = "`#[clap(...)]` and `#[structopt(...)]` are not supported here by `Specs`; \
                      write `#[command(...)]`";

/// What `clap`'s attributes on a variant say about its command.
struct VariantAttrs {
    name: String,
    /// The variant itself is marked as a subcommand.
    subcommand: bool,
    /// A rejected marker makes the variant something other than a command or a
    /// group, so no record can be asked of it.
    unsupported: bool,
}

/// Markers that decide what a variant is, apart from `subcommand`.
const UNSUPPORTED_MARKERS: [&str; 3] = ["flatten", "external_subcommand", "skip"];

fn read_variant_attrs(variant: &Variant, errors: &mut Errors) -> VariantAttrs {
    let mut name = None;
    let mut subcommand = false;
    let mut unsupported = false;
    for attr in &variant.attrs {
        if is_legacy(attr) {
            errors.at(attr, LEGACY);
            unsupported |= metas(attr, errors).iter().any(|meta| {
                is_subcommand(meta)
                    || UNSUPPORTED_MARKERS
                        .iter()
                        .any(|marker| meta.path().is_ident(marker))
            });
            continue;
        }
        if !attr.path().is_ident("command") {
            continue;
        }
        for meta in metas(attr, errors) {
            let Some(key) = meta.path().get_ident().map(Ident::to_string) else {
                continue;
            };
            unsupported |= UNSUPPORTED_MARKERS.contains(&key.as_str());
            match key.as_str() {
                "subcommand" => subcommand |= matches!(meta, Meta::Path(_)),
                "name" => match string_value(&meta) {
                    Some(_) if name.is_some() => {
                        errors.at(&meta, "`name` is repeated; keep one");
                    }
                    Some(value) => name = Some(value),
                    None => errors.at(
                        &meta,
                        "`Specs` needs the name as a string literal: `name = \"...\"`",
                    ),
                },
                "id" => errors.at(
                    &meta,
                    "`id` is not supported by `Specs`; write `name = \"...\"`",
                ),
                "rename_all" => errors.at(&meta, RENAME_ALL),
                "flatten" => errors.at(
                    &meta,
                    "flattened subcommands are not supported by `Specs`; \
                     declare the commands in this enum or as a subcommand group",
                ),
                "external_subcommand" => errors.at(
                    &meta,
                    "`external_subcommand` is not supported by `Specs`; remove the variant",
                ),
                "skip" => errors.at(
                    &meta,
                    "`skip` is not supported by `Specs`; remove the variant",
                ),
                key if is_alias(key) => errors.at(&meta, ALIAS),
                _ => {}
            }
        }
    }
    let name = name.unwrap_or_else(|| variant.ident.unraw().to_string().to_kebab_case());
    VariantAttrs {
        name,
        subcommand,
        unsupported,
    }
}

/// `None` for a variant that is already reported as one that cannot be recorded.
fn shape<'a>(variant: &'a Variant, attrs: &VariantAttrs, errors: &mut Errors) -> Option<Shape<'a>> {
    let mut subcommand_fields = Vec::new();
    let mut unsupported = attrs.unsupported;
    for field in &variant.fields {
        match read_field_attrs(field, errors) {
            // `clap` ignores this marker on the field of a newtype variant.
            Some(true) if field.ident.is_some() => subcommand_fields.push(field),
            Some(_) => {}
            None => unsupported = true,
        }
    }
    if unsupported {
        return None;
    }

    if attrs.subcommand {
        return match &variant.fields {
            Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                Some(Shape::Group(&fields.unnamed[0].ty))
            }
            _ => {
                errors.at(
                    &variant.ident,
                    "`#[command(subcommand)]` on a variant needs exactly one unnamed field",
                );
                None
            }
        };
    }

    match subcommand_fields[..] {
        [] => Some(Shape::Leaf),
        [field] => match option_argument(&field.ty) {
            Some(ty) => Some(Shape::OptionalGroup(ty)),
            None if variant.fields.len() == 1 => Some(Shape::Group(&field.ty)),
            None => {
                errors.at(
                    field,
                    "a required subcommand next to other fields is not supported by `Specs`; \
                     make it an `Option` or move the other fields",
                );
                None
            }
        },
        [_, second, ..] => {
            errors.at(second, "a command can have only one subcommand field");
            None
        }
    }
}

/// Whether the field is marked `#[command(subcommand)]`, or `None` after
/// reporting a subcommand field with a legacy attribute.
fn read_field_attrs(field: &Field, errors: &mut Errors) -> Option<bool> {
    let mut subcommand = false;
    let mut legacy = Vec::new();
    for attr in &field.attrs {
        if attr.path().is_ident("belay") {
            errors.at(attr, "`#[belay]` goes on a variant, not on a field");
        } else if attr.path().is_ident("command") {
            subcommand |= metas(attr, errors).iter().any(is_subcommand);
        } else if is_legacy(attr) {
            legacy.push(attr);
        }
    }
    // Other legacy attributes only configure an argument, which has no record.
    let mut supported = true;
    for attr in legacy {
        if metas(attr, errors).iter().any(is_subcommand) || subcommand {
            errors.at(attr, LEGACY);
            supported = false;
        }
    }
    supported.then_some(subcommand)
}

/// Whether a `#[command]` key declares any of `clap`'s kinds of alias.
fn is_alias(key: &str) -> bool {
    key.contains("alias")
}

fn is_subcommand(meta: &Meta) -> bool {
    matches!(meta, Meta::Path(path) if path.is_ident("subcommand"))
}

fn is_legacy(attr: &Attribute) -> bool {
    attr.path().is_ident("clap") || attr.path().is_ident("structopt")
}

/// The comma-separated entries of an attribute.
fn parse_metas(attr: &Attribute) -> syn::Result<Punctuated<Meta, Token![,]>> {
    attr.parse_args_with(Punctuated::parse_terminated)
}

/// [`parse_metas`], reporting a parse error and returning no entries for it.
fn metas(attr: &Attribute, errors: &mut Errors) -> Punctuated<Meta, Token![,]> {
    parse_metas(attr).unwrap_or_else(|error| {
        errors.push(error);
        Punctuated::new()
    })
}

fn string_value(meta: &Meta) -> Option<String> {
    let Meta::NameValue(pair) = meta else {
        return None;
    };
    let mut value = &pair.value;
    // `macro_rules!` wraps a forwarded expression in an invisible group.
    while let Expr::Group(group) = value {
        value = &group.expr;
    }
    match value {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

/// The `T` of `Option<T>`. `clap` recognizes only the bare, one-segment
/// spelling, so `std::option::Option<T>` is not optional to it either.
fn option_argument(mut ty: &Type) -> Option<&Type> {
    while let Type::Group(group) = ty {
        ty = &group.elem;
    }
    let Type::Path(path) = ty else {
        return None;
    };
    if path.qself.is_some() || path.path.leading_colon.is_some() || path.path.segments.len() != 1 {
        return None;
    }
    let segment = &path.path.segments[0];
    if segment.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first() {
        Some(GenericArgument::Type(ty)) if arguments.args.len() == 1 => Some(ty),
        _ => None,
    }
}

/// The keys of a variant's `#[belay(...)]` attribute.
struct Keys<'a> {
    attr: Option<&'a Attribute>,
    keys: Vec<Ident>,
    /// A key was rejected, so a missing key may only be a misspelled one.
    rejected: bool,
}

impl<'a> Keys<'a> {
    fn read(attrs: &'a [Attribute], errors: &mut Errors) -> Self {
        let mut found = Keys {
            attr: None,
            keys: Vec::new(),
            rejected: false,
        };
        for attr in attrs.iter().filter(|a| a.path().is_ident("belay")) {
            if found.attr.is_some() {
                errors.at(
                    attr,
                    "second `#[belay]` on this variant; put all keys in one",
                );
                found.rejected = true;
                continue;
            }
            found.attr = Some(attr);
            if matches!(attr.meta, Meta::Path(_)) {
                continue;
            }
            let metas = parse_metas(attr).unwrap_or_else(|error| {
                errors.push(error);
                found.rejected = true;
                Punctuated::new()
            });
            for meta in metas {
                let known = meta
                    .path()
                    .get_ident()
                    .filter(|key| ACCESS_KEYS.iter().chain(&OPTIONAL_KEYS).any(|k| *key == k));
                let problem = match known {
                    None => format!(
                        "unknown `belay` key; the keys are {}, {}",
                        ACCESS_KEYS.join(", "),
                        OPTIONAL_KEYS.join(", ")
                    ),
                    Some(key) if !matches!(meta, Meta::Path(_)) => {
                        format!("`{key}` takes no value; write `{key}` alone")
                    }
                    Some(key) if found.keys.contains(key) => {
                        format!("`{key}` is repeated; keep one")
                    }
                    Some(key) => {
                        found.keys.push(key.clone());
                        continue;
                    }
                };
                errors.at(&meta, problem);
                found.rejected = true;
            }
        }
        found
    }

    fn has(&self, name: &str) -> bool {
        self.keys.iter().any(|key| key == name)
    }

    /// The code that appends the record of a command that can run by itself.
    fn record(&self, variant: &Variant, name: &str, errors: &mut Errors) -> TokenStream {
        let access: Vec<&Ident> = self
            .keys
            .iter()
            .filter(|key| ACCESS_KEYS.iter().any(|k| *key == k))
            .collect();
        match access[..] {
            [_] => {}
            [] if self.rejected => {}
            [] => {
                let message = "this command needs a record: add `#[belay(...)]` with exactly \
                               one of `reads`, `writes` or `local`";
                match self.attr {
                    Some(attr) => errors.at(attr, message),
                    None => errors.at(&variant.ident, message),
                }
            }
            [_, second, ..] => {
                errors.at(second, "keep exactly one of `reads`, `writes` or `local`")
            }
        }

        let roles = match (self.has("human_only"), self.has("agent_only")) {
            (false, false) => quote!(Any),
            (true, false) => quote!(HumanOnly),
            (false, true) => quote!(AgentOnly),
            (true, true) => {
                for key in self.keys.iter().filter(|key| *key == "agent_only") {
                    errors.at(key, "keep only one of `human_only` and `agent_only`");
                }
                quote!(Any)
            }
        };
        let mcp = self.has("mcp");
        let needs_dir = self.has("needs_dir");
        let writes = self.has("writes");
        let in_skill = !self.has("hidden_from_skill");
        let local = self.has("local");
        quote! {
            specs.push(::belay_core::CommandSpec {
                path: ::std::vec![#name],
                mcp: #mcp,
                roles: ::belay_core::RolesAllowed::#roles,
                needs_dir: #needs_dir,
                writes: #writes,
                in_skill: #in_skill,
                local: #local,
            });
        }
    }

    /// Whether a group, which has no record of its own, is hidden.
    fn group(&self, errors: &mut Errors) -> bool {
        for key in self.keys.iter().filter(|key| *key != "hidden_from_skill") {
            errors.at(
                key,
                "a subcommand group has no record: remove this key (only \
                 `hidden_from_skill` applies to a group)",
            );
        }
        if let Some(attr) = self.attr
            && self.keys.is_empty()
            && !self.rejected
        {
            errors.at(
                attr,
                "empty `#[belay]` on a subcommand group; remove it or write \
                 `#[belay(hidden_from_skill)]`",
            );
        }
        self.has("hidden_from_skill")
    }
}
