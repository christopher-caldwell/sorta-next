//! Writing `.prerender()` pages, and extra routes, to files at build time: the `export` feature.
//!
//! A site wires it as a subcommand in `main.rs`, `<site> export <dir>`:
//!
//! ```ignore
//! match sorta_next::export::export(site(), app::FIXED_PATHS, Path::new(&dir)).await {
//!     Ok(report) => print!("{report}"),
//!     Err(error) => { eprintln!("export: {error}"); std::process::exit(1) }
//! }
//! ```
//!
//! and serves the result with [`sorta_next::exported::serve`](crate::exported::serve).

use std::{
    collections::HashMap,
    fmt, fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};

use crate::{
    Prerender,
    exported::{Bypass, MARKER_FILE, MARKER_TEXT, file_path, page_dir, read_marker},
    fetch::{checked_html, html_request},
};

/// Brotli's best quality, and its largest window (4 MiB) that common decoders accept.
const BROTLI_QUALITY: u32 = 11;
const NOT_FOUND_FILE: &str = "404.html";
const BROTLI_WINDOW: u32 = 22;

/// What to export: the URL of every page to visit, and the extra fixed routes to write as files.
///
/// Pages come from `app::FIXED_PATHS`: those marked `.prerender()` are written, the rest
/// skipped. `/robots.txt`, `/sitemap.xml` and `/.well-known/security.txt` are visited too,
/// without being named: each is written as a file if its response is marked
/// [`Prerender`], which the routes of [`crawl`](crate::crawl) are when they
/// are the same for every request, and ignored otherwise (including a `404`). A site's own
/// route there is written the same way, if it marks its response; a handler does with
/// `(axum::Extension(sorta_next::Prerender), headers, body)`.
///
/// A [`file`](Routes::file) is any other route a site names on purpose, or one of those three
/// whatever it answers: it is written unconditionally, so it must answer `200` the same for
/// every request, as a prerendered page does.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Routes {
    pages: Vec<String>,
    files: Vec<String>,
    required: Vec<String>,
    not_found: Option<NotFound>,
}

#[derive(Clone, Debug)]
struct NotFound {
    template: String,
    exported_page: Option<String>,
}

impl Routes {
    /// Visits each of `pages`, normally `app::FIXED_PATHS`.
    pub fn new(pages: &[&str]) -> Self {
        Self { pages: pages.iter().map(|path| (*path).to_owned()).collect(), ..Self::default() }
    }

    /// Require these URLs in the planned output before clearing the last export.
    /// This does not add routes or force dynamic pages to be written. Repeatable.
    /// Use [`Dir::require_paths`](crate::exported::Dir::require_paths) again after packaging.
    #[must_use]
    pub fn require_paths(mut self, paths: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.required.extend(paths.into_iter().map(|path| path.as_ref().to_owned()));
        self
    }

    /// Also writes the route at `path` (`"/feed.xml"`) as a file, with its content type, whether
    /// or not its response is marked [`Prerender`]. Repeatable. Not needed
    /// for `robots.txt`, `sitemap.xml` and `security.txt`: see [`Routes`].
    pub fn file(mut self, path: &str) -> Self {
        self.files.push(path.to_owned());
        self
    }

    /// Fetch a stable HTML response that answers 404 at `path` and write its bytes to
    /// `404.html` for the app's static fallback. The artifact is separate from exported URLs.
    pub fn not_found(mut self, path: &str) -> Self {
        self.not_found = Some(NotFound { template: path.to_owned(), exported_page: None });
        self
    }

    /// Reuse an exported 200 page and its compressed variants for the static 404.
    /// Before replacing an export, check that `template` answers 404 HTML and that
    /// its bytes match the planned `.prerender()` page at `page`. No separate file
    /// is written. The app serves the same artifact using its own 404 policy.
    pub fn not_found_from_page(mut self, template: &str, page: &str) -> Self {
        self.not_found = Some(NotFound { template: template.to_owned(), exported_page: Some(page.to_owned()) });
        self
    }
}

impl From<&[&str]> for Routes {
    fn from(pages: &[&str]) -> Self {
        Self::new(pages)
    }
}

