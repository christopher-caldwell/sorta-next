//! Opt-in external scripts collected before the root layout renders.

use std::{borrow::Cow, fmt};

use axum::http::Uri;

use crate::prelude::*;

/// Where the root layout should emit a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Head,
    Body,
}

/// Classic JavaScript or an ES module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Classic,
    Module,
}

/// The browser's scheduling attributes. Modules defer by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loading {
    Default,
    Defer,
    Async,
}

/// An external script keyed by its exact declared URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub src: Cow<'static, str>,
    pub placement: Placement,
    pub kind: Kind,
    pub loading: Loading,
}

impl Script {
    pub const fn new(src: &'static str, placement: Placement, kind: Kind, loading: Loading) -> Self {
        Self { src: Cow::Borrowed(src), placement, kind, loading }
    }
}

/// Markup for the root layout to place explicitly.
pub struct Scripts {
    pub head: Markup,
    pub body: Markup,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Declarations(pub(crate) Vec<Script>);

/// Combine the root layout's declarations with the page's and then the nested layouts',
/// innermost first. Keep the first occurrence of an identical declaration. Validate the
/// entire document before returning either placement.
pub fn render<'a>(meta: &'a Meta, root: &'a [Script]) -> Result<Scripts, Error<'a>> {
    let nested = meta.get::<Declarations>().into_iter().flat_map(|scripts| &scripts.0);
    let mut unique: Vec<&Script> = Vec::new();
    for script in root.iter().chain(nested) {
        if let Some(&first) = unique.iter().find(|earlier| earlier.src == script.src) {
            if first != script {
                return Err(Error::Conflict { first, second: script });
            }
            continue;
        }
        if !external_url(&script.src) {
            return Err(Error::InvalidUrl(&script.src));
        }
        if (script.kind, script.loading) == (Kind::Module, Loading::Defer) {
            return Err(Error::ModuleDefer(&script.src));
        }
        unique.push(script);
    }

    Ok(Scripts { head: render_at(&unique, Placement::Head), body: render_at(&unique, Placement::Body) })
}

fn render_at(scripts: &[&Script], placement: Placement) -> Markup {
    let html = rsx! {
        @for script in scripts.iter().filter(|script| script.placement == placement) {
            <script type=[(script.kind == Kind::Module).then_some("module")]
                defer[script.loading == Loading::Defer] async[script.loading == Loading::Async]
                src=(script.src.as_ref())></script>
        }
    };
    Markup::new(html.render().into_inner())
}

fn external_url(src: &str) -> bool {
    if src.contains('\\') || src.bytes().any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control()) {
        return false;
    }
    let Ok(uri) = src.parse::<Uri>() else { return false };
    (src.starts_with('/') && !src.starts_with("//"))
        || (matches!(uri.scheme_str(), Some("http" | "https"))
            && uri
                .authority()
                .is_some_and(|authority| !authority.host().is_empty() && !authority.as_str().contains('@')))
}

/// An invalid declaration or two incompatible uses of the same script.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error<'a> {
    InvalidUrl(&'a str),
    ModuleDefer(&'a str),
    Conflict { first: &'a Script, second: &'a Script },
}

impl fmt::Display for Error<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(src) => write!(f, "expected a root-relative or HTTP(S) script URL, got {src:?}"),
            Self::ModuleDefer(src) => write!(f, "module script {src:?} already defers by default"),
            Self::Conflict { first, second } => write!(
                f,
                "conflicting script declarations for {:?}: {:?}/{:?}/{:?} vs {:?}/{:?}/{:?}",
                first.src, first.placement, first.kind, first.loading, second.placement, second.kind, second.loading
            ),
        }
    }
}

impl std::error::Error for Error<'_> {}

#[cfg(test)]
mod tests {
    use super::*;
    use Placement::{Body, Head};

    const SHARED: Script = Script::new("/shared.js", Head, Kind::Module, Loading::Default);
    const PAGE: Script = Script::new("/page.js?a=1&b=2", Head, Kind::Module, Loading::Async);
    const INNER: Script = Script::new("/inner.js", Body, Kind::Classic, Loading::Defer);
    const OUTER: Script = Script::new("/outer.js", Body, Kind::Classic, Loading::Default);

