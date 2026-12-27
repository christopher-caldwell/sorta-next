//! A small file-routed HTML framework on [axum]: files under a site's `src/app` become
//! routes, `layout.rs` files wrap them, and markup is written in [`rsx!`] with compile-checked
//! [`#[component]`](macro@component)s. Everything else (state, forms, JSON, middleware) is
//! plain axum.
//!
//! **The guide is `CONVENTIONS.md`**, at the root of the repository and included in this
//! crate's package: it covers the API and the patterns a site uses. These
//! docs are the reference for each item.
//!
//! A site uses three crates: this one, [`sorta-next-build`](https://docs.rs/sorta-next-build)
//! from its `build.rs` (the router from `src/app`, the stylesheet, client scripts), and, in
//! tests, this crate's `testing` feature. The pieces here:
//!
//! - [`Page`], [`Meta`] and [`Layout`]: what a page returns, and what layouts see and return.
//! - [`prelude`]: `use sorta_next::prelude::*;` at the top of every page and component file.
//! - [`assets`]: serving the hashed stylesheet and scripts `sorta-next-build` embedded.
//! - [`crawl`]: `robots.txt`, a sitemap and `security.txt` from a few facts about the site.
//! - [`compression()`], [`export`] and [`exported`]: compressing rendered pages, writing
//!   `.prerender()` pages to files at build time, and serving those files.
//! - [`fetch()`] and `testing`: requests through the router in-process.
//!
//! The public API is stable from 0.0.4 onward. Cargo requires an explicit upgrade between 0.0.x versions.
//!
//! # Features
//!
//! - `compression` (default): [`compression()`], the response compression layer.
//! - `export`: [`export`], for a site's `export` subcommand.
//! - `testing`: `sorta_next::testing`, for `[dev-dependencies]` only.

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::Request,
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Response},
};

/// The type of an attribute declared by a site, such as a library's `hx-get`
/// (CONVENTIONS, "When the compiler says"). It is hypertext's, which `rsx!` checks attributes
/// with; a site never depends on `hypertext` itself.
pub use hypertext::validation::Attribute;
pub use sorta_next_macros::component;
pub use sorta_next_rsx::{rsx, rsx_borrow};

// So the paths `rsx!` and `#[component]` generate (`::sorta_next::...`) resolve in this
// crate's own code and tests too.
extern crate self as sorta_next;

pub mod assets;
#[cfg(feature = "compression")]
mod compression;
pub mod crawl;
#[cfg(feature = "export")]
pub mod export;
pub mod exported;
mod fetch;
pub mod image;
pub mod metadata;
mod negotiate;
pub mod redirects;
pub mod route_params;
pub mod scripts;
#[cfg(feature = "testing")]
pub mod testing;
mod validate;

#[cfg(feature = "compression")]
pub use compression::{compression, compression_level};
pub use fetch::{Fetched, fetch, fetch_html, fetch_request};
pub use validate::{Validators, validators};

/// Everything a page or component file needs: `use sorta_next::prelude::*;`
pub mod prelude {
    // What of hypertext a site meets: `Renderable` (a component returns `impl Renderable`),
    // `.render()` on it, `Raw` (trusted HTML, written out loud), and the attribute traits
    // `rsx!` checks attributes against. Named one by one, so hypertext's own `rsx!` and
    // `component` do not come in beside ours.
    pub use self::from_hypertext::*;
    pub use sorta_next_macros::component;
    // The `Renderable` derive shares its name with the trait: they live in different namespaces.
    // `rsx!` finds our element list (hypertext's plus SVG) by the name `hypertext_elements`.
    pub use sorta_next_rsx::{Renderable, rsx, rsx_borrow};

    pub use crate::{Layout, Markup, Meta, MetaProperty, Page, SvgAttributes, elements as hypertext_elements};

    /// A glob, so that the named `Renderable` derive above wins over hypertext's own derive of
    /// that name, which would write `::hypertext` paths into a site.
    mod from_hypertext {
        pub use hypertext::{Raw, Renderable, RenderableExt as _, Rendered, validation::attributes::*};
    }
}

/// Every element `rsx!` accepts: hypertext's HTML elements, plus the common SVG ones.
pub mod elements {
    pub use hypertext::validation::hypertext_elements::*;

    hypertext::define_elements! {
        svg { viewBox xmlns width height preserveAspectRatio }
        g
        defs
        path { d }
        circle { cx cy r }
        ellipse { cx cy rx ry }
        rect { x y width height rx ry }
        line { x1 y1 x2 y2 }
        polyline { points }
        polygon { points }
    }
}

/// Presentation attributes shared by the SVG elements.
#[allow(non_upper_case_globals)]
pub trait SvgAttributes {
    const fill: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const fill_rule: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const clip_rule: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const stroke: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const stroke_width: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const stroke_linecap: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const stroke_linejoin: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const opacity: hypertext::validation::Attribute = hypertext::validation::Attribute;
    const transform: hypertext::validation::Attribute = hypertext::validation::Attribute;
}