impl<const N: usize> From<&[&str; N]> for Routes {
    fn from(pages: &[&str; N]) -> Self {
        Self::new(pages)
    }
}

/// What [`export`] did, one entry per path asked for. Its `Display` prints one line per path.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Report {
    /// Pages and files written, in the order asked for: pages, then files, then the
    /// well-known files found (`robots.txt` and the sitemap).
    pub written: Vec<Written>,
    /// Pages not marked `.prerender()`: they stay rendered per request.
    pub skipped: Vec<Skipped>,
    /// The byte length of the optional `404.html` fallback artifact.
    pub not_found_bytes: Option<usize>,
}

/// One page or file [`export`] wrote, with the size of each file in bytes.
#[derive(Debug)]
#[non_exhaustive]
pub struct Written {
    pub path: String,
    /// A file (a route from [`Routes::file`], or `robots.txt` or a sitemap found), not a page.
    pub file: bool,
    /// The original, uncompressed.
    pub bytes: usize,
    /// The brotli copy, if it is smaller than the original.
    pub br: Option<usize>,
    /// The gzip copy, if it is smaller than the original.
    pub gz: Option<usize>,
}

/// One page [`export`] did not write, because it is not marked `.prerender()`.
#[derive(Debug)]
#[non_exhaustive]
pub struct Skipped {
    pub path: String,
    pub status: StatusCode,
    /// The size of the response body it rendered.
    pub bytes: usize,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let width = self
            .written
            .iter()
            .map(|written| written.path.len())
            .chain(self.skipped.iter().map(|page| page.path.len()))
            .max()
            .unwrap_or(0);
        let size =
            |name: &str, bytes: Option<usize>| bytes.map_or(String::new(), |bytes| format!(", {name} {bytes} B"));
        for written in &self.written {
            writeln!(
                f,
                "{:<width$}  exported  {} {} B{}{}",
                written.path,
                if written.file { "file" } else { "html" },
                written.bytes,
                size("br", written.br),
                size("gz", written.gz),
            )?;
        }
        for page in &self.skipped {
            writeln!(
                f,
                "{:<width$}  skipped   not .prerender(), rendered per request ({}, {} B)",
                page.path, page.status, page.bytes
            )?;
        }
        if let Some(bytes) = self.not_found_bytes {
            writeln!(f, "{NOT_FOUND_FILE:<width$}  exported  fallback {bytes} B")?;
        }
        Ok(())
    }
}

/// Why [`export`] failed. Nothing in the directory has been changed unless the error is
/// [`Error::Io`] while writing.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The directory is not empty and has no marker file from an earlier export.
    UnsafeDir(PathBuf),
    /// Required URLs that would be missing or have an empty HTML body.
    Incomplete(Vec<String>),
    /// The configured 404 template failed HTML or status validation.
    InvalidFallback(String),
    /// A page marked `.prerender()`, or a [`Routes::file`], answered something other than 200 OK.
    Status {
        path: String,
        status: StatusCode,
        /// It was named with [`Routes::file`], not marked `.prerender()`.
        file: bool,
    },
    /// A path that cannot name a file inside the directory.
    BadPath(String),
    /// A file that is also a page, or a folder of one, or two routes that write the same file.
    Clash(String),
    /// The file response would discard a policy or cookie.
    UnsupportedHeader {
        path: String,
        name: &'static str,
    },
    Io {
        path: PathBuf,
        error: io::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Incomplete(paths) => write!(f, "required exports missing or empty: {}", paths.join(", ")),
            Error::InvalidFallback(message) => write!(f, "404 fallback: {message}"),
            Error::UnsafeDir(dir) => write!(
                f,
                "refusing to export into {}: it is not empty and has no valid {MARKER_FILE} file. Export deletes everything in its directory; give it a new or empty one.",
                dir.display()
            ),
            Error::Status { path, status, file: false } => write!(
                f,
                "{path} is marked .prerender() but answered {status}. Only a page that always answers 200 OK can be exported; remove .prerender() from a page that can fail, redirect or 404."
            ),
            Error::Status { path, status, file: true } => write!(
                f,
                "{path} is exported as a file but answered {status}. Only a route that always answers 200 OK can be exported. A sitemap answers 503 when a page it checks fails to render; a route named with Routes::file can be removed from it."
            ),
            Error::BadPath(path) => write!(
                f,
                "{path:?} cannot be exported: a path must start with `/` and have no empty, `.` or `..` segment and no trailing `/`, and a file cannot be `/`."
            ),
            Error::Clash(path) => write!(
                f,
                "conflicting export paths: {path}. A file cannot also be a page, a directory or a reserved export file."
            ),
            Error::UnsupportedHeader { path, name } => write!(
                f,
                "{path} sets {name}, which an exported file cannot reproduce. Keep this route dynamic or apply the policy outside exported::serve."
            ),
            Error::Io { path, error } => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { error, .. } => Some(error),
            _ => None,
        }
    }
}

