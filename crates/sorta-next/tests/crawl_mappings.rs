use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    routing::get,
};
use sorta_next::{
    crawl::{Crawl, Sitemap},
    export, exported, testing,
};

const ORIGIN: &str = "https://example.test";
const ROOT_SITEMAP: &str = "/sitemap.xml";
const INDEX: &str = "/sitemap-index.xml";
const LIST: &str = "/sitemap-0.xml";
const LEGACY: &str = "/legacy-sitemap.xml";

#[test]
fn invalid_mappings_fail_at_startup() {
    for path in [
        "",
        "/",
        "//other.test/list.xml",
        "/a//b",
        "/../list.xml",
        "/%2e/list.xml",
        "/list.xml?one",
        "/#list",
        "/{list}",
        "/list/",
        "/robots.txt",
        "/.well-known/security.txt",
    ] {
        assert!(std::panic::catch_unwind(|| Crawl::new(ORIGIN).sitemaps(&[(path, Sitemap::List)])).is_err(), "{path}");
    }
    for (routes, advertised) in [
        (vec![(LIST, Sitemap::List), (LIST, Sitemap::List)], LIST),
        (vec![(INDEX, Sitemap::Index(LIST))], INDEX),
        (vec![(INDEX, Sitemap::Index(INDEX)), (LIST, Sitemap::List)], INDEX),
        (vec![(INDEX, Sitemap::Index(LEGACY)), (LEGACY, Sitemap::Redirect(LIST)), (LIST, Sitemap::List)], INDEX),
        (vec![(LEGACY, Sitemap::Redirect(LIST))], LEGACY),
        (vec![(LEGACY, Sitemap::Redirect(LEGACY))], LEGACY),
        (vec![(LEGACY, Sitemap::Redirect(LIST)), (LIST, Sitemap::Redirect(LEGACY))], LEGACY),
        (vec![(LIST, Sitemap::List)], ROOT_SITEMAP),
    ] {
        assert!(
            std::panic::catch_unwind(|| {
                Crawl::new(ORIGIN).sitemaps(&routes).robots_sitemap(advertised).install(Router::new())
            })
            .is_err(),
            "{routes:?}, {advertised}"
        );
    }
}

#[tokio::test]
async fn indexes_like_gdtx_keep_get_head_and_export() {
    let crawl = Crawl::new("https://guidedogsoftexas.org")
        .pages(&["/"])
        .sitemaps(&[
            (ROOT_SITEMAP, Sitemap::Index(LIST)),
            (INDEX, Sitemap::Index(LIST)),
            (LIST, Sitemap::List),
            (LEGACY, Sitemap::Redirect(INDEX)),
        ])
        .robots_sitemap(INDEX);
    let pages = Router::new()
        .route("/", get(|| async { "Home" }))
        .route("/robots.txt", get(|| async { "User-agent: *\nCrawl-delay: 5\n" }));
    let router = crawl.clone().install(pages).layer(sorta_next::validators());
    assert_eq!(testing::get(&router, "/robots.txt").await.text(), "User-agent: *\nCrawl-delay: 5\n");
    let framework_robots = crawl.install(Router::new());
    assert!(
        testing::get(&framework_robots, "/robots.txt")
            .await
            .text()
            .ends_with("Sitemap: https://guidedogsoftexas.org/sitemap-index.xml\n")
    );
    for path in [ROOT_SITEMAP, INDEX, LIST] {
        let get = testing::get(&router, path).await;
        assert_eq!(get.headers[header::CONTENT_TYPE], "application/xml; charset=utf-8");
        if path == LIST {
            assert!(get.text().contains("<url><loc>https://guidedogsoftexas.org/</loc></url>"));
        } else {
            assert!(get.text().contains("<sitemap><loc>https://guidedogsoftexas.org/sitemap-0.xml</loc></sitemap>"));
        }
        let request = Request::head(path).body(Body::empty()).unwrap();
        let head = testing::send(&router, request).await;
        assert_eq!(head.status, StatusCode::OK);
        assert!(head.body.is_empty());
        assert_eq!(head.headers[header::ETAG], get.headers[header::ETAG]);
        assert_eq!(head.headers[header::CONTENT_LENGTH], get.body.len().to_string());
        let request =
            Request::get(path).header(header::IF_NONE_MATCH, &get.headers[header::ETAG]).body(Body::empty()).unwrap();
        assert_eq!(testing::send(&router, request).await.status, StatusCode::NOT_MODIFIED);
    }
    for request in [Request::get(LEGACY), Request::head(LEGACY)] {
        let redirect = testing::send(&router, request.body(Body::empty()).unwrap()).await;
        assert_eq!(redirect.status, StatusCode::PERMANENT_REDIRECT);
        assert_eq!(redirect.headers[header::LOCATION], INDEX);
        assert!(redirect.body.is_empty());
    }
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&[]).file(INDEX).file(LIST).require_paths([ROOT_SITEMAP, INDEX, LIST]);
    let report = export::export(router.clone(), routes, dir.path()).await.unwrap();
    assert!(!report.written.iter().any(|entry| entry.path == LEGACY));
    let served = exported::Dir::open(dir.path()).unwrap().serve(router.clone());
    for path in [ROOT_SITEMAP, INDEX, LIST] {
        let file = testing::get(&served, path).await;
        assert!(file.extensions.get::<exported::Exported>().is_some());
        assert_eq!(file.body, testing::get(&router, path).await.body);
    }
    assert_eq!(testing::get(&served, LEGACY).await.headers[header::LOCATION], INDEX);
}

