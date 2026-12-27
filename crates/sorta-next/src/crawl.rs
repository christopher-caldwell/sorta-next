//! The files crawlers and researchers read, supplied from a few facts about the site:
//! `/robots.txt`, `/sitemap.xml` and `/.well-known/security.txt`.
//!
//! ```ignore
//! let router = app::router(&state).merge(/* ... */).with_state(state);
//! let router = app::crawl("https://example.com")   // the origin, no trailing slash needed
//!     .disallow("/api/")                           // robots.txt: Disallow lines
//!     .exclude(["/thanks"])                        // indexable pages the sitemap leaves out
//!     .security("security@example.com")            // security.txt: Contact
//!     .install(router);
//! ```
//!
//! [`Crawl::install`] adds the crawler routes to the router it is given, and nothing else, so the
//! result can be merged into a router whose own fallback is set afterwards. A route the site
//! wrote itself at one of those paths wins: the framework answers only when the router has
//! none (it answers `404`). So a site that keeps its own `robots.txt`, or names its
//! sitemap differently, deletes nothing and loses nothing.
//!
//! - **`robots.txt`**: `User-agent: *`, the [`disallow`](Crawl::disallow) lines, and a
//!   `Sitemap:` line naming `/sitemap.xml` by default.
//! - **`sitemap.xml`**: every fixed page (`app::FIXED_PATHS`) that answers `200`, is not
//!   marked [`Page::noindex`](crate::Page::noindex) (nor sent `x-robots-tag: noindex`) and is not
//!   [excluded](Crawl::exclude). The `404` page is not a fixed page and so is never listed.
//!   [`sitemap_extra`](Crawl::sitemap_extra) adds paths read per request (a listing from a
//!   database). Opt in to other list paths, indexes and redirects with [`Crawl::sitemaps`].
//! - **`security.txt`** (RFC 9116): only when [`security`](Crawl::security) is set. `Expires`
//!   is 335 days after the request, so it never lapses.
//!
//! What `export` writes of them: `robots.txt`, and a `sitemap.xml` with no `sitemap_extra`,
//! are the same for every request, so the default export writes them (it visits all three
//! paths whether or not the site names them). `security.txt` reads the clock and a
//! `sitemap_extra` sitemap reads the world: neither is written, both stay rendered per
//! request, so neither can go stale in a file.

use std::{
    collections::{BTreeMap, HashSet},
    fmt::Write as _,
    future::Future,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime},
};

use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    handler::Handler as _,
    http::{HeaderValue, Method, StatusCode, header},
    response::Response,
    routing::any_service,
};
use tower::ServiceExt as _;

use crate::Prerender;

pub(crate) const ROBOTS: &str = "/robots.txt";
pub(crate) const SITEMAP: &str = "/sitemap.xml";
pub(crate) const SECURITY: &str = "/.well-known/security.txt";

/// What `export` visits without being told.
#[cfg(feature = "export")]
pub(crate) const WELL_KNOWN: &[&str] = &[ROBOTS, SITEMAP, SECURITY];

/// `Expires` of `security.txt`, from the moment it is rendered. RFC 9116 asks for under a year.
const SECURITY_LIFETIME: Duration = Duration::from_secs(335 * 24 * 60 * 60);

type Extra = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Vec<String>> + Send>> + Send + Sync>;

/// What a path configured with [`Crawl::sitemaps`] serves.
#[derive(Clone, Debug)]
pub enum Sitemap<T> {
    /// The shared list of URLs.
    List,
    /// A sitemap index that names a list path.
    Index(T),
    /// A 308 redirect directly to a list or index path.
    Redirect(T),
}

/// The site facts the three crawler files are written from. See the [module](self).
#[derive(Clone)]
#[must_use]
pub struct Crawl {
    origin: String,
    pages: Vec<String>,
    disallow: Vec<String>,
    exclude: Vec<String>,
    contact: Option<String>,
    policy: Option<String>,
    languages: Option<String>,
    extra: Option<Extra>,
    sitemaps: Option<BTreeMap<String, Sitemap<String>>>,
    advertised_sitemap: String,
}

