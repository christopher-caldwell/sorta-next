//! `#[component]` for [sorta-next](https://docs.rs/sorta-next): turns a function into a
//! `<Tag>` for `rsx!`. Use it as `sorta_next::component` (it is in `sorta_next::prelude`).
//!
//! ```ignore
//! #[component]
//! pub fn card<'a, R: Renderable>(
//!     title: &'a str,                      // required
//!     href: Option<&'a str>,               // optional: any `Option` defaults to `None`
//!     #[default] compact: bool,            // optional: `Default::default()`
//!     #[default("text")] kind: &'a str,    // optional: this value
//!     children: &R,                        // what is between the tags
//! ) -> impl Renderable { rsx! { ... } }
//! ```
//!
//! A `///` doc comment on a parameter documents the prop: rustc does not allow one on a
//! function parameter, so it is moved to the builder's setter for that prop, where rustdoc
//! and an editor's hover show it at the tag.
//!
//! It generates a struct named after the function in PascalCase, with a builder that the
//! forked `rsx!` (sorta-next-rsx) calls. A missing required prop, an unknown prop, or a prop of the wrong
//! type is a compile error at the tag. The builder is generated here, not by a builder crate,
//! so that those errors can name the tag and the prop.
//!
//! Parameter types follow hypertext's own `#[component]`: `&T` is stored as `T` and lent to
//! the function, `&'a T` and everything else is stored as written.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
    FnArg, GenericArgument, GenericParam, Ident, ItemFn, Pat, PathArguments, Type, parse_macro_input, parse_quote,
};

