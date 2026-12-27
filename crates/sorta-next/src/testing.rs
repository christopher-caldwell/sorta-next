//! Helpers for a site's tests: send a request through the router in-process, and read the
//! HTML that comes back. Enabled by the `testing` feature, which a site turns on in its
//! `[dev-dependencies]` only.
//!
//! ```ignore
//! let page = sorta_next::testing::get(&crate::router(), "/privacy").await;
//! assert_eq!(page.status, StatusCode::OK);
//! insta::assert_snapshot!(sorta_next::testing::pretty(&page.text()));
//! ```

use std::{collections::BTreeMap, fmt};

use axum::{
    Router,
    body::Body,
    http::{Request, Uri, header},
};

use crate::Fetched;

mod assets;
pub use assets::check_assets;
#[cfg(feature = "export")]
mod exports;
#[cfg(feature = "export")]
pub use exports::check_exports;
mod scripts;
pub use scripts::check_script_imports;

/// Sends a GET through the router in-process, as [`sorta_next::fetch`](crate::fetch) does, and
/// panics on a page that escaped the layouts (see [`send`]). No port, no server.
///
/// Panics if `path` is not a valid URI. A body that is not UTF-8 (an image, say) is decoded
/// lossily, so checking a file's status never panics.
pub async fn get(router: &Router, path: &str) -> Fetched {
    send(router, Request::get(path).body(Body::empty()).expect("a valid request path")).await
}

/// Posts `fields` as an HTML form would (`application/x-www-form-urlencoded`).
///
/// ```ignore
/// let answer = post_form(&crate::router(), "/contact", &[("name", "Ada"), ("message", "")]).await;
/// assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
/// ```
pub async fn post_form(router: &Router, path: &str, fields: &[(&str, &str)]) -> Fetched {
    let body: Vec<String> =
        fields.iter().map(|(name, value)| format!("{}={}", form_encode(name), form_encode(value))).collect();
    let request = Request::post(path)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body.join("&")))
        .expect("a valid request path");
    send(router, request).await
}

/// Sends any request through the router in-process: for a cookie, a header, another method
/// or a JSON body.
///
/// ```ignore
/// use axum::{body::Body, http::Request};
/// let request = Request::get("/admin").header("cookie", "session=abc").body(Body::empty()).unwrap();
/// let page = send(&crate::router(), request).await;
/// ```
///
/// Panics if the answer is a [`Page`](crate::Page) that did not come through the generated
/// `app::router()`: a page returned from a route added in `main.rs`, which a browser would
/// get as a bare fragment with no layout.
pub async fn send(router: &Router, request: Request<Body>) -> Fetched {
    let (method, path) = (request.method().clone(), request.uri().path().to_owned());
    let response = crate::fetch_request(router, request).await;
    let extensions = &response.extensions;
    if extensions.get::<crate::Meta>().is_some() && extensions.get::<crate::__private::InApp>().is_none() {
        panic!(
            "{method} {path} answered with a `Page` that no layout wrapped: it came from a route added outside \
             `src/app` (in main.rs), so a browser gets a bare fragment with no <html>. Move the handler into a \
             `page.rs` under `src/app`; it can return `axum::response::Response` for answers that are not pages, \
             such as a file."
        );
    }
    response
}

/// How many redirects [`check_links`] follows from one link.
const MAX_REDIRECTS: usize = 5;

/// What [`check_links`] found. Printing it lists every failure, one per line.
#[derive(Debug)]
pub struct LinkReport {
    /// How many distinct targets the pages link to. Assert a minimum, so that a fixture that
    /// stops rendering its links does not pass with nothing checked.
    pub checked: usize,
    /// Targets (and listed pages) that did not resolve and are not exceptions.
    pub broken: Vec<BrokenLink>,
    /// Exceptions that now resolve, or that no listed page links to: delete them.
    pub obsolete: Vec<String>,
}

/// One failure in a [`LinkReport`].
#[derive(Debug)]
pub struct BrokenLink {
    /// The linked URL as the page wrote it, without its fragment.
    pub target: String,
    /// The listed pages that link to it. Empty when the target is itself a listed page that
    /// did not answer 2xx.
    pub sources: Vec<String>,
    /// Why it failed, such as `404 Not Found` or `redirect loop: /a -> /b -> /a`.
    pub problem: String,
}