impl std::fmt::Debug for Crawl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Crawl").field("origin", &self.origin).field("pages", &self.pages).finish_non_exhaustive()
    }
}

impl Crawl {
    /// The site's public origin, `https://example.com` (a trailing `/` is dropped). Every
    /// URL in the three files is written from it. Panics if it is not an `http://` or
    /// `https://` origin: it is a constant in the code.
    ///
    /// The generated `app::crawl(origin)` is this with [`pages`](Self::pages) set to
    /// `app::FIXED_PATHS`.
    #[track_caller]
    pub fn new(origin: &str) -> Self {
        let origin = origin.trim_end_matches('/');
        assert!(
            (origin.starts_with("https://") || origin.starts_with("http://")) && !origin.contains(['\n', '\r', ' ']),
            "Crawl::new: {origin:?} is not an origin such as https://example.com"
        );
        Self {
            origin: origin.to_owned(),
            pages: Vec::new(),
            disallow: Vec::new(),
            exclude: Vec::new(),
            contact: None,
            policy: None,
            languages: None,
            extra: None,
            sitemaps: None,
            advertised_sitemap: SITEMAP.into(),
        }
    }

    /// The pages the sitemap considers: normally `app::FIXED_PATHS`.
    pub fn pages(mut self, pages: &[&str]) -> Self {
        self.pages = pages.iter().map(|path| (*path).to_owned()).collect();
        self
    }

    /// Adds a `Disallow:` line to robots.txt (`"/api/"`). Repeatable.
    pub fn disallow(mut self, path: &str) -> Self {
        self.disallow.push(path.to_owned());
        self
    }

