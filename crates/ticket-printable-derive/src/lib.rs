//! `#[derive(Printable)]` — the projection from an annotated struct to the
//! `variables` JSON a [`TicketDoc`](https://docs.rs/ticket-core) renders against.
//!
//! The derive is deliberately dumb: it walks the struct's named fields and, for
//! each one the host hasn't hidden, emits three parallel things —
//!   * a key in `to_value()` (the real data at render time),
//!   * a key in `sample_json()` (placeholder data for the editor preview),
//!   * an entry in `var_types()` (leaf → `VarType`, so the editor offers the
//!     right formatting).
//!
//! It knows nothing about databases, web frameworks, or the field types
//! themselves — every field is treated uniformly as `T: Printable`, so a leaf
//! (`String`, `Decimal`, …) and a nested `#[derive(Printable)]` struct compose
//! the same way. Assembling the struct from real rows is the host's job.
//!
//! ## Field policy — pure denylist
//!
//! Every field is a variable **unless** marked `#[printable(hidden)]`. A new
//! column added to a model becomes available in the editor automatically; there
//! is nothing to remember to update. Hide the handful of internal fields (ids,
//! foreign keys, sync flags, secrets) explicitly.
//!
//! ## Flattening
//!
//! `#[printable(flatten)]` lifts a nested struct's variables to the level of
//! the struct that holds it, as `serde(flatten)` does — so a read model that
//! wraps a row (`{ unit: Unit, address: Option<Address> }`) prints
//! `reception_unit.code` and `reception_unit.address.street`, not
//! `reception_unit.unit.code`. The flattened field must project to an object;
//! one that projects to anything else (an `Option` that is `None`) adds nothing.
//!
//! ## Enums
//!
//! An enum whose variants carry no data is a text leaf: it prints its
//! `Display` output (derive `Display` with `strum`, or write it), and the editor
//! previews the variant marked `#[printable(sample)]`, or the first one.

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Fields};