#[tokio::test]
async fn lists_retry_and_share_the_scan_but_never_freeze_dynamic_extras() {
    let scans = Arc::new(AtomicUsize::new(0));
    let counter = scans.clone();
    let pages = Router::new().route(
        "/",
        get(move || {
            let status = if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::OK
            };
            async move { status }
        }),
    );
    let router = Crawl::new(ORIGIN)
        .pages(&["/", "/"])
        .sitemaps(&[(ROOT_SITEMAP, Sitemap::List), (LIST, Sitemap::List), (INDEX, Sitemap::Index("/list&more.xml")), ("/list&more.xml", Sitemap::List)])
        .sitemap_extra({
            let extras = Arc::new(AtomicUsize::new(0));
            move || {
                let version = extras.fetch_add(1, Ordering::SeqCst);
                async move { vec!["/".into(), format!("/items/{version}?a=1&b=2"), format!("/items/{version}?a=1&b=2")] }
            }
        })
        .install(pages);
    let index = testing::get(&router, INDEX).await;
    assert_eq!(scans.load(Ordering::SeqCst), 0);
    assert!(index.text().contains("/list&amp;more.xml</loc>"));
    assert_eq!(testing::get(&router, ROOT_SITEMAP).await.status, StatusCode::SERVICE_UNAVAILABLE);
    let (first, second) = tokio::join!(testing::get(&router, LIST), testing::get(&router, ROOT_SITEMAP));
    assert_eq!(scans.load(Ordering::SeqCst), 2, "one failed scan and one shared successful scan");
    let mut bodies = Vec::new();
    for result in [first, second] {
        assert_eq!(result.status, StatusCode::OK);
        let body = result.text();
        assert_eq!(body.matches("<loc>").count(), 2, "{body}");
        bodies.push(body);
    }
    for number in 0..2 {
        assert!(bodies.iter().any(|body| body.contains(&format!("/items/{number}?a=1&amp;b=2"))), "{bodies:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    let routes = export::Routes::new(&[]).file(INDEX).require_paths([INDEX]);
    let report = export::export(router.clone(), routes, dir.path()).await.unwrap();
    assert!(report.written.iter().all(|entry| ![ROOT_SITEMAP, LIST, "/list&more.xml"].contains(&entry.path.as_str())));
    let served = exported::Dir::open(dir.path()).unwrap().serve(router);
    let left = testing::get(&served, LIST).await;
    let right = testing::get(&served, ROOT_SITEMAP).await;
    assert!(left.extensions.get::<exported::Exported>().is_none());
    assert!(right.extensions.get::<exported::Exported>().is_none());
    assert_ne!(left.body, right.body, "extras stay fresh after export");
}

#[tokio::test]
async fn db_demo_paths_remain_accessible_but_curated_extras_exclude_them_from_each_list() {
    let fixed = ["/", "/about", "/contact", "/working-together", "/privacy-policy", "/terms-and-conditions"];
    let japan = "/group-trips/fall-in-love-with-japan-2027";
    let demo = "/group-trips/group-trip-template";
    let pages = fixed
        .into_iter()
        .chain([japan, demo])
        .fold(Router::new(), |router, path| router.route(path, get(|| async { "page" })));
    let router = Crawl::new("https://destinations-beyond.com")
        .pages(&fixed)
        .sitemap_extra(move || async move { vec![japan.into()] })
        .sitemaps(&[(ROOT_SITEMAP, Sitemap::List), (LIST, Sitemap::List), (INDEX, Sitemap::Index(LIST))])
        .robots_sitemap(INDEX)
        .install(pages);
    assert_eq!(testing::get(&router, demo).await.status, StatusCode::OK);
    for path in [ROOT_SITEMAP, LIST] {
        let xml = testing::get(&router, path).await.text();
        assert_eq!(xml.matches("<loc>").count(), 7, "{xml}");
        assert!(xml.contains(japan) && !xml.contains(demo), "{xml}");
    }
}

#[tokio::test]
async fn rp_private_pages_are_excluded_before_any_alias_can_render_them() {
    async fn excluded(path: &str) -> &'static str {
        panic!("excluded handler was rendered: {path}");
    }
    let unlisted = [
        "/account/not-saved",
        "/contact-us/not-sent",
        "/contact-us/sent",
        "/login/failed",
        "/homes-for-sale/just-for-you",
        "/profile/listings",
        "/profile/searches",
    ];
    let pages = unlisted.into_iter().fold(Router::new().route("/", get(|| async { "Home" })), |router, path| {
        router.route(path, get(move || excluded(path)))
    });
    let fixed: Vec<_> = ["/"].into_iter().chain(unlisted).collect();
    let router = Crawl::new("https://realizedproperties.com")
        .pages(&fixed)
        .exclude(unlisted)
        .sitemaps(&[(ROOT_SITEMAP, Sitemap::List), (LIST, Sitemap::List)])
        .install(pages);
    for path in [ROOT_SITEMAP, LIST] {
        let xml = testing::get(&router, path).await.text();
        assert_eq!(xml.matches("<loc>").count(), 1, "{xml}");
        for private in unlisted {
            assert!(!xml.contains(private), "{xml}");
        }
    }
}