    /// Fixed pages the sitemap leaves out although a crawler may index them: a page reached
    /// only from an email, a page robots.txt blocks. A page marked `noindex`, or that does
    /// not answer `200`, is already left out.
    pub fn exclude<'a>(mut self, paths: impl IntoIterator<Item = &'a str>) -> Self {
        self.exclude.extend(paths.into_iter().map(str::to_owned));
        self
    }

    /// Turns `security.txt` on, with this `Contact:`: an email address (`"security@x.com"`
    /// is written `mailto:security@x.com`) or a URI (`"https://x.com/report"`).
    #[track_caller]
    pub fn security(mut self, contact: &str) -> Self {
        assert!(
            !contact.is_empty() && !contact.contains(['\n', '\r']),
            "Crawl::security: {contact:?} is not a contact"
        );
        self.contact = Some(if contact.contains(':') { contact.to_owned() } else { format!("mailto:{contact}") });
        self
    }

    /// A `Policy:` line for `security.txt`: the URL of the disclosure policy.
    #[track_caller]
    pub fn security_policy(mut self, url: &str) -> Self {
        assert!(!url.contains(['\n', '\r']), "Crawl::security_policy: {url:?} is not a URL");
        self.policy = Some(url.to_owned());
        self
    }

    /// The `Preferred-Languages` line for security reports, for example `"en, es"`.
    #[track_caller]
    pub fn security_languages(mut self, languages: &str) -> Self {
        assert!(
            !languages.trim().is_empty() && !languages.contains(['\n', '\r']),
            "Crawl::security_languages: {languages:?} is not a language list"
        );
        self.languages = Some(languages.to_owned());
        self
    }

    /// Renders just `/.well-known/security.txt`, or `None` without a [contact](Self::security).
    /// Call inside the GET handler so the expiry is relative to the request. This lets a site
    /// serve the file without [installing](Self::install) robots.txt and the sitemap.
    pub fn security_txt(&self) -> Option<Response<String>> {
        let contact = self.contact.as_ref()?;
        let mut body = format!("Contact: {contact}\nExpires: {}\n", rfc3339(SystemTime::now() + SECURITY_LIFETIME));
        if let Some(policy) = &self.policy {
            let _ = writeln!(body, "Policy: {policy}");
        }
        if let Some(languages) = &self.languages {
            let _ = writeln!(body, "Preferred-Languages: {languages}");
        }
        let _ = writeln!(body, "Canonical: {}{SECURITY}", self.origin);
        // Not marked `Prerender`: the date is of this request, and a file would go stale.
        Some(text("text/plain; charset=utf-8", body))
    }

    /// Paths added to the sitemap after the pages, asked for at every request: listings read
    /// from a database. Each starts with `/`; one that does not is dropped, and one that is
    /// already listed is not repeated. A sitemap with this is rendered per request, and
    /// `export` does not write it.
    ///
    /// ```ignore
    /// .sitemap_extra({
    ///     let state = state.clone();
    ///     move || { let state = state.clone(); async move { state.listing_paths().await } }
    /// })
    /// ```
    pub fn sitemap_extra<F, Fut>(mut self, paths: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Vec<String>> + Send + 'static,
    {
        self.extra = Some(Arc::new(move || Box::pin(paths())));
        self
    }

    /// Replaces the default `/sitemap.xml` list with the given mapping of sitemap paths.
    /// All lists share one fixed-page scan and ask for current extras on each request.
    /// Indexes name a list directly. Redirects go straight to a list or index.
    ///
    /// Paths must be literal, non-root, root-relative paths without a trailing slash,
    /// query, fragment, or percent escapes. Panics for invalid or duplicate paths here,
    /// or for a missing or incompatible target at [`Self::install`].
    #[track_caller]
    pub fn sitemaps(mut self, routes: &[(&str, Sitemap<&str>)]) -> Self {
        let mut mappings = BTreeMap::new();
        for &(path, ref kind) in routes {
            check_sitemap_path(path);
            let kind = match kind {
                Sitemap::List => Sitemap::List,
                Sitemap::Index(target) => {
                    check_sitemap_path(target);
                    Sitemap::Index((*target).into())
                }
                Sitemap::Redirect(target) => {
                    check_sitemap_path(target);
                    Sitemap::Redirect((*target).into())
                }
            };
            assert!(mappings.insert(path.into(), kind).is_none(), "Crawl::sitemaps: duplicate sitemap path {path:?}");
        }
        self.sitemaps = Some(mappings);
        self
    }

    /// Selects the sitemap path advertised in the framework's robots.txt.
    /// Defaults to `/sitemap.xml`. The path must be part of the installed sitemap mapping.
    #[track_caller]
    pub fn robots_sitemap(mut self, path: &str) -> Self {
        check_sitemap_path(path);
        self.advertised_sitemap = path.into();
        self
    }

    fn sitemap_at(&self, path: &str) -> Option<&Sitemap<String>> {
        match &self.sitemaps {
            Some(mappings) => mappings.get(path),
            None => (path == SITEMAP).then_some(&Sitemap::List),
        }
    }

    #[track_caller]
    fn check_sitemap_targets(&self) {
        if let Some(mappings) = &self.sitemaps {
            for (path, kind) in mappings {
                match kind {
                    Sitemap::List => {}
                    Sitemap::Index(target) => assert!(
                        matches!(mappings.get(target), Some(Sitemap::List)),
                        "Crawl::install: index {path:?} must target a configured list, got {target:?}"
                    ),
                    Sitemap::Redirect(target) => assert!(
                        matches!(mappings.get(target), Some(Sitemap::List | Sitemap::Index(_))),
                        "Crawl::install: redirect {path:?} must target a configured list or index directly, got {target:?}"
                    ),
                }
            }
        }
        assert!(
            self.sitemap_at(&self.advertised_sitemap).is_some(),
            "Crawl::install: robots.txt names an unconfigured sitemap path {:?}",
            self.advertised_sitemap
        );
    }

    /// Adds the crawler routes to `router` (state applied, every route and layout of the site in
    /// it) and returns it. Call it before `validators()` and `compression()`, and merge
    /// everything else that those layers must cover before calling it: a layer wraps only what
    /// is in the router when `.layer` is called.
    ///
    /// The result is `router` plus the crawler routes and nothing else, so it can be merged into a
    /// larger router whose own fallback (a `ServeDir`, the 404 page) is set afterwards, and
    /// every page still answers. It can also be mounted at a path, as
    /// `.route("/sitemap.xml", any_service(crawl.install(pages.clone())))`.
    ///
    /// A route of the site's own at one of these paths wins. A request for one goes to
    /// `router` first (a `get` route there, a file in a `ServeDir` fallback) and the framework
    /// answers only what `router` answers with `404`.
    ///
    /// Panics at startup, naming the path and what to do, if `router` already has a
    /// `route_service` or `nest_service` at exactly one of these paths: axum cannot put a
    /// second route there. Serve that file with `get(handler)`, or remove it.
    #[track_caller]
    pub fn install(self, router: Router) -> Router {
        self.check_sitemap_targets();
        let shared = Arc::new(Shared { inner: router.clone(), crawl: self, listed: tokio::sync::OnceCell::new() });
        // Each path gets an `any` method router (a fallback, which sets no `Allow` header): a `get` route of the site's own
        // at the same path merges with it (axum does not call that an overlap) and keeps its
        // methods, and this answers whatever is left, after asking the router.
        let mounted = |router: Router, path: &str| {
            let route = any_service(serve.with_state(shared.clone()));
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| router.route(path, route))).unwrap_or_else(|_| {
                panic!(
                    "Crawl::install: the router already has a route_service or nest_service at {path}, and axum cannot put a second route there. \
                     Serve that file with `get(handler)` instead, which the framework's route can share the path with and which still wins, or remove it to use the framework's {path}."
                )
            })
        };
        let router = [ROBOTS, SECURITY].into_iter().fold(router, &mounted);
        match &shared.crawl.sitemaps {
            Some(mappings) => mappings.keys().map(String::as_str).fold(router, mounted),
            None => mounted(router, SITEMAP),
        }
    }
}