#[proc_macro_attribute]
pub fn component(_args: TokenStream, input: TokenStream) -> TokenStream {
    let mut function = parse_macro_input!(input as ItemFn);
    match expand(&mut function) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

enum Kind {
    /// Must be set at the tag. Holds the builder's type-state parameter for it.
    Required(Ident),
    /// `Option<T>`: the setter takes `T`, `maybe_<name>` takes the `Option`.
    Optional(Type),
    /// `#[default]` or `#[default(expr)]`.
    Default(Option<TokenStream2>),
}

struct Prop {
    name: Ident,
    ty: Type,
    kind: Kind,
    lend: TokenStream2,
    /// The parameter's `///` lines, moved to its setters.
    docs: Vec<syn::Attribute>,
}

fn expand(function: &mut ItemFn) -> syn::Result<TokenStream2> {
    let vis = function.vis.clone();
    let fn_name = function.sig.ident.clone();
    let tag = pascal_case(&fn_name.to_string());
    let struct_name = format_ident!("{}", tag, span = fn_name.span());
    let builder_name = format_ident!("{}Builder", tag, span = fn_name.span());
    let props_mod = format_ident!("__{}_props", fn_name);

    let mut props = Vec::new();

    for input in &mut function.sig.inputs {
        let FnArg::Typed(param) = input else {
            return Err(syn::Error::new_spanned(input, "a component cannot take `self`"));
        };
        let Pat::Ident(pat) = &*param.pat else {
            return Err(syn::Error::new_spanned(&param.pat, "a component prop must be a plain name"));
        };
        let name = pat.ident.clone();

        // `#[default]` / `#[default(expr)]` belong to this macro, and rustc rejects doc
        // comments on parameters, so take both off the function.
        let mut default = None;
        let mut error = None;
        let mut docs = Vec::new();
        param.attrs.retain(|attr| {
            if attr.path().is_ident("doc") {
                docs.push(attr.clone());
                return false;
            }
            if !attr.path().is_ident("default") {
                return true;
            }
            match &attr.meta {
                syn::Meta::Path(_) => default = Some(None),
                syn::Meta::List(list) => default = Some(Some(list.tokens.clone())),
                syn::Meta::NameValue(pair) => {
                    error = Some(syn::Error::new_spanned(pair, "write `#[default(value)]`"));
                }
            }
            false
        });
        if let Some(error) = error {
            return Err(error);
        }

        // `&T` is stored owned and lent to the function; `&'a T` is stored as written.
        let (ty, lend) = match &*param.ty {
            Type::Reference(reference) if reference.lifetime.is_none() => {
                if reference.mutability.is_some() {
                    return Err(syn::Error::new_spanned(reference, "a prop cannot be `&mut`"));
                }
                ((*reference.elem).clone(), quote!(&))
            }
            other => (other.clone(), quote!()),
        };

        let kind = match (default, option_inner(&ty)) {
            (Some(value), _) => Kind::Default(value),
            (None, Some(inner)) => Kind::Optional(inner),
            (None, None) => Kind::Required(format_ident!("__P{}", props.len())),
        };
        props.push(Prop { name, ty, kind, lend, docs });
    }

    let generics = &function.sig.generics;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    // The component's own generic arguments, to spell the builder's type with a chosen state.
    let own_args: Vec<TokenStream2> = generics
        .params
        .iter()
        .map(|param| match param {
            GenericParam::Lifetime(p) => {
                let l = &p.lifetime;
                quote!(#l)
            }
            GenericParam::Type(p) => {
                let i = &p.ident;
                quote!(#i)
            }
            GenericParam::Const(p) => {
                let i = &p.ident;
                quote!(#i)
            }
        })
        .collect();
    let states: Vec<&Ident> =
        props.iter().filter_map(|p| if let Kind::Required(state) = &p.kind { Some(state) } else { None }).collect();

    // Builder generics: the component's, plus one state parameter per required prop.
    let mut any_state = generics.clone();
    // On `build` itself, not its impl block, so a missing prop reports the trait's message.
    let mut complete = Vec::new();
    for prop in &props {
        if let Kind::Required(state) = &prop.kind {
            let name = &prop.name;
            any_state.params.push(parse_quote!(#state));
            complete.push(quote!(#state: #props_mod::#name));
        }
    }
    let (any_impl, any_ty, _) = any_state.split_for_impl();

    let names: Vec<&Ident> = props.iter().map(|p| &p.name).collect();
    let struct_fields = props.iter().map(|Prop { name, ty, docs, .. }| quote!(#(#docs)* #vis #name: #ty));
    let builder_fields = props.iter().map(|Prop { name, ty, kind, .. }| match kind {
        Kind::Optional(_) => quote!(#name: #ty),
        _ => quote!(#name: ::core::option::Option<#ty>),
    });
    let arguments = props.iter().map(|Prop { name, lend, .. }| quote!(#lend self.#name));

    // One trait per required prop. It is implemented only for the "set" state, so leaving the
    // prop out fails `build()` with the message written here.
    let mut traits = Vec::new();
    let mut setters = Vec::new();
    let mut finish = Vec::new();
    for prop in &props {
        let Prop { name, ty, kind, docs, .. } = prop;
        match kind {
            Kind::Required(state) => {
                let (message, label) = if name == "children" {
                    (
                        format!("`<{tag}>` needs children"),
                        format!("write `<{tag} ...>...</{tag}>`, not `<{tag} ... />`"),
                    )
                } else {
                    (
                        format!("`<{tag}>` is missing the required prop `{name}`"),
                        format!("add `{name}=...` to this `<{tag}>`"),
                    )
                };
                traits.push(quote! {
                    #[diagnostic::on_unimplemented(message = #message, label = #label)]
                    pub trait #name {}
                    impl #name for ::sorta_next::__private::Set {}
                });
                let next =
                    states.iter().map(|s| if *s == state { quote!(::sorta_next::__private::Set) } else { quote!(#s) });
                let moved = names.iter().map(|other| {
                    if *other == name {
                        quote!(#other: ::core::option::Option::Some(value))
                    } else {
                        quote!(#other: self.#other)
                    }
                });
                setters.push(quote! {
                    #(#docs)*
                    pub fn #name(self, value: #ty) -> #builder_name<#(#own_args,)* #(#next),*> {
                        #builder_name { #(#moved,)* __state: ::core::marker::PhantomData }
                    }
                });
                finish.push(quote!(#name: self.#name.expect("set, by the builder's type state")));
            }
            Kind::Optional(inner) => {
                let maybe = format_ident!("maybe_{}", name);
                let maybe_doc =
                    format!("Sets `{name}` from an `Option`: `{maybe}=(value)` at the tag. `None` leaves it unset.");
                setters.push(quote! {
                    #(#docs)*
                    #[doc = ""]
                    #[doc = concat!("Takes the value inside the `Option`; to pass an `Option`, use `", stringify!(#maybe), "`.")]
                    pub fn #name(mut self, value: #inner) -> Self {
                        self.#name = ::core::option::Option::Some(value);
                        self
                    }
                    #(#docs)*
                    #[doc = ""]
                    #[doc = #maybe_doc]
                    pub fn #maybe(mut self, value: #ty) -> Self {
                        self.#name = value;
                        self
                    }
                });
                finish.push(quote!(#name: self.#name));
            }
            Kind::Default(value) => {
                setters.push(quote! {
                    #(#docs)*
                    pub fn #name(mut self, value: #ty) -> Self {
                        self.#name = ::core::option::Option::Some(value);
                        self
                    }
                });
                finish.push(match value {
                    Some(value) => quote!(#name: self.#name.unwrap_or_else(|| #value)),
                    None => quote!(#name: self.#name.unwrap_or_default()),
                });
            }
        }
    }

    // Without a `children` prop, `<Tag>...</Tag>` would be "no method named `children`".
    // This method exists only to fail with a sentence about the tag.
    if !names.iter().any(|name| *name == "children") {
        let message = format!("`<{tag}>` does not take children");
        let label = format!("write `<{tag} ... />`, or add a `children` prop to `{fn_name}`");
        traits.push(quote! {
            #[diagnostic::on_unimplemented(message = #message, label = #label)]
            pub trait children {}
        });
        setters.push(quote! {
            pub fn children<__C: #props_mod::children>(self, _children: __C) -> Self {
                self
            }
        });
    }

    let unset = states.iter().map(|_| quote!(::sorta_next::__private::Unset));
    // The struct is what rustdoc lists: the function's own docs, then where it comes from.
    let fn_docs = function.attrs.iter().filter(|attr| attr.path().is_ident("doc"));
    let struct_doc = format!("The `<{tag}>` tag: [`{fn_name}`]'s props, one field each.");

    Ok(quote! {
        // Callers name every prop at the tag, so a long parameter list is not the problem
        // `too_many_arguments` is about.
        #[allow(clippy::needless_lifetimes, clippy::too_many_arguments)]
        #function

        #(#fn_docs)*
        #[doc = ""]
        #[doc = #struct_doc]
        #vis struct #struct_name #impl_generics #where_clause {
            #(#struct_fields),*
        }

        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        #vis mod #props_mod {
            #(#traits)*
        }

        #[doc(hidden)]
        #vis struct #builder_name #any_impl #where_clause {
            #(#builder_fields,)*
            __state: ::core::marker::PhantomData<fn() -> (#(#states,)*)>,
        }

        #[automatically_derived]
        impl #impl_generics #struct_name #ty_generics #where_clause {
            #[doc(hidden)]
            pub fn builder() -> #builder_name<#(#own_args,)* #(#unset),*> {
                #builder_name {
                    #(#names: ::core::option::Option::None,)*
                    __state: ::core::marker::PhantomData,
                }
            }
        }

        #[automatically_derived]
        #[allow(clippy::type_complexity)]
        impl #any_impl #builder_name #any_ty #where_clause {
            #(#setters)*
        }

        #[automatically_derived]
        impl #any_impl #builder_name #any_ty #where_clause {
            pub fn build(self) -> #struct_name #ty_generics
            where
                #(#complete,)*
            {
                #struct_name { #(#finish),* }
            }
        }

        #[automatically_derived]
        impl #impl_generics ::sorta_next::__private::hypertext::Renderable
            for #struct_name #ty_generics #where_clause
        {
            fn render_to(&self, buffer: &mut ::sorta_next::__private::hypertext::Buffer) {
                ::sorta_next::__private::hypertext::Renderable::render_to(
                    &#fn_name(#(#arguments),*),
                    buffer,
                );
            }
        }
    })
}

/// `T` if the type is written `Option<T>`.
fn option_inner(ty: &Type) -> Option<Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    if last.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &last.arguments else { return None };
    match args.args.first()? {
        GenericArgument::Type(inner) if args.args.len() == 1 => Some(inner.clone()),
        _ => None,
    }
}

fn pascal_case(name: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}