impl LinkReport {
    /// Nothing broken and no obsolete exception.
    pub fn is_ok(&self) -> bool {
        self.broken.is_empty() && self.obsolete.is_empty()
    }
}

impl fmt::Display for LinkReport {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for BrokenLink { target, sources, problem } in &self.broken {
            match sources.is_empty() {
                true => writeln!(out, "listed page {target}: {problem}")?,
                false => writeln!(out, "{target}: {problem} (linked from {})", sources.join(", "))?,
            }
        }
        for target in &self.obsolete {
            writeln!(out, "obsolete exception {target}: it resolves or is no longer linked")?;
        }
        Ok(())
    }
}

/// Checks the internal links on `pages` against `router`, in-process.
///
/// Each of `pages` must answer 2xx. Every [`internal_links`] URL on them is requested once with
/// GET, without its fragment, and must answer 2xx, directly or through at most 5 redirects.
/// Links on the linked pages are not followed: list every page to read. `exceptions` are
/// targets, written as in [`BrokenLink::target`], that are known to be broken.
///
/// ```ignore
/// let report = check_links(&crate::router(), &["/", "/privacy"], &["/terms-of-use"]).await;
/// assert!(report.is_ok(), "{report}");
/// ```
///
/// Only what [`internal_links`] finds is checked: not relative links, fragments or other
/// hosts. A redirect to another host (an absolute or `//` URL, even the site's own origin)
/// counts as resolved and is not requested; a relative `Location` fails. Every link is
/// requested, so give it a router whose GETs write nothing and call no live service.
pub async fn check_links(router: &Router, pages: &[&str], exceptions: &[&str]) -> LinkReport {
    let mut broken = Vec::new();
    let mut targets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for &page in pages {
        let answer = get(router, page).await;
        if !answer.status.is_success() {
            broken.push(BrokenLink {
                target: page.to_owned(),
                sources: Vec::new(),
                problem: answer.status.to_string(),
            });
            continue;
        }
        for link in internal_links(&answer.text()) {
            let target = link.split('#').next().unwrap_or_default().to_owned();
            let sources = targets.entry(target).or_default();
            if sources.last().is_none_or(|last| last != page) {
                sources.push(page.to_owned());
            }
        }
    }
    let checked = targets.len();
    let mut failing = Vec::new();
    for (target, sources) in targets {
        let Some(problem) = link_problem(router, &target).await else { continue };
        if exceptions.contains(&target.as_str()) {
            failing.push(target);
        } else {
            broken.push(BrokenLink { target, sources, problem });
        }
    }
    let obsolete = exceptions
        .iter()
        .filter(|exception| !failing.iter().any(|target| target == *exception))
        .map(|exception| (*exception).to_owned())
        .collect();
    LinkReport { checked, broken, obsolete }
}

/// Why `target` does not resolve, or `None` if it does.
async fn link_problem(router: &Router, target: &str) -> Option<String> {
    let mut visited = vec![target.to_owned()];
    loop {
        let path = visited.last().expect("starts with the target");
        if path.parse::<Uri>().is_err() {
            return Some(format!("not a valid URL: {path:?}"));
        }
        let answer = get(router, path).await;
        let status = answer.status;
        if status.is_success() {
            return None;
        }
        let location = answer.headers.get(header::LOCATION).and_then(|value| value.to_str().ok());
        let Some(location) = location.filter(|_| status.is_redirection()) else {
            return Some(match visited.len() {
                1 => status.to_string(),
                _ => format!("{status} after {}", visited.join(" -> ")),
            });
        };
        if location.starts_with("//") || location.parse::<Uri>().is_ok_and(|uri| uri.scheme().is_some()) {
            return None;
        }
        if !location.starts_with('/') {
            return Some(format!("{path} redirects to a relative URL, {location:?}"));
        }
        let next = location.split('#').next().unwrap_or_default().to_owned();
        let looped = visited.contains(&next);
        visited.push(next);
        if looped {
            return Some(format!("redirect loop: {}", visited.join(" -> ")));
        }
        if visited.len() > MAX_REDIRECTS + 1 {
            return Some(format!("more than {MAX_REDIRECTS} redirects: {}", visited.join(" -> ")));
        }
    }
}

fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The HTML with one tag per line, so a snapshot diff is readable. Deterministic.
///
/// It only inserts a newline where one tag ends and the next begins with nothing between
/// them. Text stays on the line of the tag around it, and nothing is inserted inside
/// comments or the contents of `script`, `style`, `textarea`, `pre` and `title`.
pub fn pretty(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 16);
    let mut previous = Kind::Text;
    for token in tokens(html) {
        if token.kind != Kind::Text && previous != Kind::Text {
            out.push('\n');
        }
        out.push_str(token.text);
        previous = token.kind;
    }
    out
}

/// Every internal URL in the HTML: `href`, `src` and each `srcset` entry that starts with
/// `/`. No external URLs, no `mailto:`, no fragments. Deduplicated, in order.
pub fn internal_links(html: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    let mut push = |url: &str| {
        let url = url.replace("&amp;", "&");
        if url.starts_with('/') && !url.starts_with("//") && !links.contains(&url) {
            links.push(url);
        }
    };
    for token in tokens(html) {
        if token.kind != Kind::Tag {
            continue;
        }
        for (name, value) in attributes(token.text) {
            match name.to_ascii_lowercase().as_str() {
                "href" | "src" => push(value.trim()),
                "srcset" => {
                    for candidate in value.split(',') {
                        if let Some(url) = candidate.split_whitespace().next() {
                            push(url);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    links
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// `<...>` or `</...>`, including `<!DOCTYPE ...>`.
    Tag,
    /// `<!-- ... -->`.
    Comment,
    /// Anything else, including the raw contents of `script`, `style` and the like.
    Text,
}

struct Token<'a> {
    kind: Kind,
    text: &'a str,
}

/// Elements whose contents are not markup, so are copied as they are.
const RAW: [&str; 5] = ["script", "style", "textarea", "pre", "title"];

fn tokens(html: &str) -> Vec<Token<'_>> {
    let bytes = html.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut text_start = 0;
    fn flush<'a>(tokens: &mut Vec<Token<'a>>, html: &'a str, from: usize, to: usize) {
        if to > from {
            tokens.push(Token { kind: Kind::Text, text: &html[from..to] });
        }
    }
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            let end = rest.find("-->").map_or(html.len(), |n| i + n + 3);
            flush(&mut tokens, html, text_start, i);
            tokens.push(Token { kind: Kind::Comment, text: &html[i..end] });
            i = end;
            text_start = i;
            continue;
        }
        let starts_tag = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        if !starts_tag {
            i += 1;
            continue;
        }
        let end = tag_end(html, i);
        flush(&mut tokens, html, text_start, i);
        let tag = &html[i..end];
        tokens.push(Token { kind: Kind::Tag, text: tag });
        i = end;
        text_start = i;

        // Copy the contents of a raw-text element through to its closing tag.
        let name = tag_name(tag);
        if !tag.starts_with("</") && RAW.iter().any(|raw| raw.eq_ignore_ascii_case(name)) {
            let close = format!("</{}", name.to_ascii_lowercase());
            let lower = html[i..].to_ascii_lowercase();
            let content_end = lower.find(&close).map_or(html.len(), |n| i + n);
            // Always a text token, even when empty, so `pretty` never splits `<pre></pre>`.
            tokens.push(Token { kind: Kind::Text, text: &html[i..content_end] });
            i = content_end;
            text_start = i;
        }
    }
    flush(&mut tokens, html, text_start, html.len());
    tokens
}

/// The index just past the `>` that closes the tag starting at `start`, skipping quoted
/// attribute values.
fn tag_end(html: &str, start: usize) -> usize {
    let mut quote = None;
    for (offset, c) in html[start..].char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return start + offset + 1,
            _ => {}
        }
    }
    html.len()
}

fn tag_name(tag: &str) -> &str {
    let name = tag.trim_start_matches('<').trim_start_matches('/');
    let end = name.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(name.len());
    &name[..end]
}