#[track_caller]
fn check_sitemap_path(path: &str) {
    let valid = path.strip_prefix('/').is_some_and(|segments| {
        segments.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment.bytes().all(|ch| ch.is_ascii_alphanumeric() || b"-._~!$&'()+,;=:@".contains(&ch))
        })
    });
    assert!(valid && !matches!(path, ROBOTS | SECURITY), "invalid sitemap path {path:?}");
}

struct Shared {
    inner: Router,
    crawl: Crawl,
    /// The fixed pages worth listing, found once: which pages are `noindex` does not change.
    listed: tokio::sync::OnceCell<Vec<String>>,
}

async fn serve(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let is_get = request.method() == Method::GET;
    let is_head = request.method() == Method::HEAD;
    let own = match shared.inner.clone().oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    };
    if own.status() != StatusCode::NOT_FOUND || !(is_get || is_head) {
        return own;
    }
    let supplied = match path.as_str() {
        ROBOTS => Some(shared.robots()),
        SECURITY => shared.crawl.security_txt(),
        path => match shared.crawl.sitemap_at(path) {
            Some(Sitemap::List) => Some(shared.sitemap().await),
            Some(Sitemap::Index(target)) => Some(shared.sitemap_index(target)),
            Some(Sitemap::Redirect(target)) => Some(sitemap_redirect(target)),
            None => None,
        },
    };
    let Some(mut response) = supplied else { return own };
    // A nested axum router can strip the body before the site's validators run.
    if is_head && let Some(tag) = crate::validate::head_tag(response.body().as_bytes()) {
        response.extensions_mut().insert(tag);
    }
    response.map(Body::from)
}

