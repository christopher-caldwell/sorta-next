use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{DeriveInput, Error, spanned::Spanned};

use crate::{
    Document, Rsx,
    html::{self, generate::Generator},
};

#[allow(clippy::needless_pass_by_value)]
pub fn renderable(input: DeriveInput) -> syn::Result<TokenStream> {
    renderable_element(&input)?.ok_or_else(|| {
        Error::new(
            Span::call_site(),
            "expected an `rsx` attribute: #[rsx(<p>(self.name)</p>)]",
        )
    })
}

fn renderable_element(input: &DeriveInput) -> syn::Result<Option<TokenStream>> {
    let mut attrs = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("rsx"))
        .map(|attr| {
            (
                attr,
                html::generate::lazy::<Document<Rsx>>
                    as fn(TokenStream, bool) -> syn::Result<TokenStream>,
            )
        })
        .peekable();

    let (lazy_fn, tokens) = match (attrs.next(), attrs.peek()) {
        (Some((attr, f)), None) => (f, attr.meta.require_list()?.tokens.clone()),
        (Some((attr, _)), Some(_)) => {
            let mut error = Error::new(attr.span(), "cannot have multiple `rsx` attributes");
            for (attr, _) in attrs {
                error.combine(syn::Error::new(
                    attr.span(),
                    "cannot have multiple `rsx` attributes",
                ));
            }
            return Err(error);
        }
        (None, _) => {
            return Ok(None);
        }
    };

    let lazy = lazy_fn(tokens, true)?;

    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let buffer_ident = Generator::buffer_ident();
    let output = quote! {
        #[automatically_derived]
        impl #impl_generics ::sorta_next::__private::hypertext::Renderable for #name #ty_generics #where_clause {
            fn render_to(&self, #buffer_ident: &mut ::sorta_next::__private::hypertext::Buffer) {
                ::sorta_next::__private::hypertext::Renderable::render_to(&#lazy, #buffer_ident);
            }
        }
    };
    Ok(Some(output))
}
