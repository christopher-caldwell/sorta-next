use proc_macro2::TokenStream;
use quote::{ToTokens, quote, quote_spanned};
use syn::{
    Ident, LitBool, LitChar, LitFloat, LitInt, LitStr, Token,
    parse::{Parse, ParseStream},
    token::{Brace, Paren},
};

use super::{ElementBody, Generate, Generator, Literal, ParenExpr, Syntax};
use crate::{AttributeValueNode, Context};

pub struct Component<S: Syntax> {
    pub name: Ident,
    pub attrs: Vec<ComponentAttribute>,
    pub dotdot: Option<Token![..]>,
    pub body: ElementBody<S>,
}

impl<S: Syntax> Generate for Component<S> {
    const CONTEXT: Context = Context::Node;

    fn generate(&self, g: &mut Generator) {
        // Changed in sorta-next-rsx. Upstream builds the component with a struct
        // literal (`Name { prop: value, children, ..Default::default() }`), which cannot
        // combine defaulted props with children. This calls a compile-time-checked builder
        // instead: `Name::builder().prop(value).children(..).build()`. A trailing `..` is
        // accepted and ignored.
        let setters = self.attrs.iter().map(|attr| {
            let name = &attr.name;
            let value = &attr.value_expr();

            quote!(.#name(#value))
        });

        let children = match &self.body {
            ElementBody::Normal { children, .. } => {
                let buffer_ident = Generator::buffer_ident();

                let block = g.block_with(Brace::default(), |g| {
                    g.push(children);
                });

                let lazy = quote! {
                    ::sorta_next::__private::hypertext::Lazy::dangerously_create(
                        |#buffer_ident: &mut ::sorta_next::__private::hypertext::Buffer|
                            #block
                    )
                };

                let children_ident = Ident::new("children", self.name.span());

                quote!(.#children_ident(#lazy))
            }
            ElementBody::Void => quote!(),
        };

        let name = &self.name;
        let _ = &self.dotdot;
        // Spanned to the tag name, so "missing prop" errors point at the tag.
        let build = quote_spanned!(name.span()=> build);

        let init = quote! {
            #name::builder() #(#setters)* #children .#build()
        };

        g.push_expr(Paren::default(), Self::CONTEXT, &init);
    }
}

pub struct ComponentAttribute {
    name: Ident,
    value: ComponentAttributeValue,
}

impl ComponentAttribute {
    fn value_expr(&self) -> TokenStream {
        match &self.value {
            ComponentAttributeValue::Literal(lit) => lit.to_token_stream(),
            ComponentAttributeValue::Ident(ident) => ident.to_token_stream(),
            ComponentAttributeValue::Expr(expr) => {
                let mut tokens = TokenStream::new();

                // Changed in sorta-next-rsx: the value is now a method argument, so it needs no parentheses.
                expr.expr.to_tokens(&mut tokens);

                tokens
            }
        }
    }
}

impl Parse for ComponentAttribute {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        // Changed in sorta-next-rsx: `attr=[option]` is how an element attribute takes an `Option`.
        if input.peek(syn::token::Bracket) {
            return Err(input.error(format!(
                "a component prop does not take `[...]`: to pass an `Option`, write `maybe_{name}=(value)`; `{name}=` takes the value inside it"
            )));
        }
        Ok(Self {
            name,
            value: input.parse()?,
        })
    }
}

pub enum ComponentAttributeValue {
    Literal(Literal),
    Ident(Ident),
    Expr(ParenExpr<AttributeValueNode>),
}

impl Parse for ComponentAttributeValue {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let lookahead = input.lookahead1();

        if lookahead.peek(LitStr)
            || lookahead.peek(LitInt)
            || lookahead.peek(LitBool)
            || lookahead.peek(LitFloat)
            || lookahead.peek(LitChar)
        {
            input.call(Literal::parse_any).map(Self::Literal)
        } else if lookahead.peek(Ident) {
            input.parse().map(Self::Ident)
        } else if lookahead.peek(Paren) {
            input.parse().map(Self::Expr)
        } else if input.peek(syn::token::Brace) {
            // Changed in sorta-next-rsx: `{ "a" (b) }` builds an HTML attribute, not a component prop.
            Err(input.error(
                "a component prop takes a literal, a variable or `(expr)`: write `(format!(...))` instead of `{ ... }`",
            ))
        } else {
            Err(lookahead.error())
        }
    }
}
