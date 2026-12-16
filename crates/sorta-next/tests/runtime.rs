//! The runtime against small hand-built routers: how `with_layout` wraps a `Page`, and what
//! it leaves alone.

mod support;

use axum::{
    Router,
    body::{Body, HttpBody as _},
    http::{HeaderValue, Request, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use sorta_next::{Layout, Markup, Meta, Page, testing};
use support::{doc, html, raw};
use tower::ServiceExt as _;

fn outer(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<outer title={:?} path={:?}>{}</outer>", meta.title, meta.path, html(children)))
}

fn inner(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<inner head={:?}>{}</inner>", html(&meta.head), html(children)))
}

async fn hello() -> Page {
    Page::new("Hello", raw("<p>hi</p>"))
}

#[tokio::test]
async fn page_is_wrapped_by_one_layout() {
    let router = sorta_next::__private::with_layout(Router::new().route("/", get(hello)), outer);
    let page = testing::get(&router, "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.body, r#"<outer title="Hello" path="/"><p>hi</p></outer>"#);
}

#[tokio::test]
async fn nested_layouts_wrap_innermost_first() {
    let router = Router::new().route("/", get(hello));
    let router = sorta_next::__private::with_layout(router, inner);
    let router = sorta_next::__private::with_layout(router, outer);
    let page = testing::get(&router, "/").await;
    assert_eq!(page.body, r#"<outer title="Hello" path="/"><inner head=""><p>hi</p></inner></outer>"#);
}

#[tokio::test]
async fn meta_path_is_the_request_path() {
    let router = Router::new().route("/blog/{slug}", get(hello));
    let router = sorta_next::__private::with_layout(router, |meta: &Meta, _: &Markup| doc(meta.path.clone()));
    assert_eq!(testing::get(&router, "/blog/first-post").await.body, "/blog/first-post");
    // The query string is not part of the path.
    let page = testing::get(&router, "/blog/x?y=1").await;
    assert_eq!(page.body, "/blog/x");
    assert_eq!(page.extensions.get::<Meta>().unwrap().path, "/blog/x");
}

#[tokio::test]
async fn head_reaches_the_layout_and_calls_append() {
    async fn with_head() -> Page {
        Page::new("Head", raw("body")).head(raw(r#"<script src="/a.js"></script>"#)).head(raw("<link rel=\"x\">"))
    }
    let router = sorta_next::__private::with_layout(Router::new().route("/", get(with_head)), inner);
    assert_eq!(
        testing::get(&router, "/").await.body,
        r#"<inner head="<script src=\"/a.js\"></script><link rel=\"x\">">body</inner>"#
    );
}

#[tokio::test]
async fn status_survives_the_layout() {
    async fn gone() -> Page {
        Page::new("Gone", raw("gone")).status(StatusCode::GONE)
    }
    let router = sorta_next::__private::with_layout(
        sorta_next::__private::with_layout(Router::new().route("/", get(gone)), inner),
        outer,
    );
    let page = testing::get(&router, "/").await;
    assert_eq!(page.status, StatusCode::GONE);
    assert!(page.text().starts_with("<outer"));
}

#[tokio::test]
async fn other_responses_pass_through_untouched() {
    async fn text() -> Response {
        let mut response = "plain, not a page".into_response();
        response.headers_mut().insert("x-custom", HeaderValue::from_static("kept"));
        response
    }
    let bare = Router::new().route("/to", get(|| async { Redirect::to("/elsewhere") })).route("/text", get(text));
    let wrapped = sorta_next::__private::with_layout(sorta_next::__private::with_layout(bare.clone(), inner), outer);

    for path in ["/to", "/text"] {
        let expected = testing::get(&bare, path).await;
        let actual = testing::get(&wrapped, path).await;
        assert_eq!(actual.status, expected.status, "{path}");
        assert_eq!(actual.headers, expected.headers, "{path}");
        assert_eq!(actual.body, expected.body, "{path}");
    }
    let redirect = testing::get(&wrapped, "/to").await;
    assert_eq!(redirect.status, StatusCode::SEE_OTHER);
    assert_eq!(redirect.headers[header::LOCATION], "/elsewhere");
    let text = testing::get(&wrapped, "/text").await;
    assert_eq!(text.body, "plain, not a page");
    assert_eq!(text.headers["x-custom"], "kept");
}

#[tokio::test]
async fn fallback_page_is_wrapped() {
    async fn missing() -> Page {
        Page::new("Not found", raw("<p>missing</p>")).status(StatusCode::NOT_FOUND)
    }
    let router = sorta_next::__private::with_layout(Router::new().route("/", get(hello)).fallback(missing), outer);
    let page = testing::get(&router, "/nowhere").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert_eq!(page.body, r#"<outer title="Not found" path="/nowhere"><p>missing</p></outer>"#);
}

#[tokio::test]
async fn content_length_matches_the_wrapped_body() {
    // A page response that already carries the length of the unwrapped body.
    async fn sized() -> Response {
        let mut response = Page::new("Sized", raw("<p>short</p>")).into_response();
        response.headers_mut().insert(header::CONTENT_LENGTH, HeaderValue::from(12));
        response
    }
    let router =
        sorta_next::__private::with_layout(Router::new().route("/", get(sized)).route("/page", get(hello)), outer);

    for path in ["/", "/page"] {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let declared = response.headers().get(header::CONTENT_LENGTH).cloned();
        // What hyper would send as Content-Length when the header is absent.
        let hinted = response.body().size_hint().exact();
        let body = testing::get(&router, path).await.body;
        if let Some(declared) = declared {
            assert_eq!(declared.to_str().unwrap(), body.len().to_string(), "{path}");
        }
        assert_eq!(hinted, Some(body.len() as u64), "{path}");
        assert!(body.starts_with(b"<outer"), "{path}");
    }
}

fn inner_with_head(_meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<inner>{}</inner>", html(children))).head(raw("<link rel=x>"))
}

fn outer_with_head(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<head>{}</head>{}", html(&meta.head), html(children)))
}

async fn hello_with_head() -> Page {
    Page::new("Hello", raw("<p>hi</p>")).head(raw("<script></script>"))
}

#[tokio::test]
async fn nested_layout_adds_to_head_after_the_page() {
    let router = Router::new().route("/", get(hello_with_head));
    let router = sorta_next::__private::with_layout(router, inner_with_head);
    let router = sorta_next::__private::with_layout(router, outer_with_head);
    let page = testing::get(&router, "/").await;
    assert_eq!(page.body, "<head><script></script><link rel=x></head><inner><p>hi</p></inner>");
}

/// Handlers return `Result<Redirect, Page>`; clippy's `result_large_err` fires above 128 bytes.
#[test]
fn page_is_small() {
    assert!(std::mem::size_of::<Page>() <= 64, "{}", std::mem::size_of::<Page>());
}

// --- Page::with, meta.get, meta.status ---

#[derive(Clone)]
struct OgImage(&'static str);

#[derive(Clone)]
struct Section(&'static str);

fn og_layout(meta: &Meta, children: &Markup) -> Layout {
    let image = meta.get::<OgImage>().map_or("/og/default.png", |image| image.0);
    let section = meta.get::<Section>().map_or("-", |section| section.0);
    doc(format!("<og {image} {section} {}>{}</og>", meta.status.as_u16(), html(children)))
}

#[tokio::test]
async fn layouts_read_typed_values_from_the_page_and_its_status() {
    async fn with_image() -> Page {
        Page::new("A", raw("a")).with(OgImage("/og/first.png")).with(Section("docs")).with(OgImage("/og/a.png"))
    }
    async fn plain() -> Page {
        Page::new("B", raw("b"))
    }
    async fn missing() -> Page {
        Page::new("Not found", raw("gone")).status(StatusCode::NOT_FOUND)
    }
    let router = Router::new().route("/a", get(with_image)).route("/b", get(plain)).route("/missing", get(missing));
    let router = sorta_next::__private::with_layout(router, og_layout);
    assert_eq!(testing::get(&router, "/a").await.body, "<og /og/a.png docs 200>a</og>", "the later value wins");
    assert_eq!(testing::get(&router, "/b").await.body, "<og /og/default.png - 200>b</og>");
    assert_eq!(testing::get(&router, "/missing").await.body, "<og /og/default.png - 404>gone</og>");
}

#[tokio::test]
async fn typed_values_reach_every_layout() {
    let router = Router::new().route("/", get(|| async { Page::new("A", raw("a")).with(OgImage("/og/a.png")) }));
    let router = sorta_next::__private::with_layout(router, |meta: &Meta, children: &Markup| {
        doc(format!("[{}]{}", meta.get::<OgImage>().unwrap().0, html(children))).head(raw("<x>"))
    });
    let router = sorta_next::__private::with_layout(router, og_layout);
    assert_eq!(testing::get(&router, "/").await.body, "<og /og/a.png - 200>[/og/a.png]a</og>");
}

// --- A page that escapes the layouts fails in tests ---

#[tokio::test]
#[should_panic(expected = "GET /file answered with a `Page` that no layout wrapped")]
async fn page_from_a_route_outside_the_app_panics_in_tests() {
    // What a generated `app::router()` is, plus a route added after it in main.rs.
    let app =
        sorta_next::__private::app(sorta_next::__private::with_layout(Router::new().route("/", get(hello)), outer));
    let router = app.route("/file", get(hello));
    testing::get(&router, "/file").await;
}

#[tokio::test]
async fn pages_inside_the_app_and_non_pages_outside_it_are_fine() {
    let app =
        sorta_next::__private::app(sorta_next::__private::with_layout(Router::new().route("/", get(hello)), outer));
    let router = app.route("/robots.txt", get(|| async { "User-agent: *" }));
    assert!(testing::get(&router, "/").await.text().starts_with("<outer"));
    assert_eq!(testing::get(&router, "/robots.txt").await.body, "User-agent: *");
}

#[tokio::test]
async fn a_site_with_no_layout_at_all_does_not_trip_the_check() {
    // The generated router of a site with no layout.rs: pages are deliberately bare.
    let router = sorta_next::__private::app(Router::new().route("/", get(hello)));
    assert_eq!(testing::get(&router, "/").await.body, "<p>hi</p>");
}

// --- meta.require ---

#[derive(Clone)]
struct Shell {
    stylesheet: &'static str,
}

fn shell_layout(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<link href={:?}>{}", meta.require::<Shell>().stylesheet, html(children)))
}

#[tokio::test]
async fn require_returns_the_value_the_page_gave() {
    let router = sorta_next::__private::with_layout(
        Router::new()
            .route("/", get(|| async { Page::new("x", raw("<p>x</p>")).with(Shell { stylesheet: "/a.css" }) })),
        shell_layout,
    );
    assert_eq!(testing::get(&router, "/").await.body, r#"<link href="/a.css"><p>x</p>"#);
}

#[tokio::test]
async fn require_panics_naming_the_type_the_path_and_the_fix() {
    let router = sorta_next::__private::with_layout(
        Router::new().route("/listings/{id}", get(|| async { Page::new("x", raw("x")) })),
        shell_layout,
    );
    let fetch = tokio::spawn(async move { testing::get(&router, "/listings/7").await });
    let message = *fetch.await.unwrap_err().into_panic().downcast::<String>().unwrap();
    assert!(message.contains("/listings/7"), "{message}");
    assert!(message.contains("runtime::Shell"), "the full type name: {message}");
    assert!(message.contains("Add `.with(...)` with a `Shell`"), "{message}");
}

/// How the generated router applies a folder's `middleware.rs`: on the folder's routes, then
/// the folder's layout around it. A `Page` the middleware answers with is laid out too.
#[tokio::test]
async fn a_page_from_folder_middleware_is_wrapped_in_the_folder_layout() {
    use axum::{extract::Request, middleware::Next};
    async fn limit(request: Request, next: Next) -> Response {
        if request.headers().contains_key("x-over-limit") {
            return Page::new("Slow down", raw("<p>wait</p>")).status(StatusCode::TOO_MANY_REQUESTS).into_response();
        }
        next.run(request).await
    }
    let folder = Router::new().route("/", get(hello)).route_layer(axum::middleware::from_fn(limit));
    let router = sorta_next::__private::app(sorta_next::__private::with_layout(folder, outer));

    let request = Request::get("/").header("x-over-limit", "1").body(Body::empty()).unwrap();
    let limited = testing::send(&router, request).await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.body, r#"<outer title="Slow down" path="/"><p>wait</p></outer>"#);
    assert_eq!(testing::get(&router, "/").await.body, r#"<outer title="Hello" path="/"><p>hi</p></outer>"#);
}
