//! The `rsx!` macro of [sorta-next](https://crates.io/crates/sorta-next).
//!
//! A fork of [`hypertext-macros`](https://crates.io/crates/hypertext-macros) 0.12.1, by
//! Vidhan Bhatt, MIT-licensed (see `LICENSE-HYPERTEXT`). Use it through `sorta_next`, which
//! re-exports `rsx!`, `rsx_borrow!` and `#[derive(Renderable)]` in `sorta_next::prelude`: the code they generate names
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

mod derive;
mod html;

use html::{AttributeValueNode, Rsx, generate::Context};
use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

use self::html::Document;

/// Renders JSX-like markup lazily, moving captured values in: `rsx! { <p>(name)</p> }`.
#[proc_macro]
pub fn rsx(tokens: TokenStream) -> TokenStream {
    lazy(tokens, true)
}

/// Like [`rsx!`](macro@rsx), borrowing captured values instead of moving them.
#[proc_macro]
pub fn rsx_borrow(tokens: TokenStream) -> TokenStream {
    lazy(tokens, false)
}

fn lazy(tokens: TokenStream, move_: bool) -> TokenStream {
    html::generate::lazy::<Document<Rsx>>(tokens.into(), move_)
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}

/// Derives `Renderable` for a struct from an `#[rsx(...)]` template.
#[proc_macro_derive(Renderable, attributes(rsx))]
pub fn derive_renderable(input: TokenStream) -> TokenStream {
    derive::renderable(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(|err| err.to_compile_error())
        .into()
}
