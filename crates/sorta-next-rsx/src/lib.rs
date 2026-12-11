//! The `rsx!` and `maud!` macros of [sorta-next](https://crates.io/crates/sorta-next).
//!
//! A fork of [`hypertext-macros`](https://crates.io/crates/hypertext-macros) 0.12.1, by
//! Vidhan Bhatt, MIT-licensed (see `LICENSE-HYPERTEXT`). Use it through `sorta_next`, which
//! re-exports these macros in `sorta_next::prelude`: the code they generate names
//! `::sorta_next::__private::hypertext`, so it compiles only in a crate that depends on
//! `sorta-next`, and it targets the exact `hypertext` version `sorta-next` pins.
//!
//! What differs from upstream (the full diff is `hypertext-macros-0.12.1.patch`):
//!
//! - Component tags (`<Card title="x">...</Card>`) build their props through a builder, so a
//!   `#[component]` from `sorta-next` can have optional props with defaults, and a missing
//!   or unknown prop is a compile error at the tag.
//! - Clearer compile errors for markup mistakes: JSX-style `{...}` braces, unclosed and
//!   mismatched tags, inline `<script>` code and `on*` handler attributes, `javascript:` URLs.
//! - Generated code reaches the `hypertext` runtime through `sorta_next`, so a site needs
//!   no direct `hypertext` dependency.
//!
//! The syntax itself is upstream's: see the
//! [hypertext documentation](https://docs.rs/hypertext/0.12.1/hypertext/).

mod component;
mod derive;
mod html;

use html::{AttributeValueNode, Nodes};
use proc_macro::TokenStream;
use syn::{DeriveInput, ItemFn, parse::Parse, parse_macro_input};

use self::html::{Document, Maud, Rsx, Syntax};
use crate::{component::ComponentArgs, html::generate::Context};

/// Renders maud-syntax markup lazily, moving captured values in.
#[proc_macro]
pub fn maud(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    lazy::<Maud>(tokens, true)
}

/// Like [`maud!`](macro@maud), borrowing captured values instead of moving them.
#[proc_macro]
pub fn maud_borrow(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    lazy::<Maud>(tokens, false)
}

/// Renders JSX-like markup lazily, moving captured values in: `rsx! { <p>(name)</p> }`.
#[proc_macro]
pub fn rsx(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    lazy::<Rsx>(tokens, true)
}

/// Like [`rsx!`](macro@rsx), borrowing captured values instead of moving them.
#[proc_macro]
pub fn rsx_borrow(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    lazy::<Rsx>(tokens, false)
}

/// Renders maud-syntax markup with no dynamic parts to a `Raw` string literal at compile time.
#[proc_macro]
pub fn maud_static(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    static_::<Maud>(tokens)
}

/// Renders rsx markup with no dynamic parts to a `Raw` string literal at compile time.
#[proc_macro]
pub fn rsx_static(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    static_::<Rsx>(tokens)
}

fn lazy<S: Syntax>(tokens: proc_macro::TokenStream, move_: bool) -> proc_macro::TokenStream
where
    Document<S>: Parse,
{
    html::generate::lazy::<Document<S>>(tokens.into(), move_)
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

fn static_<S: Syntax>(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream
where
    Document<S>: Parse,
{
    html::generate::literal::<Document<S>>(tokens.into())
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Renders an attribute value lazily, moving captured values in.
#[proc_macro]
pub fn attribute(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    attribute_lazy(tokens, true)
}

/// Like [`attribute!`](macro@attribute), borrowing captured values.
#[proc_macro]
pub fn attribute_borrow(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    attribute_lazy(tokens, false)
}

fn attribute_lazy(tokens: proc_macro::TokenStream, move_: bool) -> proc_macro::TokenStream {
    html::generate::lazy::<Nodes<AttributeValueNode>>(tokens.into(), move_)
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Renders a static attribute value at compile time.
#[proc_macro]
pub fn attribute_static(tokens: proc_macro::TokenStream) -> proc_macro::TokenStream {
    html::generate::literal::<Nodes<AttributeValueNode>>(tokens.into())
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Derives `Renderable` for a struct from a `#[rsx(...)]`, `#[maud(...)]` or `#[attribute(...)]` template.
#[proc_macro_derive(Renderable, attributes(maud, rsx, attribute))]
pub fn derive_renderable(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    derive::renderable(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Upstream's `#[component]`. Sites use `sorta_next::component` instead, which supports
/// optional props; this one is kept so the fork stays a superset of upstream.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr = parse_macro_input!(attr as ComponentArgs);
    let item = parse_macro_input!(item as ItemFn);

    component::generate(attr, &item)
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}
