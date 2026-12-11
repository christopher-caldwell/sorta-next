//! The validator the generated router gives every 200 answer, the public `validators()` layer
//! for routes outside `src/app`, `Page::header`, and `sorta_next::fetch`, against small
//! routers built the way `app::router()` is.

mod support;

use axum::{
    Router,
    body::Body,
    http::{HeaderValue, Method, Request, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use sorta_next::{Layout, Markup, Meta, Page, testing};
use support::{doc, html, raw};

fn layout(meta: &Meta, children: &Markup) -> Layout {
    doc(format!("<html><title>{}</title><main>{}</main></html>", meta.title, html(children)))
}

/// What the generated `app::router()` is: the routes, their layouts, then the app layer.
fn app(router: Router) -> Router {
    sorta_next::__private::app(sorta_next::__private::with_layout(router, layout))
}

fn site() -> Router {
    app(Router::new()
        .route("/", get(|| async { Page::new("Home", raw("<p>hi</p>")) }))
        .route(
            "/private",
            get(|| async {
                Page::new("Saved", raw("<p>yours</p>")).header(header::CACHE_CONTROL, "private, no-cache")
            }),
        )
        .route(
            "/unkept",
            get(|| async {
                Page::new("Account", raw("<p>now</p>")).header(header::CACHE_CONTROL, "private, no-store")
            }),
        )
        .route("/missing", get(|| async { Page::new("Missing", raw("<p>no</p>")).status(StatusCode::NOT_FOUND) }))
        .route("/tagged", get(|| async { Page::new("Tagged", raw("<p>t</p>")).header(header::ETAG, "\"mine\"") }))
        .route("/text", get(|| async { "not a page" }))
        .route(
            "/form",
            get(|| async { Page::new("Form", raw("<p>f</p>")) }).post(|| async { Page::new("Form", raw("<p>f</p>")) }),
        ))
}

fn request(method: Method, path: &str, if_none_match: Option<&HeaderValue>) -> Request<Body> {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(tag) = if_none_match {
        request = request.header(header::IF_NONE_MATCH, tag);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn a_page_gets_a_weak_etag_of_the_finished_html() {
    let page = testing::get(&site(), "/").await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.body, "<html><title>Home</title><main><p>hi</p></main></html>", "the layout's output");
    let tag = page.headers[header::ETAG].to_str().unwrap();
    assert!(tag.starts_with("W/\"") && tag.len() == 20, "{tag}");
    assert_eq!(page.headers[header::CONTENT_LENGTH], page.body.len().to_string());
    // The tag is of the whole document: change the layout, not the page, and it changes.
    let other = sorta_next::__private::app(sorta_next::__private::with_layout(
        Router::new().route("/", get(|| async { Page::new("Home", raw("<p>hi</p>")) })),
        |_: &Meta, children: &Markup| doc(format!("<body>{}</body>", html(children))),
    ));
    assert_ne!(testing::get(&other, "/").await.headers[header::ETAG], page.headers[header::ETAG]);
}

#[tokio::test]
async fn a_matching_get_or_head_gets_304_with_the_tag_and_no_body() {
    let router = site();
    let first = testing::get(&router, "/private").await;
    let tag = first.headers[header::ETAG].clone();
    for method in [Method::GET, Method::HEAD] {
        let again = testing::send(&router, request(method.clone(), "/private", Some(&tag))).await;
        assert_eq!(again.status, StatusCode::NOT_MODIFIED, "{method}");
        assert_eq!(again.headers[header::ETAG], tag);
        assert_eq!(again.body, "");
        assert!(!again.headers.contains_key(header::CONTENT_TYPE));
        // The page's own policy goes with the 304.
        assert_eq!(again.headers[header::CACHE_CONTROL], "private, no-cache");
    }
    // HEAD without a tag: the same tag as GET, no body.
    let head = testing::send(&router, request(Method::HEAD, "/private", None)).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.headers[header::ETAG], tag);
    // A stale tag gets the page.
    let stale = HeaderValue::from_static("W/\"0000000000000000\"");
    assert_eq!(testing::send(&router, request(Method::GET, "/private", Some(&stale))).await.status, StatusCode::OK);
}

#[tokio::test]
async fn only_200_pages_without_an_etag_of_their_own_are_validated() {
    let router = site();
    let missing = testing::get(&router, "/missing").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert!(!missing.headers.contains_key(header::ETAG));

    let star = HeaderValue::from_static("*");
    let tagged = testing::send(&router, request(Method::GET, "/tagged", Some(&star))).await;
    assert_eq!(tagged.status, StatusCode::OK, "a page's own ETag is left to the page");
    assert_eq!(tagged.headers[header::ETAG], "\"mine\"");

    // A response that is not a page (text, a file, JSON) from a route under `src/app` gets one too.
    let text = testing::get(&router, "/text").await;
    assert!(text.headers[header::ETAG].to_str().unwrap().starts_with("W/\""), "not a page, still validated");
    let tag = text.headers[header::ETAG].clone();
    assert_eq!(
        testing::send(&router, request(Method::GET, "/text", Some(&tag))).await.status,
        StatusCode::NOT_MODIFIED
    );

    // A POST is never answered 304, whatever it sends.
    let posted = testing::send(&router, request(Method::POST, "/form", Some(&star))).await;
    assert_eq!(posted.status, StatusCode::OK);
}

#[tokio::test]
async fn a_no_store_page_gets_no_etag_and_no_304() {
    let router = site();
    let page = testing::get(&router, "/unkept").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(!page.headers.contains_key(header::ETAG), "nothing may keep it, so nothing to revalidate");
    assert_eq!(page.headers[header::CACHE_CONTROL], "private, no-store");
    let star = HeaderValue::from_static("*");
    let again = testing::send(&router, request(Method::GET, "/unkept", Some(&star))).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body, page.body);
}

#[tokio::test]
async fn page_headers_repeat_override_defaults_and_survive_layouts() {
    let router = app(Router::new().route(
        "/",
        get(|| async {
            Page::new("Feed", raw("<p>x</p>"))
                .header("x-robots-tag", "noindex")
                .header("x-robots-tag", "nofollow")
                .header(header::CONTENT_TYPE, "application/xhtml+xml")
        }),
    ));
    let page = testing::get(&router, "/").await;
    let robots: Vec<_> = page.headers.get_all("x-robots-tag").iter().collect();
    assert_eq!(robots, ["noindex", "nofollow"]);
    assert_eq!(page.headers.get_all(header::CONTENT_TYPE).iter().collect::<Vec<_>>(), ["application/xhtml+xml"]);
    assert!(page.text().starts_with("<html>"), "wrapped");
}

#[test]
#[should_panic(expected = "Page::header: not a valid value for `x-note`")]
fn an_invalid_header_value_panics_naming_the_header() {
    let _ = Page::new("x", raw("")).header("x-note", "line\nbreak");
}

#[tokio::test]
async fn fetch_returns_the_whole_document_as_bytes() {
    let fetched = sorta_next::fetch(&site(), "/").await;
    assert_eq!(fetched.status, StatusCode::OK);
    assert_eq!(&fetched.body[..], b"<html><title>Home</title><main><p>hi</p></main></html>");
    assert_eq!(fetched.extensions.get::<Meta>().unwrap().title, "Home");
    assert!(fetched.headers.contains_key(header::ETAG));
    // A page that escaped the layouts is returned as it is: the panic is the tests' alone.
    let outside = Router::new().route("/", get(|| async { Page::new("Bare", raw("<p>bare</p>")).into_response() }));
    assert_eq!(&sorta_next::fetch(&outside, "/").await.body[..], b"<p>bare</p>");
}

mod layer {
    //! `sorta_next::validators()` on routes a site adds itself.
    use axum::{body::Bytes, response::Response};
    use futures_util::stream;
    use sorta_next::testing::send;

    use super::*;

    fn routes() -> Router {
        Router::new()
            .route("/robots.txt", get(|| async { "User-agent: *\n" }))
            .route("/moved", get(|| async { axum::response::Redirect::permanent("/robots.txt") }))
            .route("/gone", get(|| async { (StatusCode::GONE, "gone") }))
            .route("/own", get(|| async { ([(header::ETAG, "\"mine\"")], "own") }))
            .route("/secret", get(|| async { ([(header::CACHE_CONTROL, "no-store")], "secret") }))
            .route("/huge", get(|| async { Bytes::from(vec![b'x'; 5 * 1024 * 1024]) }))
            .route(
                "/stream",
                get(|| async {
                    let chunks =
                        stream::iter([Ok::<_, std::convert::Infallible>(Bytes::from("a")), Ok(Bytes::from("b"))]);
                    Response::new(Body::from_stream(chunks))
                }),
            )
            .route("/form", axum::routing::post(|| async { "posted" }))
            .layer(sorta_next::validators())
    }

    #[tokio::test]
    async fn a_text_route_gets_a_weak_etag_and_a_304() {
        let router = routes();
        let first = testing::get(&router, "/robots.txt").await;
        assert_eq!(first.status, StatusCode::OK);
        assert_eq!(first.body, "User-agent: *\n");
        let tag = first.headers[header::ETAG].clone();
        assert!(tag.to_str().unwrap().starts_with("W/\""));
        assert_eq!(first.headers[header::CONTENT_LENGTH], "14");
        for method in [Method::GET, Method::HEAD] {
            let again = send(&router, request(method, "/robots.txt", Some(&tag))).await;
            assert_eq!(again.status, StatusCode::NOT_MODIFIED);
            assert_eq!(again.body, "");
            assert_eq!(again.headers[header::ETAG], tag);
        }
    }

    #[tokio::test]
    async fn the_pages_rules_hold() {
        let router = routes();
        let star = HeaderValue::from_static("*");
        for path in ["/moved", "/gone", "/secret"] {
            let answer = send(&router, request(Method::GET, path, Some(&star))).await;
            assert!(!answer.headers.contains_key(header::ETAG), "{path}");
            assert_ne!(answer.status, StatusCode::NOT_MODIFIED, "{path}");
        }
        let own = send(&router, request(Method::GET, "/own", Some(&star))).await;
        assert_eq!((own.status, own.headers[header::ETAG].to_str().unwrap()), (StatusCode::OK, "\"mine\""));
        let posted = send(&router, request(Method::POST, "/form", Some(&star))).await;
        assert_eq!(posted.status, StatusCode::OK);
        assert!(!posted.headers.contains_key(header::ETAG));
    }

    #[tokio::test]
    async fn a_big_body_and_a_stream_pass_through_unvalidated() {
        let router = routes();
        let huge = testing::get(&router, "/huge").await;
        assert_eq!((huge.status, huge.body.len()), (StatusCode::OK, 5 * 1024 * 1024));
        assert!(!huge.headers.contains_key(header::ETAG));
        let stream = testing::get(&router, "/stream").await;
        assert_eq!((stream.status, stream.text().as_str()), (StatusCode::OK, "ab"));
        assert!(!stream.headers.contains_key(header::ETAG));
    }
}
