use std::marker::PhantomData;

use syn::{
    Ident, LitBool, LitChar, LitFloat, LitInt, LitStr, Token, custom_punctuation,
    ext::IdentExt,
    parse::{Parse, ParseStream, discouraged::Speculative},
    parse_quote,
    token::Paren,
};

use crate::html::{
    Component, Doctype, Element, ElementBody, ElementNode, Group, Literal, Nodes, Syntax,
    UnquotedName,
};

pub struct Rsx;

impl Syntax for Rsx {}

custom_punctuation!(FragmentOpen, <>);
custom_punctuation!(FragmentClose, </>);
custom_punctuation!(OpenTagSolidusEnd, />);
custom_punctuation!(CloseTagStart, </);

// Changed in sorta-next-rsx. Upstream treats any tag without a matching closing tag
// as a void element followed by siblings, so a forgotten `</p>` surfaces as a type error
// about `Element::Kind`. These report the tag instead. Only HTML's own void elements may be
// written without `/>`.
const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

fn first_span(spans: &[proc_macro2::Span]) -> proc_macro2::Span {
    spans
        .first()
        .copied()
        .unwrap_or_else(proc_macro2::Span::call_site)
}

fn never_closed(name: &str, span: proc_macro2::Span, component: bool) -> syn::Error {
    let fix = if component {
        format!("write `<{name} ... />`, or add `</{name}>`")
    } else {
        format!("add `</{name}>`")
    };
    syn::Error::new(span, format!("`<{name}>` is never closed: {fix}"))
}

// One error only: `rsx!` expands in expression position, where two would not parse.
fn closed_by_other(name: &str, span: proc_macro2::Span, closing: &str) -> syn::Error {
    syn::Error::new(
        span,
        format!("`<{name}>` is not closed: found `</{closing}>` where `</{name}>` was expected"),
    )
}