impl SvgAttributes for elements::svg {}
impl SvgAttributes for elements::g {}
impl SvgAttributes for elements::path {}
impl SvgAttributes for elements::circle {}
impl SvgAttributes for elements::ellipse {}
impl SvgAttributes for elements::rect {}
impl SvgAttributes for elements::line {}
impl SvgAttributes for elements::polyline {}
impl SvgAttributes for elements::polygon {}

/// `<meta property="og:title" ...>`: the attribute Open Graph tags use, which HTML itself
/// does not define.
#[allow(non_upper_case_globals)]
pub trait MetaProperty {
    const property: hypertext::validation::Attribute = hypertext::validation::Attribute;
}

impl MetaProperty for elements::meta {}

#[doc(hidden)]
pub mod __private {
    use axum::Router;
    pub use hypertext;

    /// The response extension saying a [`Page`](crate::Page) went through the generated
    /// router (and so through its layouts). `sorta_next::testing` panics on a page without it.
    #[derive(Clone, Copy, Debug)]
    pub struct InApp;

    /// The generated `app::router()`, outside every layout: marks every page response with
    /// [`InApp`] and gives a 200 page its validator (`crate::validate`). Routes added to the
    /// result afterwards are outside it, and their pages are neither marked nor validated.
    pub fn app<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
        router.layer(axum::middleware::from_fn(crate::validate::app))
    }

    /// Wraps every [`Page`](crate::Page) the router returns in `layout`: what the generated router
    /// calls once per `layout.rs`, innermost first. `layout` is the file's `layout` function,
    /// behind a function the generated code writes so that it may return `impl Renderable`.
    pub fn with_layout<S>(router: Router<S>, layout: fn(&crate::Meta, &crate::Markup) -> crate::Layout) -> Router<S>
    where
        S: Clone + Send + Sync + 'static,
    {
        crate::with_layout(router, layout)
    }

    /// Makes what a `layout` function returned (anything renderable, or a [`Layout`](crate::Layout))
    /// the [`Layout`](crate::Layout) the router wants.
    pub fn layout(returned: impl Into<crate::Layout>) -> crate::Layout {
        returned.into()
    }

    /// An embedded file, as the generated `ASSETS` build it.
    pub const fn asset(
        path: &'static str,
        content_type: &'static str,
        identity: &'static [u8],
        br: &'static [u8],
        gzip: &'static [u8],
        etag: &'static str,
    ) -> crate::assets::Asset {
        crate::assets::Asset { path, content_type, identity, br, gzip, etag }
    }

    /// Type states of a component builder: whether a required prop has been given.
    pub struct Set;
    pub struct Unset;
}

/// Markup the framework has already rendered and checked: what a layout is handed as its
/// `children` (the page, inside the layouts below it) and as `meta.head`. A layout places it
/// with `(children)`, as it would any other value in `rsx!`; it is written out as it is, not
/// escaped again.
///
/// Only the framework makes one, so nothing a site holds as a `String` (a name from a form, a
/// header) can become markup by passing through a layout. To write HTML you trust yourself
/// (a Markdown renderer's output, a stored fragment) use `Raw::dangerously_create`, where a
/// reviewer can see it.
#[derive(Clone, Debug, Default)]
pub struct Markup(hypertext::Raw<String>);

impl Markup {
    fn append(&mut self, html: &str) {
        // XSS SAFETY: as in `new`.
        let mut all = std::mem::take(&mut self.0).into_inner();
        all.push_str(html);
        self.0 = hypertext::Raw::dangerously_create(all);
    }

    fn new(html: String) -> Self {
        // XSS SAFETY: the framework rendered it, from a `Renderable`, or from a page that did.
        Self(hypertext::Raw::dangerously_create(html))
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.0.as_str().is_empty()
    }
}

impl hypertext::Renderable for Markup {
    fn render_to(&self, buffer: &mut hypertext::Buffer) {
        self.0.render_to(buffer);
    }
}

/// What a page tells the layouts above it.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Meta {
    pub title: String,
    pub description: Option<String>,
    pub noindex: bool,
    /// The response's status, from [`Page::status`]: a layout can tell a 404 by it.
    pub status: StatusCode,
    /// The request's path, such as `/privacy`. For canonical URLs and marking the current link.
    pub path: String,
    /// Markup for inside `<head>`, from [`Page::head`] and from any [`Layout::head`] below the
    /// layout reading it. Empty if none. The root layout places it with `(meta.head)`.
    pub head: Markup,
    /// Typed values from [`Page::with`], read with [`Meta::get`] and [`Meta::require`].
    data: axum::http::Extensions,
}

