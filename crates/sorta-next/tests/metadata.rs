use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use sorta_next::{
    crawl::Crawl,
    export, exported, fetch, fetch_request,
    metadata::{Field, Image, OpenGraph, Overrides, Site, Social},
    prelude::*,
    testing,
};

const ORIGIN: &str = "https://example.test";
const SITE: Site<'static> = Site {
    title_template: Some("{title} | Example"),
    description: Some("Public site description"),
    image: Some(Image { url: "/public.png", alt: Some("Public image"), dimensions: Some((1200, 630)) }),
    open_graph: Some(OpenGraph { kind: Some("website"), site_name: Some("Example"), locale: None }),
    twitter_card: Some("summary_large_image"),
};

fn layout(meta: &Meta, children: &Markup) -> Layout {
    Layout::new(rsx! {
        <!DOCTYPE html>
        <html>
            <head>
                (SITE.render(ORIGIN, meta))
                (&meta.head)
            </head>
            <body>(children)</body>
        </html>
    })
}

async fn article() -> Page {
    Page::new("Article <&>", rsx! { <svg><title>"An SVG title"</title></svg> })
        .description("Article description")
        .with(Overrides {
            absolute_title: true,
            canonical: Field::Set("/stories/article?a=1&b=2".into()),
            og_type: Field::Set("article".into()),
            image: Field::Set(Image {
                url: "https://assets.example.test/article.png".into(),
                alt: None,
                dimensions: None,
            }),
            open_graph: Field::Set(Social {
                title: Field::Set("Sharing title".into()),
                description: Field::Set("An \"excerpt\" & more".into()),
                ..Default::default()
            }),
            twitter: Field::Set(Social { description: Field::Omit, ..Default::default() }),
            ..Default::default()
        })
        .head(rsx! { <meta name="title" content="Raw caller tag"> })
        .prerender()
}

async fn private() -> Page {
    Page::new("Sign in", "")
        .description("A private preview")
        .noindex()
        .with(Overrides {
            nofollow: true,
            description: Field::Omit,
            canonical: Field::Omit,
            open_graph: Field::Omit,
            twitter: Field::Omit,
            ..Default::default()
        })
        .prerender()
}

fn unlisted(title: &str, og_url: Field<String>) -> Page {
    Page::new(title, "").noindex().with(Overrides { canonical: Field::Omit, og_url, ..Default::default() }).prerender()
}

fn site() -> Router {
    let routes = Router::new()
        .route("/", get(async || Page::new("Home", "").prerender()))
        .route("/article", get(article))
        .route("/private", get(private))
        .route("/manage", get(async || unlisted("Manage", Field::Omit)))
        .route("/thank-you", get(async || unlisted("Thank you", Field::Inherit)))
        .route(
            "/share",
            get(async || {
                Page::new("Sharing", "")
                    .with(Overrides {
                        nofollow: true,
                        og_url: Field::Set("https://social.example.test/preview".into()),
                        image: Field::Omit,
                        ..Default::default()
                    })
                    .prerender()
            }),
        );
    sorta_next::__private::with_layout(routes, layout)
}