impl ElementNode<Rsx> {
    fn parse_component(input: ParseStream) -> syn::Result<Self> {
        input.parse::<Token![<]>()?;

        let name = input.parse::<Ident>()?;

        let mut attrs = Vec::new();

        while !(input.peek(Token![..]) || input.peek(Token![>]) || input.peek(OpenTagSolidusEnd)) {
            attrs.push(input.parse()?);
        }

        let dotdot = input.parse()?;

        let solidus = input.parse::<Option<Token![/]>>()?;
        input.parse::<Token![>]>()?;

        if solidus.is_some() {
            Ok(Self::Component(Component {
                name,
                attrs,
                dotdot,
                body: ElementBody::Void,
            }))
        } else {
            let mut children = Vec::new();

            while !input.peek(CloseTagStart) {
                if input.is_empty() {
                    return Err(never_closed(&name.to_string(), name.span(), true));
                    #[allow(unreachable_code)]
                    children.insert(
                        0,
                        Self::Component(Component {
                            name,
                            attrs,
                            dotdot,
                            body: ElementBody::Void,
                        }),
                    );

                    return Ok(Self::Group(Group(Nodes(children))));
                }

                children.push(input.parse()?);
            }

            let fork = input.fork();
            fork.parse::<CloseTagStart>()?;
            let closing_name = fork.parse::<Ident>()?;
            if closing_name == name {
                input.advance_to(&fork);
            } else {
                return Err(closed_by_other(
                    &name.to_string(),
                    name.span(),
                    &closing_name.to_string(),
                ));
                #[allow(unreachable_code)]
                children.insert(
                    0,
                    Self::Component(Component {
                        name,
                        attrs,
                        dotdot,
                        body: ElementBody::Void,
                    }),
                );

                return Ok(Self::Group(Group(Nodes(children))));
            }
            input.parse::<Token![>]>()?;

            Ok(Self::Component(Component {
                name,
                attrs,
                dotdot,
                body: ElementBody::Normal {
                    children: Nodes(children),
                    closing_name: Some(parse_quote!(#closing_name)),
                },
            }))
        }
    }

    fn parse_element(input: ParseStream) -> syn::Result<Self> {
        input.parse::<Token![<]>()?;

        let name: UnquotedName = input.parse()?;
        let shown = name.display_string();
        let is_void = VOID_ELEMENTS.contains(&shown.as_str());

        let mut attrs = Vec::new();

        while !(input.peek(Token![>]) || (input.peek(OpenTagSolidusEnd))) {
            attrs.push(input.parse()?);
        }
        // Changed in sorta-next-rsx: no inline script (see `check_no_inline_script`).
        crate::html::check_no_inline_script(&name, &attrs)?;

        let solidus = input.parse::<Option<Token![/]>>()?;
        input.parse::<Token![>]>()?;

        if solidus.is_some() {
            // Changed in sorta-next-rsx: `<path d="..." />` on an element that is not void
            // is the element with no children, written out with its closing tag.
            let body = if is_void {
                ElementBody::Void
            } else {
                ElementBody::Normal {
                    children: Nodes(Vec::new()),
                    closing_name: None,
                }
            };
            Ok(Self::Element(Element { name, attrs, body }))
        } else {
            let mut children = Vec::new();

            while !(input.peek(CloseTagStart)) {
                if input.is_empty() {
                    if !is_void {
                        return Err(never_closed(&shown, first_span(&name.spans()), false));
                    }
                    children.insert(
                        0,
                        Self::Element(Element {
                            name,
                            attrs,
                            body: ElementBody::Void,
                        }),
                    );

                    return Ok(Self::Group(Group(Nodes(children))));
                }
                children.push(input.parse()?);
            }

            let fork = input.fork();
            fork.parse::<CloseTagStart>()?;
            let closing_name: UnquotedName = fork.parse()?;
            if closing_name == name {
                input.advance_to(&fork);
            } else {
                if !is_void {
                    return Err(closed_by_other(
                        &shown,
                        first_span(&name.spans()),
                        &closing_name.display_string(),
                    ));
                }
                children.insert(
                    0,
                    Self::Element(Element {
                        name,
                        attrs,
                        body: ElementBody::Void,
                    }),
                );

                return Ok(Self::Group(Group(Nodes(children))));
            }
            input.parse::<Token![>]>()?;

            Ok(Self::Element(Element {
                name,
                attrs,
                body: ElementBody::Normal {
                    children: Nodes(children),
                    closing_name: Some(closing_name),
                },
            }))
        }
    }
}

impl Parse for ElementNode<Rsx> {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Changed in sorta-next-rsx: a closing tag here has nothing to close (children loops stop before `</`).
        if input.peek(CloseTagStart) && !input.peek(FragmentClose) {
            let fork = input.fork();
            fork.parse::<CloseTagStart>()?;
            if let Ok(name) = fork.parse::<UnquotedName>() {
                let shown = name.display_string();
                return Err(syn::Error::new(
                    first_span(&name.spans()),
                    format!("`</{shown}>` has no matching `<{shown}>` open at this point"),
                ));
            }
        }

        let lookahead = input.lookahead1();

        if lookahead.peek(Token![<]) {
            let fork = input.fork();
            fork.parse::<Token![<]>()?;
            let lookahead = fork.lookahead1();
            if lookahead.peek(Token![>]) {
                input.parse().map(Self::Group)
            } else if lookahead.peek(Ident::peek_any) {
                if fork.parse::<UnquotedName>()?.is_component() {
                    input.call(Self::parse_component)
                } else {
                    input.call(Self::parse_element)
                }
            } else if lookahead.peek(Token![!]) {
                input.parse().map(Self::Doctype)
            } else {
                Err(lookahead.error())
            }
        } else if lookahead.peek(Token![@]) {
            input.parse().map(Self::Control)
        } else if lookahead.peek(Paren) {
            input.parse().map(Self::Expr)
        } else if lookahead.peek(Token![%]) {
            input.parse().map(Self::DisplayExpr)
        } else if lookahead.peek(Token![?]) {
            input.parse().map(Self::DebugExpr)
        } else if lookahead.peek(LitStr)
            || lookahead.peek(LitInt)
            || lookahead.peek(LitBool)
            || lookahead.peek(LitFloat)
            || lookahead.peek(LitChar)
        {
            input.parse().map(Self::Literal)
        } else if lookahead.peek(Ident::peek_any) {
            let ident = input.call(Ident::parse_any)?;

            let ident_string = if input.peek(Ident::peek_any)
                || input.peek(LitInt)
                || input.peek(LitBool)
                || input.peek(LitFloat)
            {
                format!("{ident} ")
            } else {
                ident.to_string()
            };

            Ok(Self::Literal(Literal::Str(LitStr::new(
                &ident_string,
                ident.span(),
            ))))
        } else if input.peek(syn::token::Brace) {
            // Changed in sorta-next-rsx: the JSX habit, or `if`/`for`/`match` written without `@`.
            Err(input.error(
                "`{` is not valid here: write a value as `(expr)`, and control flow as `@if`, `@for` or `@match`",
            ))
        } else {
            // Changed in sorta-next-rsx: almost always punctuation in unquoted text.
            Err(input.error(
                "unexpected token: text with punctuation must be quoted (`\"Hello, world.\"`), and a value is written `(expr)`",
            ))
        }
    }
}

impl Parse for Doctype<Rsx> {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(Self {
            lt_token: input.parse()?,
            bang_token: input.parse()?,
            doctype_token: input.parse()?,
            html_token: input.parse()?,
            gt_token: input.parse()?,
            phantom: PhantomData,
        })
    }
}

impl Parse for Group<ElementNode<Rsx>> {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        input.parse::<FragmentOpen>()?;

        let mut nodes = Vec::new();

        while !input.peek(FragmentClose) {
            nodes.push(input.parse()?);
        }

        input.parse::<FragmentClose>()?;

        Ok(Self(Nodes(nodes)))
    }
}