fn io(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |error| Error::Io { path: path.to_path_buf(), error }
}

/// Renders each of `routes` through `router`, in-process, and writes to `dir`: every
/// response marked [`Page::prerender`](crate::Page::prerender) as `<dir>/<path>/index.html`
/// (`/` is `<dir>/index.html`), and every [`Routes::file`] as `<dir><path>`
/// (`/robots.txt` is `<dir>/robots.txt`), each with a brotli copy (`.br`, best quality) and a
/// gzip copy (`.gz`, level 9) where that is smaller. Unmarked pages are skipped. Pass
/// `app::FIXED_PATHS`, every page URL without a path parameter, or [`Routes`] built from it.
///
/// Export refuses private or no-store responses, Set-Cookie and X-Robots-Tag. Keep private
/// routes dynamic and apply common policy outside file serving. The marker, page indexes
/// and compressed variants are reserved during output validation. An explicit
/// [`Routes::not_found`] or [`Routes::not_found_from_page`] template may come from a
/// `no-store` 404. The app retains responsibility for the outward cache policy.
/// When reusing an indexed 404 page, output names must also be distinct on
/// case-insensitive filesystems.
///
/// `dir` ends up holding this export and nothing else: if it exists, everything in it is
/// deleted first, but only if an earlier export wrote it (it has the marker file) or it is
/// empty. Everything is rendered before anything is deleted, so a failing page leaves the
/// previous export as it was.
///
/// Requests carry an extension that makes [`exported::serve`](crate::exported::serve) pass
/// them to the router, so exporting while an export directory is configured renders fresh
/// pages.
pub async fn export(router: Router, routes: impl Into<Routes>, dir: &Path) -> Result<Report, Error> {
    let routes = routes.into();
    check_dir(dir)?;
    let fallback = if let Some(NotFound { template, exported_page }) = &routes.not_found {
        if exported_page.is_none()
            && let Some(conflict) = routes.pages.iter().chain(&routes.files).find(|route| {
                route
                    .strip_prefix('/')
                    .and_then(|path| path.split('/').next())
                    .is_some_and(|name| name.eq_ignore_ascii_case(NOT_FOUND_FILE))
            })
        {
            return Err(Error::Clash(format!("{conflict} and the {NOT_FOUND_FILE} fallback")));
        }
        let mut request = html_request(template).map_err(Error::InvalidFallback)?;
        request.extensions_mut().insert(Bypass);
        let response = checked_html(&router, request, StatusCode::NOT_FOUND).await.map_err(Error::InvalidFallback)?;
        // A branded 404 can have no-store even when its body is a stable template.
        check_policy(template, &response, true)?;
        Some((exported_page.as_deref(), response.body))
    } else {
        None
    };

    let mut report = Report::default();
    // (url path, original file, is a file route, body, content type)
    let mut outputs: Vec<(String, PathBuf, bool, axum::body::Bytes, String)> = Vec::new();
    for path in &routes.pages {
        let target = page_dir(dir, path).ok_or_else(|| Error::BadPath(path.clone()))?;
        let response = render(&router, path).await?;
        let marked = response.extensions.get::<Prerender>().is_some();
        if !marked {
            report.skipped.push(Skipped { path: path.clone(), status: response.status, bytes: response.body.len() });
        } else if response.status != StatusCode::OK {
            return Err(Error::Status { path: path.clone(), status: response.status, file: false });
        } else {
            check_policy(path, &response, false)?;
            outputs.push((path.clone(), target.join("index.html"), false, response.body, String::new()));
        }
    }
    for path in &routes.files {
        let target = file_path(dir, path).ok_or_else(|| Error::BadPath(path.clone()))?;
        let folder = format!("{path}/");
        if let Some(page) = routes.pages.iter().find(|page| *page == path || page.starts_with(&folder)) {
            return Err(Error::Clash(format!("{path} and {page}")));
        }
        let response = render(&router, path).await?;
        if response.status != StatusCode::OK {
            return Err(Error::Status { path: path.clone(), status: response.status, file: true });
        }
        check_policy(path, &response, false)?;
        let content_type = content_type(&response);
        outputs.push((path.clone(), target, true, response.body, content_type));
    }
    // The well-known files, unnamed: written when the route marks its response `Prerender`. A
    // route that answers anything else (a `404`, a per-request `security.txt`, a sitemap with
    // `sitemap_extra`, a site's own unmarked route) is left rendered per request.
    for path in crate::crawl::WELL_KNOWN {
        let named = routes.files.iter().chain(&routes.pages).any(|named| named == path);
        if named {
            continue;
        }
        let target = file_path(dir, path).ok_or_else(|| Error::BadPath((*path).to_owned()))?;
        let response = render(&router, path).await?;
        if response.extensions.get::<Prerender>().is_none() {
            continue;
        }
        if response.status != StatusCode::OK {
            return Err(Error::Status { path: (*path).to_owned(), status: response.status, file: true });
        }
        check_policy(path, &response, false)?;
        let content_type = content_type(&response);
        outputs.push(((*path).to_owned(), target, true, response.body, content_type));
    }
    if let Some((Some(page), fallback_body)) = &fallback {
        let (_, _, _, body, _) = outputs
            .iter()
            .find(|(path, _, file, ..)| !file && path == page)
            .ok_or_else(|| Error::InvalidFallback(format!("{page} is not a prerendered page in this export")))?;
        if body != fallback_body {
            return Err(Error::InvalidFallback(format!("{page} HTML differs from the rendered 404")));
        }
    }
    // Reserve every possible output before deleting the last good export. Dir::open
    // treats any index.html as a page at its parent URL.
    let mut taken = HashMap::from([(dir.join(MARKER_FILE), MARKER_FILE)]);
    if matches!(fallback, Some((None, _))) {
        taken.insert(dir.join(NOT_FOUND_FILE), NOT_FOUND_FILE);
    }
    for (path, original, file, ..) in &outputs {
        if *file && original.file_name().is_some_and(|name| name.eq_ignore_ascii_case("index.html")) {
            return Err(Error::Clash(path.clone()));
        }
        for suffix in ["", ".br", ".gz"] {
            let mut name = original.as_os_str().to_owned();
            name.push(suffix);
            if let Some(other) = taken.insert(PathBuf::from(name), path.as_str()) {
                return Err(Error::Clash(format!("{other} and {path}")));
            }
        }
    }
    for (name, path) in &taken {
        for parent in name.ancestors().skip(1) {
            if let Some(other) = taken.get(parent) {
                return Err(Error::Clash(format!("{other} and {path}")));
            }
        }
    }
    if matches!(fallback, Some((Some(_), _))) {
        // An earlier write can determine a directory's spelling on a case-insensitive
        // filesystem. Check ancestors as well as files so the exact URL stays indexed.
        let mut spellings = HashMap::new();
        for name in taken.keys() {
            for component in name.ancestors().take_while(|component| *component != dir) {
                let key = component.as_os_str().to_ascii_lowercase();
                if let Some(previous) = spellings.insert(key, component)
                    && previous != component
                {
                    let previous = previous.strip_prefix(dir).expect("an output path");
                    let component = component.strip_prefix(dir).expect("an output path");
                    return Err(Error::Clash(format!("{} and {}", previous.display(), component.display())));
                }
            }
        }
    }

    if !routes.required.is_empty() {
        let planned: std::collections::HashSet<_> = outputs
            .iter()
            .filter(|(_, _, file, body, _)| *file || !body.is_empty())
            .map(|(path, ..)| path.as_str())
            .collect();
        let missing: Vec<_> = routes.required.into_iter().filter(|path| !planned.contains(path.as_str())).collect();
        if !missing.is_empty() {
            return Err(Error::Incomplete(missing));
        }
    }
    clear_dir(dir)?;
    let mut marker = String::from(MARKER_TEXT);
    marker.push('\n');
    for (path, _, file, _, content_type) in &outputs {
        if *file {
            marker.push_str(&format!("file\t{path}\t{content_type}\n"));
        }
    }
    let marker_path = dir.join(MARKER_FILE);
    fs::write(&marker_path, marker).map_err(io(&marker_path))?;
    for (path, original, file, body, _) in outputs {
        if let Some(parent) = original.parent() {
            fs::create_dir_all(parent).map_err(io(parent))?;
        }
        fs::write(&original, &body).map_err(io(&original))?;
        let mut written = Written { path, file, bytes: body.len(), br: None, gz: None };
        for (suffix, bytes) in [(".br", brotli(&body)), (".gz", gzip(&body))] {
            if bytes.len() < body.len() {
                let mut name = original.as_os_str().to_owned();
                name.push(suffix);
                let name = PathBuf::from(name);
                fs::write(&name, &bytes).map_err(io(&name))?;
                match suffix {
                    ".br" => written.br = Some(bytes.len()),
                    _ => written.gz = Some(bytes.len()),
                }
            }
        }
        report.written.push(written);
    }
    if let Some((None, body)) = fallback {
        let path = dir.join(NOT_FOUND_FILE);
        fs::write(&path, &body).map_err(io(&path))?;
        report.not_found_bytes = Some(body.len());
    }
    Ok(report)
}