    #[tokio::test]
    async fn page_and_nested_layouts_join_in_the_root_without_changing_raw_head() {
        use axum::{Router, routing::get};

        fn root(meta: &Meta, content: &Markup) -> Layout {
            let scripts = render(meta, &[SHARED]).unwrap();
            Layout::new(rsx! {
                <html><head>(&meta.head)(scripts.head)</head>
                    <body>(content)(scripts.body)</body></html>
            })
        }

        let router = Router::new().route(
            "/",
            get(|| async {
                Page::new("Example", rsx! { <main>"Content"</main> })
                    .scripts([SHARED, PAGE])
                    .scripts([PAGE])
                    .head(rsx! { <link rel="modulepreload" href="/shared.js"> })
            }),
        );
        let router = crate::with_layout(router, |_, content| Layout::new(content).scripts([SHARED, INNER]));
        let router = crate::with_layout(router, |_, content| {
            Layout::new(content).head(rsx! { <meta name="app" content="marker"> }).scripts([INNER, OUTER])
        });
        let router = crate::with_layout(router, root);
        let html = crate::testing::get(&router, "/").await.text();
        assert_eq!(
            html,
            concat!(
                r#"<html><head><link rel="modulepreload" href="/shared.js"><meta name="app" content="marker">"#,
                r#"<script type="module" src="/shared.js"></script>"#,
                r#"<script type="module" async src="/page.js?a=1&amp;b=2"></script>"#,
                r#"</head><body><main>Content</main><script defer src="/inner.js"></script>"#,
                r#"<script src="/outer.js"></script></body></html>"#,
            )
        );
    }

    #[test]
    fn empty_and_route_only_declarations_have_separate_placements() {
        let page = Page::new("Empty", "");
        let empty = render(&page.meta, &[]).unwrap();
        assert!(empty.head.render().into_inner().is_empty());
        assert!(empty.body.render().into_inner().is_empty());

        let classic = Script {
            src: String::from("https://scripts.example/library.js").into(),
            placement: Body,
            kind: Kind::Classic,
            loading: Loading::Async,
        };
        let page = page.scripts([classic]);
        let scripts = render(&page.meta, &[]).unwrap();
        assert!(scripts.head.render().into_inner().is_empty());
        assert_eq!(
            scripts.body.render().into_inner(),
            r#"<script async src="https://scripts.example/library.js"></script>"#
        );
    }

    #[test]
    fn rejects_conflicts_across_placements_kinds_and_loading() {
        let first = Script::new("/same.js", Head, Kind::Classic, Loading::Defer);
        let page = Page::new("Conflict", "").scripts([first.clone()]);
        for other in [
            Script { placement: Body, ..first.clone() },
            Script { kind: Kind::Module, loading: Loading::Default, ..first.clone() },
            Script { loading: Loading::Async, ..first.clone() },
        ] {
            let roots = [other];
            assert!(matches!(
                render(&page.meta, &roots),
                Err(Error::Conflict { first, second }) if first == &roots[0] && second.src == "/same.js"
            ));
        }
    }

    #[test]
    fn keeps_exact_url_variants_and_rejects_inline_urls_or_module_defer() {
        let page = Page::new("URLs", "").scripts([
            Script::new("/same.js?v=1", Head, Kind::Classic, Loading::Default),
            Script::new("/same.js?v=2", Head, Kind::Classic, Loading::Default),
        ]);
        let html = render(&page.meta, &[]).unwrap().head.render().into_inner();
        assert_eq!(html, r#"<script src="/same.js?v=1"></script><script src="/same.js?v=2"></script>"#);
        for src in [
            "",
            "data:text/javascript,alert(1)",
            "JaVaScRiPt:alert(1)",
            "java\tscript:alert(1)",
            "//other.example/script.js",
            "/\\other.example/script.js",
        ] {
            let roots = [Script::new(src, Body, Kind::Classic, Loading::Default)];
            assert!(matches!(render(&page.meta, &roots), Err(Error::InvalidUrl(url)) if url == src));
        }
        let roots = [Script::new("/module.js", Head, Kind::Module, Loading::Defer)];
        assert!(matches!(render(&page.meta, &roots), Err(Error::ModuleDefer("/module.js"))));
    }
}
