//! `sorta_next::testing::check_links` against a small hand-built site.

use axum::{
    Router,
    http::{StatusCode, header},
    response::{Html, IntoResponse},
    routing::get,
};
use sorta_next::testing::check_links;

fn page(body: &'static str) -> axum::routing::MethodRouter {
    get(move || async move { Html(body) })
}

fn redirect(to: &'static str) -> axum::routing::MethodRouter {
    get(move || async move { (StatusCode::FOUND, [(header::LOCATION, to)]).into_response() })
}

fn site() -> Router {
    Router::new()
        .route(
            "/",
            page(
                r#"<a href="/ok#a">1</a><a href="/ok#b">2</a><a href="/moved">3</a><a href="/away">4</a>
                   <a href="/gone">5</a><a href="/known">6</a>"#,
            ),
        )
        .route("/other", page(r#"<a href="/gone">5</a>"#))
        .route(
            "/redirects",
            page(r#"<a href="/loop">l</a><a href="/hop/0">h</a><a href="/dead">d</a><a href="/relative">r</a><a href="/a b">s</a>"#),
        )
        .route("/ok", page("ok"))
        .route("/moved", redirect("/ok#section"))
        .route("/away", redirect("https://example.com/x"))
        .route("/loop", redirect("/loop2"))
        .route("/loop2", redirect("/loop"))
        .route("/dead", redirect("/gone"))
        .route("/with-query", redirect("/gone?return=https://example.com"))
        .route("/relative", redirect("ok"))
        .route("/hop/0", redirect("/hop/1"))
        .route("/hop/1", redirect("/hop/2"))
        .route("/hop/2", redirect("/hop/3"))
        .route("/hop/3", redirect("/hop/4"))
        .route("/hop/4", redirect("/hop/5"))
        .route("/hop/5", redirect("/ok"))
}

#[tokio::test]
async fn a_url_in_the_query_does_not_make_a_local_redirect_external() {
    let router = site().route("/query", page(r#"<a href="/with-query">local</a>"#));
    let report = check_links(&router, &["/query"], &[]).await;
    assert_eq!(report.broken.len(), 1);
    assert_eq!(report.broken[0].problem, "404 Not Found after /with-query -> /gone?return=https://example.com");
}

#[tokio::test]
async fn reports_each_broken_target_once_with_its_sources() {
    let report = check_links(&site(), &["/", "/other", "/missing"], &["/known"]).await;
    assert_eq!(report.checked, 5, "fragments do not make new targets");
    assert_eq!(
        report.to_string(),
        "listed page /missing: 404 Not Found\n/gone: 404 Not Found (linked from /, /other)\n"
    );
}

#[tokio::test]
async fn an_exception_that_resolves_or_is_unlinked_is_obsolete() {
    let report = check_links(&site(), &["/"], &["/gone", "/known", "/ok", "/unlinked"]).await;
    assert!(report.broken.is_empty(), "{report}");
    assert_eq!(report.obsolete, ["/ok", "/unlinked"]);
    assert!(!report.is_ok());
    assert!(check_links(&site(), &["/"], &["/gone", "/known"]).await.is_ok());
}

#[tokio::test]
async fn redirects_are_local_bounded_and_checked_for_loops() {
    let report = check_links(&site(), &["/redirects"], &[]).await;
    let problems: Vec<(&str, &str)> =
        report.broken.iter().map(|link| (link.target.as_str(), link.problem.as_str())).collect();
    assert_eq!(
        problems,
        [
            ("/a b", r#"not a valid URL: "/a b""#),
            ("/dead", "404 Not Found after /dead -> /gone"),
            ("/hop/0", "more than 5 redirects: /hop/0 -> /hop/1 -> /hop/2 -> /hop/3 -> /hop/4 -> /hop/5 -> /ok"),
            ("/loop", "redirect loop: /loop -> /loop2 -> /loop"),
            ("/relative", r#"/relative redirects to a relative URL, "ok""#),
        ]
    );
}