/// Derive [`Printable`](https://docs.rs/ticket-printable/latest/ticket_printable/trait.Printable.html) for a struct with named fields, or
/// for an enum whose variants carry no data.
///
/// Field attributes: `#[printable(hidden)]` excludes the field from every
/// projection; `#[printable(flatten)]` lifts its variables to this struct's
/// level.
///
/// An enum of unit variants is a text leaf: its value is the variant's
/// `Display` output, so the enum must implement `Display` (e.g. with
/// `strum::Display`). Its sample — what the editor previews — is the variant
/// marked `#[printable(sample)]`, or the first variant when none is.
#[proc_macro_derive(Printable, attributes(printable))]
pub fn derive_printable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;

    let fields = match &input.data {
        Data::Struct(s) => match &s.fields {
            Fields::Named(named) => &named.named,
            _ => {
                return syn::Error::new_spanned(
                    name,
                    "Printable can only be derived for structs with named fields",
                )
                .to_compile_error()
                .into();
            }
        },
        Data::Enum(e) => return derive_enum(&input, e).into(),
        Data::Union(_) => {
            return syn::Error::new_spanned(
                name,
                "Printable can only be derived for structs and enums",
            )
            .to_compile_error()
            .into();
        }
    };
    let (impl_g, ty_g, where_g) = input.generics.split_for_impl();

    let mut to_value = Vec::new();
    let mut sample = Vec::new();
    let mut var_types = Vec::new();

    for f in fields {
        if is_hidden(f) {
            continue;
        }
        let ident = f.ident.as_ref().expect("named field");
        let ty = &f.ty;
        let key = ident.to_string();

        if has_flag(f, "flatten") {
            to_value.push(quote! {
                if let ::ticket_printable::serde_json::Value::Object(__inner) =
                    ::ticket_printable::Printable::to_value(&self.#ident)
                {
                    __map.extend(__inner);
                }
            });
            sample.push(quote! {
                if let ::ticket_printable::serde_json::Value::Object(__inner) =
                    <#ty as ::ticket_printable::Printable>::sample_json()
                {
                    __map.extend(__inner);
                }
            });
            var_types.push(quote! {
                <#ty as ::ticket_printable::Printable>::var_types(__prefix, __out);
            });
            continue;
        }

        to_value.push(quote! {
            __map.insert(#key.to_string(), ::ticket_printable::Printable::to_value(&self.#ident));
        });
        sample.push(quote! {
            __map.insert(#key.to_string(), <#ty as ::ticket_printable::Printable>::sample_json());
        });
        var_types.push(quote! {
            <#ty as ::ticket_printable::Printable>::var_types(
                &::std::format!("{}{}.", __prefix, #key),
                __out,
            );
        });
    }

    quote! {
        impl #impl_g ::ticket_printable::Printable for #name #ty_g #where_g {
            fn to_value(&self) -> ::ticket_printable::serde_json::Value {
                let mut __map = ::ticket_printable::serde_json::Map::new();
                #(#to_value)*
                ::ticket_printable::serde_json::Value::Object(__map)
            }
            fn sample_json() -> ::ticket_printable::serde_json::Value {
                let mut __map = ::ticket_printable::serde_json::Map::new();
                #(#sample)*
                ::ticket_printable::serde_json::Value::Object(__map)
            }
            fn var_types(
                __prefix: &str,
                __out: &mut ::std::collections::BTreeMap<::std::string::String, ::ticket_printable::VarType>,
            ) {
                #(#var_types)*
            }
        }
    }
    .into()
}

/// A fieldless enum as a text leaf: the variant's `Display`, sampled at the
/// `#[printable(sample)]` variant or the first.
fn derive_enum(input: &DeriveInput, data: &syn::DataEnum) -> proc_macro2::TokenStream {
    let name = &input.ident;
    if let Some(variant) = data
        .variants
        .iter()
        .find(|v| !matches!(v.fields, Fields::Unit))
    {
        return syn::Error::new_spanned(
            variant,
            "Printable can only be derived for an enum whose variants carry no data",
        )
        .to_compile_error();
    }
    let marked: Vec<_> = data
        .variants
        .iter()
        .filter(|v| attrs_have_flag(&v.attrs, "sample"))
        .collect();
    let sample = match marked.as_slice() {
        [] => match data.variants.first() {
            Some(first) => first,
            None => {
                return syn::Error::new_spanned(
                    name,
                    "Printable needs at least one variant to take a sample from",
                )
                .to_compile_error();
            }
        },
        [one] => *one,
        [_, second, ..] => {
            return syn::Error::new_spanned(
                second,
                "only one variant can be marked #[printable(sample)]",
            )
            .to_compile_error();
        }
    };
    let sample = &sample.ident;
    let (impl_g, ty_g, where_g) = input.generics.split_for_impl();
    quote! {
        impl #impl_g ::ticket_printable::Printable for #name #ty_g #where_g {
            fn to_value(&self) -> ::ticket_printable::serde_json::Value {
                ::ticket_printable::serde_json::Value::String(::std::string::ToString::to_string(self))
            }
            fn sample_json() -> ::ticket_printable::serde_json::Value {
                ::ticket_printable::serde_json::Value::String(
                    ::std::string::ToString::to_string(&#name::#sample),
                )
            }
            fn var_types(
                __prefix: &str,
                __out: &mut ::std::collections::BTreeMap<::std::string::String, ::ticket_printable::VarType>,
            ) {
                __out.insert(
                    __prefix.trim_end_matches('.').to_string(),
                    ::ticket_printable::VarType::Text,
                );
            }
        }
    }
}

/// True when the field carries `#[printable(hidden)]`.
fn is_hidden(field: &syn::Field) -> bool {
    has_flag(field, "hidden")
}

/// True when the field's `#[printable(...)]` holds `flag`.
fn has_flag(field: &syn::Field, flag: &str) -> bool {
    attrs_have_flag(&field.attrs, flag)
}

/// True when one of `attrs` is a `#[printable(...)]` holding `flag`.
fn attrs_have_flag(attrs: &[syn::Attribute], flag: &str) -> bool {
    let mut found = false;
    for attr in attrs {
        if !attr.path().is_ident("printable") {
            continue;
        }
        // Best-effort parse inside `#[printable(...)]`. Unknown tokens are
        // ignored so the vocabulary can grow without breaking.
        let _ = attr.parse_nested_meta(|meta| {
            if meta.path.is_ident(flag) {
                found = true;
            }
            Ok(())
        });
    }
    found
}