fn text(content_type: &'static str, body: String) -> Response<String> {
    let mut response = Response::new(body);
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

fn sitemap_redirect(target: &str) -> Response<String> {
    let mut response = Response::new(String::new());
    *response.status_mut() = StatusCode::PERMANENT_REDIRECT;
    response.headers_mut().insert(header::LOCATION, HeaderValue::from_str(target).expect("a validated sitemap path"));
    response
}

impl Shared {
    fn robots(&self) -> Response<String> {
        let mut body = String::from("User-agent: *\n");
        if self.crawl.disallow.is_empty() {
            body.push_str("Disallow:\n");
        }
        for path in &self.crawl.disallow {
            let _ = writeln!(body, "Disallow: {path}");
        }
        let _ = write!(body, "\nSitemap: {}{}\n", self.crawl.origin, self.crawl.advertised_sitemap);
        let mut response = text("text/plain; charset=utf-8", body);
        response.extensions_mut().insert(Prerender);
        response
    }

    fn sitemap_index(&self, list: &str) -> Response<String> {
        let url = escape(&format!("{}{list}", self.crawl.origin));
        let body = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n<sitemap><loc>{url}</loc></sitemap>\n</sitemapindex>\n"
        );
        let mut response = text("application/xml; charset=utf-8", body);
        response.extensions_mut().insert(Prerender);
        response
    }

    async fn sitemap(&self) -> Response<String> {
        let listed = match self.listed.get_or_try_init(|| self.scan_pages()).await {
            Ok(listed) => listed,
            Err(()) => {
                let mut response =
                    text("text/plain; charset=utf-8", "A page could not be checked for the sitemap".into());
                *response.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                // Marked, unless the sitemap is rendered per request anyway: an export must
                // fail on it, not quietly write no sitemap.
                if self.crawl.extra.is_none() {
                    response.extensions_mut().insert(Prerender);
                }
                return response;
            }
        };
        let mut seen: HashSet<&str> = listed.iter().map(String::as_str).collect();
        let extra = match &self.crawl.extra {
            Some(extra) => extra().await,
            None => Vec::new(),
        };
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
        );
        let extras = extra.iter().filter(|path| path.starts_with('/') && seen.insert(path.as_str()));
        for path in listed.iter().chain(extras) {
            let _ = writeln!(xml, "<url><loc>{}</loc></url>", escape(&format!("{}{path}", self.crawl.origin)));
        }
        xml.push_str("</urlset>\n");
        let mut response = text("application/xml; charset=utf-8", xml);
        if self.crawl.extra.is_none() {
            response.extensions_mut().insert(Prerender);
        }
        response
    }

    // A server error leaves the cell empty so the next request can retry.
    async fn scan_pages(&self) -> Result<Vec<String>, ()> {
        let mut listed = Vec::new();
        let mut seen = HashSet::new();
        for path in &self.crawl.pages {
            if self.crawl.exclude.contains(path) || !seen.insert(path.as_str()) {
                continue;
            }
            let Ok(request) = Request::get(path.as_str()).body(Body::empty()) else { continue };
            let page = crate::fetch_request(&self.inner, request).await;
            if page.status.is_server_error() {
                return Err(());
            }
            let noindex = page.extensions.get::<crate::Meta>().is_some_and(|meta| meta.noindex)
                || page
                    .headers
                    .get_all("x-robots-tag")
                    .iter()
                    .any(|value| value.to_str().is_ok_and(|value| value.to_ascii_lowercase().contains("noindex")));
            if page.status == StatusCode::OK && !noindex {
                listed.push(path.clone());
            }
        }
        Ok(listed)
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `2027-11-11T04:28:47Z`, as RFC 9116 asks.
fn rfc3339(time: SystemTime) -> String {
    let seconds = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    // Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_rfc_3339() {
        let at = |seconds| rfc3339(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(1_825_907_327), "2027-11-11T04:28:47Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
    }
}