impl Meta {
    /// The value of type `T` the page gave with [`Page::with`], if any.
    ///
    /// ```ignore
    /// let image = meta.get::<OgImage>().map_or(DEFAULT_OG_IMAGE, |image| image.0);
    /// ```
    pub fn get<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.data.get::<T>()
    }

    /// The value of type `T` the page gave with [`Page::with`], for a value every page under
    /// this layout must give: the layout cannot render without it, and has no sensible
    /// default.
    ///
    /// ```ignore
    /// let shell = meta.require::<Shell>();
    /// ```
    ///
    /// Panics if the page did not give one, naming the type and the request's path, so any
    /// test that fetches the page fails. Use [`Meta::get`] for a value with a site default.
    #[track_caller]
    pub fn require<T: Send + Sync + 'static>(&self) -> &T {
        match self.data.get::<T>() {
            Some(value) => value,
            None => panic!(
                "the page at {} gave no `{}`, which its layout requires (meta.require::<{}>()). Add \
                 `.with(...)` with a `{}` to the `Page` that page returns.",
                if self.path.is_empty() { "(a path outside a request)" } else { &self.path },
                std::any::type_name::<T>(),
                short_type_name::<T>(),
                short_type_name::<T>(),
            ),
        }
    }
}

/// `T`'s name without its module path or generics: `Shell` for `my_site::components::Shell`.
fn short_type_name<T>() -> &'static str {
    let name = std::any::type_name::<T>();
    let base = &name[..name.find('<').unwrap_or(name.len())];
    base.rsplit("::").next().unwrap_or(base)
}

/// A rendered page: its HTML, plus what the layouts need to know about it.
pub struct Page {
    /// Boxed so a `Page` stays small: handlers return `Result<Redirect, Page>`.
    meta: Box<Meta>,
    status: StatusCode,
    /// From [`Page::header`]; boxed and absent until used, to keep `Page` small.
    headers: Option<Box<HeaderMap>>,
    body: String,
    prerender: bool,
}

/// The response extension on a response whose body was compressed ahead of time (an
/// exported page, an embedded asset), or that must not be compressed: the
/// [`compression`] layer leaves it alone.
#[derive(Clone, Copy, Debug)]
pub struct Precompressed;

/// The response extension [`Page::prerender`] sets: "this page is the same for every
/// request, so it may be exported to a file at build time". `sorta_next::export` writes only
/// responses that carry it. It survives the layouts, and it changes nothing about the
/// response itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prerender;

impl Page {
    /// `body` is the page's content: an `rsx!` block, a component's `impl Renderable`, or
    /// anything else renderable. Text is escaped, as in `rsx!`; HTML you trust is
    /// `Raw::dangerously_create(html)`.
    pub fn new(title: impl Into<String>, body: impl hypertext::Renderable) -> Self {
        Self {
            meta: Box::new(Meta {
                title: title.into(),
                description: None,
                noindex: false,
                status: StatusCode::OK,
                path: String::new(),
                head: Markup::default(),
                data: axum::http::Extensions::new(),
            }),
            status: StatusCode::OK,
            headers: None,
            body: body.render().into_inner(),
            prerender: false,
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.meta.description = Some(description.into());
        self
    }

    /// Adds to the document's `<head>`: this page's own scripts, stylesheets or link tags.
    /// The root layout decides where it goes, by emitting `meta.head`.
    pub fn head(mut self, head: impl hypertext::Renderable) -> Self {
        self.meta.head.append(&head.render().into_inner());
        self
    }

    /// Declare external scripts for an opt-in root layout to place with
    /// [`scripts::render`]. Repeated calls append in declaration order.
    pub fn scripts(mut self, scripts: impl IntoIterator<Item = scripts::Script>) -> Self {
        self.meta.data.get_or_insert_default::<scripts::Declarations>().0.extend(scripts);
        self
    }

    /// Hands the layouts a typed value, which they read with `meta.get::<T>()`. One value per
    /// type: a later `with` of the same type replaces the earlier one. Use a type of your own
    /// (`struct OgImage(&'static str)`), not a bare `String`, so two values cannot clash.
    pub fn with<T: Clone + Send + Sync + 'static>(mut self, value: T) -> Self {
        self.meta.data.insert(value);
        self
    }

    pub fn noindex(mut self) -> Self {
        self.meta.noindex = true;
        self
    }