fn check_policy(path: &str, response: &crate::Fetched, allow_no_store: bool) -> Result<(), Error> {
    let headers = &response.headers;
    for name in ["set-cookie", "x-robots-tag"] {
        if headers.contains_key(name) {
            return Err(Error::UnsupportedHeader { path: path.to_owned(), name });
        }
    }
    for value in headers.get_all(header::CACHE_CONTROL) {
        if value.to_str().map_or(true, |value| {
            value.split(',').any(|directive| {
                let name = directive.split('=').next().unwrap_or_default().trim();
                name.eq_ignore_ascii_case("private") || (!allow_no_store && name.eq_ignore_ascii_case("no-store"))
            })
        }) {
            return Err(Error::UnsupportedHeader { path: path.to_owned(), name: "cache-control" });
        }
    }
    Ok(())
}

fn content_type(response: &crate::Fetched) -> String {
    response
        .headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.contains(['\t', '\n']))
        .unwrap_or("application/octet-stream")
        .to_owned()
}

async fn render(router: &Router, path: &str) -> Result<crate::Fetched, Error> {
    let mut request = Request::get(path).body(Body::empty()).map_err(|_| Error::BadPath(path.to_owned()))?;
    request.extensions_mut().insert(Bypass);
    Ok(crate::fetch_request(router, request).await)
}

/// Fails unless `dir` is missing, empty, or has the marker file.
fn check_dir(dir: &Path) -> Result<(), Error> {
    let mut entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::Io { path: dir.to_path_buf(), error }),
    };
    if entries.next().is_some() && read_marker(dir).is_err() {
        return Err(Error::UnsafeDir(dir.to_path_buf()));
    }
    Ok(())
}

/// Creates `dir`, or deletes everything in it. Call [`check_dir`] first.
fn clear_dir(dir: &Path) -> Result<(), Error> {
    fs::create_dir_all(dir).map_err(io(dir))?;
    for entry in fs::read_dir(dir).map_err(io(dir))? {
        let path = entry.map_err(io(dir))?.path();
        let file_type = fs::symlink_metadata(&path).map_err(io(&path))?.file_type();
        if file_type.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) }.map_err(io(&path))?;
    }
    Ok(())
}

fn brotli(bytes: &[u8]) -> Vec<u8> {
    let mut writer = brotli::CompressorWriter::new(Vec::new(), 4096, BROTLI_QUALITY, BROTLI_WINDOW);
    writer.write_all(bytes).expect("writing to memory");
    writer.into_inner()
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(bytes).expect("writing to memory");
    encoder.finish().expect("writing to memory")
}