#[tokio::test]
async fn rendered_and_exported_documents_keep_the_same_head() {
    let router = site();
    let paths = ["/", "/article", "/private", "/manage", "/thank-you", "/share"];
    let dir = tempfile::tempdir().unwrap();
    export::export(router.clone(), export::Routes::new(&paths).require_paths(paths), dir.path()).await.unwrap();
    let served = exported::Dir::open(dir.path()).unwrap().serve(router.clone());

    for path in paths {
        let request = Request::get(format!("https://untrusted.test{path}?viewer=private"))
            .header(header::HOST, "untrusted.test")
            .body(Body::empty())
            .unwrap();
        let rendered = fetch_request(&router, request).await;
        assert_eq!(rendered.status, StatusCode::OK, "{path}");
        let file = fetch(&served, path).await;
        assert!(file.extensions.get::<exported::Exported>().is_some(), "{path}");
        let rendered = rendered.text();
        let file = file.text();
        let head = testing::pretty(rendered.split_once("<head>").unwrap().1.split_once("</head>").unwrap().0);
        assert_eq!(head, testing::pretty(file.split_once("<head>").unwrap().1.split_once("</head>").unwrap().0));
        assert_eq!(head.matches("<title>").count(), 1, "{path}\n{head}");
        assert!(!head.contains("untrusted.test") && !head.contains("viewer=private"), "{head}");
        let robots: Vec<_> = head.lines().filter(|tag| tag.contains(r#"name="robots""#)).collect();
        let expected_robots: &[_] = match path {
            "/private" => &[r#"<meta name="robots" content="noindex, nofollow">"#],
            "/manage" | "/thank-you" => &[r#"<meta name="robots" content="noindex">"#],
            "/share" => &[r#"<meta name="robots" content="nofollow">"#],
            _ => &[],
        };
        assert_eq!(robots, expected_robots, "{path}");

        let tags = |expected: &[&str], absent: &[&str]| {
            for tag in expected {
                assert!(head.contains(tag), "{path} missing {tag}\n{head}");
            }
            for tag in absent {
                assert!(!head.contains(tag), "{path} contains {tag}\n{head}");
            }
        };
        match path {
            "/" => tags(
                &[
                    "<title>Home | Example</title>",
                    r#"rel="canonical" href="https://example.test/""#,
                    r#"name="description" content="Public site description""#,
                    r#"property="og:image" content="https://example.test/public.png""#,
                    r#"property="og:image:alt" content="Public image""#,
                    r#"property="og:image:width" content="1200""#,
                    r#"property="og:image:height" content="630""#,
                    r#"name="twitter:title" content="Home | Example""#,
                    r#"name="twitter:image:alt" content="Public image""#,
                ],
                &["noindex"],
            ),
            "/article" => tags(
                &[
                    "<title>Article &lt;&amp;&gt;</title>",
                    r#"name="title" content="Raw caller tag""#,
                    r#"rel="canonical" href="https://example.test/stories/article?a=1&amp;b=2""#,
                    r#"property="og:url" content="https://example.test/article""#,
                    r#"property="og:type" content="article""#,
                    r#"property="og:title" content="Sharing title""#,
                    r#"property="og:description" content="An &quot;excerpt&quot; &amp; more""#,
                    r#"name="description" content="Article description""#,
                    r#"name="twitter:title" content="Article &lt;&amp;&gt;""#,
                    r#"name="twitter:image" content="https://assets.example.test/article.png""#,
                ],
                &[
                    "og:image:alt",
                    "og:image:width",
                    "og:image:height",
                    "twitter:image:alt",
                    "twitter:description",
                    "An SVG title",
                ],
            ),
            "/private" => tags(
                &["<title>Sign in | Example</title>"],
                &["canonical", "og:", "twitter:", "description", "/private", "A private preview"],
            ),
            "/manage" => tags(&[], &["canonical", "og:url"]),
            "/thank-you" => tags(&[r#"property="og:url" content="https://example.test/thank-you""#], &["canonical"]),
            "/share" => tags(
                &[
                    r#"rel="canonical" href="https://example.test/share""#,
                    r#"property="og:url" content="https://social.example.test/preview""#,
                ],
                &["og:image", "twitter:image", "noindex"],
            ),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn nofollow_alone_does_not_exclude_a_page_from_the_sitemap() {
    let router = Crawl::new(ORIGIN).pages(&["/share", "/private"]).install(site());
    let sitemap = fetch(&router, "/sitemap.xml").await;
    assert_eq!(sitemap.status, StatusCode::OK);
    let xml = sitemap.text();
    assert!(xml.contains("<loc>https://example.test/share</loc>"), "{xml}");
    assert!(!xml.contains("<loc>https://example.test/private</loc>"), "{xml}");
}

#[test]
fn explicit_robots_writes_both_directives_without_changing_other_tags() {
    let cases = [
        (false, false, None, "index, follow"),
        (true, false, Some("noindex"), "noindex, follow"),
        (false, true, Some("nofollow"), "index, nofollow"),
        (true, true, Some("noindex, nofollow"), "noindex, nofollow"),
    ];
    let tag = |directives: &str| format!(r#"<meta name="robots" content="{directives}">"#);
    for (noindex, nofollow, implicit_directives, explicit_directives) in cases {
        let page = Page::new("Sharing", "").with(Overrides { nofollow, ..Default::default() });
        let page = if noindex { page.noindex() } else { page };
        let response = page.into_response();
        let meta = response.extensions().get::<Meta>().unwrap();
        let implicit = SITE.render(ORIGIN, meta).render().into_inner();
        let explicit = SITE.render_with_explicit_robots(ORIGIN, meta).render().into_inner();

        let explicit_tag = tag(explicit_directives);
        assert_eq!(explicit.matches(&explicit_tag).count(), 1, "{explicit}");
        assert_eq!(explicit.replace(&explicit_tag, &implicit_directives.map(tag).unwrap_or_default()), implicit);
    }
}