    pub fn status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self.meta.status = status;
        self
    }

    /// Adds a header to the response, kept through the layouts. Repeatable: a second call
    /// with the same name adds a second header, it does not replace the first.
    ///
    /// ```ignore
    /// // A page that reads the session: no shared cache may keep it, and no browser either.
    /// Page::new("Saved searches", body).header(header::CACHE_CONTROL, "private, no-store")
    /// // A page that may be shown but not indexed or followed.
    /// Page::new("Results", body).header("x-robots-tag", "noindex, nofollow")
    /// ```
    ///
    /// A layout cannot remove it. An `etag` set here is kept, and the router gives the page
    /// no validator of its own.
    ///
    /// Panics if `name` or `value` is not valid in a header, as an invalid route path does:
    /// it is a mistake in the code, not in the request.
    #[track_caller]
    pub fn header<K, V>(mut self, name: K, value: V) -> Self
    where
        K: TryInto<HeaderName>,
        K::Error: std::fmt::Debug,
        V: TryInto<HeaderValue>,
        V::Error: std::fmt::Debug,
    {
        let name = name.try_into().unwrap_or_else(|error| panic!("Page::header: not a header name: {error:?}"));
        let value =
            value.try_into().unwrap_or_else(|error| panic!("Page::header: not a valid value for `{name}`: {error:?}"));
        self.headers.get_or_insert_default().append(name, value);
        self
    }

    /// Declares that this page is the same for every request, so `<site> export <dir>` may
    /// render it once at build time and the server may answer it from the file.
    ///
    /// The response must be fixed for each exported URL, independent of visitor, state,
    /// clock and query. Supply concrete paths for parameterized pages at export time.
    /// Files do not retain custom headers. Apply shared policy outside file serving.
    pub fn prerender(mut self) -> Self {
        self.prerender = true;
        self
    }
}

impl IntoResponse for Page {
    fn into_response(self) -> Response {
        let mut response = (self.status, Html(self.body)).into_response();
        if let Some(headers) = self.headers {
            // The page's own headers win over the defaults (a `content-type` of its own, say).
            for name in headers.keys() {
                response.headers_mut().remove(name);
            }
            for (name, value) in headers.iter() {
                response.headers_mut().append(name, value.clone());
            }
        }
        response.extensions_mut().insert(*self.meta);
        if self.prerender {
            response.extensions_mut().insert(Prerender);
        }
        response
    }
}

/// What a `layout.rs` returns when it also has something for the document's `<head>`; a layout
/// with nothing to add may return its markup as it is (`impl Renderable`):
///
/// ```ignore
/// pub fn layout(meta: &Meta, children: &Markup) -> Layout {
///     Layout::new(rsx! { <article>(children)</article> })
///         .head(rsx! { <link rel="stylesheet" href="/docs.css"> })
/// }
/// ```
///
/// The head markup is appended to `meta.head`, after the page's own, for the layouts above.
pub struct Layout {
    html: String,
    head: String,
    scripts: Vec<scripts::Script>,
}

impl Layout {
    /// A layout's markup: an `rsx!` block, or anything else renderable.
    pub fn new(html: impl hypertext::Renderable) -> Self {
        Self { html: html.render().into_inner(), head: String::new(), scripts: Vec::new() }
    }

    /// Adds to the document's `<head>`. Has no effect in the root layout, which writes the
    /// `<head>` itself.
    pub fn head(mut self, head: impl hypertext::Renderable) -> Self {
        self.head.push_str(&head.render().into_inner());
        self
    }

    /// Declare external scripts for the root layout, like [`Page::scripts`].
    /// The root layout passes its own declarations directly to [`scripts::render`].
    pub fn scripts(mut self, scripts: impl IntoIterator<Item = scripts::Script>) -> Self {
        self.scripts.extend(scripts);
        self
    }
}

impl<R: hypertext::Renderable> From<R> for Layout {
    fn from(html: R) -> Self {
        Self::new(html)
    }
}

/// Wraps every [`Page`] the router returns in `layout`, the `layout` function of a
/// `layout.rs`. Responses that are not pages (redirects, JSON, files) pass through untouched.
/// The generated router calls this once per `layout.rs`, innermost first.
pub(crate) fn with_layout<S>(router: Router<S>, layout: fn(&Meta, &Markup) -> Layout) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.layer(axum::middleware::from_fn(move |request: Request, next: Next| async move {
        let path = request.uri().path().to_owned();
        wrap(layout, path, next.run(request).await).await
    }))
}

async fn wrap(layout: fn(&Meta, &Markup) -> Layout, path: String, response: Response) -> Response {
    let (mut parts, body) = response.into_parts();
    let Some(meta) = parts.extensions.get_mut::<Meta>() else {
        return Response::from_parts(parts, body);
    };
    meta.path = path;
    meta.status = parts.status;
    let Ok(bytes) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let children = Markup::new(String::from_utf8_lossy(&bytes).into_owned());
    let Layout { html, head, scripts } = layout(meta, &children);
    if !head.is_empty() {
        // Hand the addition up to the layouts that wrap this one.
        meta.head.append(&head);
    }
    if !scripts.is_empty() {
        meta.data.get_or_insert_default::<scripts::Declarations>().0.extend(scripts);
    }
    parts.extensions.insert(__private::InApp);
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(html))
}