/// The `name=value` attributes of a start tag. Attributes without a value are skipped.
fn attributes(tag: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    if tag.starts_with("</") || tag.starts_with("<!") {
        return out;
    }
    let inner = tag.trim_start_matches('<').trim_end_matches('>').trim_end_matches('/');
    let mut rest = &inner[tag_name(tag).len()..];
    loop {
        rest = rest.trim_start();
        let name_end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
        if name_end == 0 {
            break;
        }
        let name = &rest[..name_end];
        rest = rest[name_end..].trim_start();
        let Some(after_eq) = rest.strip_prefix('=') else {
            continue;
        };
        rest = after_eq.trim_start();
        let value;
        if let Some(q @ ('"' | '\'')) = rest.chars().next() {
            let body = &rest[1..];
            let close = body.find(q).unwrap_or(body.len());
            value = &body[..close];
            rest = body.get(close + 1..).unwrap_or("");
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            value = &rest[..end];
            rest = &rest[end..];
        }
        out.push((name, value));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_puts_one_tag_per_line() {
        let html = r#"<!DOCTYPE html><html><head><title>A <b> title</title></head><body><p class="x">Hello <a href="/a">there</a>.</p><br></body></html>"#;
        assert_eq!(
            pretty(html),
            "<!DOCTYPE html>\n<html>\n<head>\n<title>A <b> title</title>\n</head>\n<body>\n<p class=\"x\">Hello <a href=\"/a\">there</a>.</p>\n<br>\n</body>\n</html>"
        );
    }

    #[test]
    fn pretty_only_inserts_newlines() {
        let html = r#"<div a="x>y"><span>one</span><!-- c --><i>two</i></div>"#;
        let out = pretty(html);
        assert_eq!(out.replace('\n', ""), html);
        assert_eq!(out, "<div a=\"x>y\">\n<span>one</span>\n<!-- c -->\n<i>two</i>\n</div>");
    }

    #[test]
    fn pretty_leaves_raw_text_alone() {
        let html = "<textarea></textarea><pre><b>x</b><i>y</i></pre><script>if (a><b) {}</script><style>a>b{}</style>";
        assert_eq!(
            pretty(html),
            "<textarea></textarea>\n<pre><b>x</b><i>y</i></pre>\n<script>if (a><b) {}</script>\n<style>a>b{}</style>"
        );
    }

    #[test]
    fn pretty_is_deterministic_and_idempotent() {
        let html = "<ul><li>a</li><li>b</li></ul>";
        assert_eq!(pretty(html), pretty(html));
        assert_eq!(pretty(&pretty(html)), pretty(html));
    }

    #[test]
    fn pretty_leaves_text_ending_in_gt_alone() {
        assert_eq!(pretty("<p>a -></p><p>b</p>"), "<p>a -></p>\n<p>b</p>");
        assert_eq!(pretty("<p>x</p>a > <b>y</b>"), "<p>x</p>a > <b>y</b>");
    }

    #[test]
    fn internal_links_finds_href_src_and_srcset() {
        let html = r##"
            <link rel="stylesheet" href="/a.css">
            <a href="https://example.com/x">x</a>
            <a href="mailto:me@example.com">m</a>
            <a href="#top">t</a>
            <a href="//cdn.example.com/y">y</a>
            <img src="/img.webp" srcset="/img.webp 1x, /img@2x.webp 2x, https://e.com/z.webp 3x">
            <a href='/single?a=1&amp;b=2'>s</a>
            <a href=/unquoted>u</a>
            <script src="/app.js"></script>
            <a href="/a.css">again</a>
            <form action="/not-a-link"></form>
            <a data-href="/not-either">d</a>
        "##;
        assert_eq!(
            internal_links(html),
            ["/a.css", "/img.webp", "/img@2x.webp", "/single?a=1&b=2", "/unquoted", "/app.js"]
        );
    }

    #[test]
    fn internal_links_ignores_markup_in_raw_text() {
        let html = r#"<script>const s = '<a href="/in-script">';</script><a href="/real">r</a>"#;
        assert_eq!(internal_links(html), ["/real"]);
    }
}
