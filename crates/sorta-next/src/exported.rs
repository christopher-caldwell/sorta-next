//! Serving pages that `<site> export <dir>` wrote to files.
//!
//! ```ignore
//! let router = app::router().with_state(state).layer(sorta_next::compression());
//! let router = match std::env::var_os("SORTA_NEXT_EXPORT_DIR") {
//!     Some(dir) => sorta_next::exported::serve(router, dir),
//!     None => router,
//! };
//! ```
//!
//! [`serve`] scans the directory once, at startup, into an [`Index`] of URL paths. A GET or
//! HEAD for an indexed path is answered from the file; every other request, and every path
//! that was not exported, goes to the router as if this layer were not there. Restart the
//! server after a new export: the index is not rescanned.
//!
//! On disk, the page for `/a/b` is `<dir>/a/b/index.html`, with `index.html.br` and
//! `index.html.gz` beside it; `/` is `<dir>/index.html`. [`page_dir`] maps one to the other.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    time::SystemTime,
};

use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{Precompressed, negotiate};

/// The file a previous export leaves in the export directory's root. `sorta_next::export` only
/// empties a directory that has it, and [`serve`] only serves one that has it.
pub const MARKER_FILE: &str = ".sorta-next-export";

/// The response extension on every response answered from an exported file, so later layers
/// can tell it from a rendered one. Such responses also carry [`Precompressed`].
#[derive(Clone, Copy, Debug)]
pub struct Exported;

/// A request extension that sends the request to the router even when its path is exported.
/// `sorta_next::export` sets it, so exporting never reads the previous export.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bypass;

/// The canonical form of a URL path, as the index keys it, or `None` if it is not a path an
/// exported page can have: it must start with `/`, and have no empty, `.` or `..` segment,
/// no trailing `/` (other than `/` itself), and no `\` or NUL. The query string is not part
/// of the path. Such a path names a directory inside the export directory and nothing else.
pub fn key(path: &str) -> Option<&str> {
    if path == "/" {
        return Some(path);
    }
    let rest = path.strip_prefix('/')?;
    let safe = rest.split('/').all(|segment| !matches!(segment, "" | "." | "..") && !segment.contains(['\\', '\0']));
    safe.then_some(path)
}

/// The directory that holds the exported files for URL `path` under `dir`: `dir` itself for
/// `/`, `dir/a/b` for `/a/b`. `None` if [`key`] rejects the path, so the result never
/// leaves `dir`.
pub fn page_dir(dir: &Path, path: &str) -> Option<PathBuf> {
    let path = key(path)?;
    let mut out = dir.to_path_buf();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        out.push(segment);
    }
    Some(out)
}

/// One stored encoding of a page.
#[derive(Clone, Debug)]
struct File {
    /// `br`, `gzip`, or `None` for the HTML itself.
    encoding: Option<&'static str>,
    path: PathBuf,
    etag: HeaderValue,
    last_modified: HeaderValue,
    /// The modification time to whole seconds, as `Last-Modified` gives it.
    modified: SystemTime,
}

/// The stored files of one exported page: the HTML, and whichever of its brotli and gzip
/// copies exist.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Best first: brotli, gzip, then the HTML itself, which is always present.
    files: Vec<File>,
}

impl Entry {
    /// Reads the metadata (not the contents) of `index.html`, `index.html.br` and
    /// `index.html.gz` in `page_dir`. `Ok(None)` if there is no `index.html`. Symbolic links
    /// are not followed.
    pub fn from_dir(page_dir: &Path) -> io::Result<Option<Self>> {
        let mut files = Vec::new();
        for (name, encoding, tag) in
            [("index.html.br", Some("br"), "br"), ("index.html.gz", Some("gzip"), "gz"), ("index.html", None, "html")]
        {
            let path = page_dir.join(name);
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_file() => metadata,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let modified = metadata.modified()?;
            let since_epoch = modified.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
            let nanos = since_epoch.as_nanos();
            // Strong, and different per encoding: size and modification time, as nginx does.
            let etag = format!("\"{:x}-{nanos:x}-{tag}\"", metadata.len());
            files.push(File {
                encoding,
                path,
                etag: HeaderValue::from_str(&etag).expect("hex digits are a valid header"),
                last_modified: HeaderValue::from_str(&httpdate::fmt_http_date(modified))
                    .expect("an HTTP date is a valid header"),
                modified: SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(since_epoch.as_secs()),
            });
        }
        Ok(files.last().is_some_and(|file| file.encoding.is_none()).then_some(Self { files }))
    }

    /// The best file the client accepts: brotli, then gzip, then the HTML itself. The HTML
    /// is the answer even when the client refuses `identity`.
    fn choose(&self, accept_encoding: &str) -> &File {
        self.files
            .iter()
            .find(|file| negotiate::accepts(accept_encoding, file.encoding.unwrap_or("identity")))
            .unwrap_or_else(|| self.files.last().expect("an entry always has its HTML"))
    }
}

/// The exported pages a server knows, by URL path. Built once by [`Index::scan`]; cheap to
/// clone (clones share one map). [`Index::insert`] adds a page at runtime, for a cache that
/// writes pages on demand in the same layout.
#[derive(Clone, Debug, Default)]
pub struct Index {
    pages: Arc<RwLock<HashMap<String, Arc<Entry>>>>,
}

impl Index {
    /// Every exported page under `dir`: each directory holding an `index.html`, keyed by its
    /// URL path. An empty index if `dir` does not exist. Symbolic links are not followed.
    ///
    /// Fails if `dir` exists, is not empty, and has no [`MARKER_FILE`]: it was not written by
    /// an export, and serving it would serve whatever HTML it holds.
    pub fn scan(dir: &Path) -> io::Result<Self> {
        let index = Self::default();
        let mut entries = match fs::read_dir(dir) {
            Ok(entries) => entries.peekable(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(index),
            Err(error) => return Err(error),
        };
        if entries.peek().is_some() && !dir.join(MARKER_FILE).is_file() {
            return Err(io::Error::other(format!(
                "{} is not an export directory: it has no {MARKER_FILE} file. Point it at the directory `<site> export <dir>` wrote.",
                dir.display()
            )));
        }
        let mut pending = vec![(dir.to_path_buf(), String::from("/"))];
        while let Some((page_dir, path)) = pending.pop() {
            if let Some(entry) = Entry::from_dir(&page_dir)? {
                index.insert(&path, entry);
            }
            for child in fs::read_dir(&page_dir)? {
                let child = child?;
                if !child.file_type()?.is_dir() {
                    continue;
                }
                let Some(name) = child.file_name().to_str().map(str::to_owned) else { continue };
                let child_path = if path == "/" { format!("/{name}") } else { format!("{path}/{name}") };
                if key(&child_path).is_some() {
                    pending.push((child.path(), child_path));
                }
            }
        }
        Ok(index)
    }

    /// Adds or replaces the page at URL `path`. Returns `false`, and adds nothing, if [`key`]
    /// rejects the path.
    pub fn insert(&self, path: &str, entry: Entry) -> bool {
        let Some(path) = key(path) else { return false };
        self.pages.write().expect("the index lock is never poisoned").insert(path.to_owned(), Arc::new(entry));
        true
    }

    /// The page exported at URL `path` (no query string), if any.
    pub fn get(&self, path: &str) -> Option<Arc<Entry>> {
        self.pages.read().expect("the index lock is never poisoned").get(key(path)?).cloned()
    }

    /// The exported URL paths, sorted.
    pub fn paths(&self) -> Vec<String> {
        let mut paths: Vec<String> =
            self.pages.read().expect("the index lock is never poisoned").keys().cloned().collect();
        paths.sort();
        paths
    }

    pub fn len(&self) -> usize {
        self.pages.read().expect("the index lock is never poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Answers GET and HEAD for every page exported to `dir` from its files, and sends
/// everything else to `router`: other methods (a page's `post` handler still runs) and
/// paths that were not exported. In development, do not call it: every page renders.
///
/// `dir` is scanned once, now. Panics at startup, naming `dir`, if it does not exist (a
/// configured export that was never run, or a wrong path), cannot be read, or was not
/// written by an export (see [`Index::scan`]).
pub fn serve(router: Router, dir: impl AsRef<Path>) -> Router {
    let dir = dir.as_ref();
    if !dir.exists() {
        panic!(
            "sorta_next::exported::serve: the export directory {} does not exist. Run `<site> export {}` first, or leave the export directory unset (SORTA_NEXT_EXPORT_DIR in the example sites) to render every page.",
            dir.display(),
            dir.display()
        );
    }
    match Index::scan(dir) {
        Ok(index) => serve_index(router, index),
        Err(error) => panic!("sorta_next::exported::serve: cannot use {}: {error}", dir.display()),
    }
}

/// [`serve`] with an index you built or keep adding to.
pub fn serve_index(router: Router, index: Index) -> Router {
    router.layer(axum::middleware::from_fn_with_state(index, answer))
}

async fn answer(State(index): State<Index>, request: Request, next: Next) -> Response {
    let method = request.method();
    if !(method == Method::GET || method == Method::HEAD) || request.extensions().get::<Bypass>().is_some() {
        return next.run(request).await;
    }
    let Some(entry) = index.get(request.uri().path()) else {
        return next.run(request).await;
    };
    let headers = request.headers();
    let file = entry.choose(negotiate::accept_encoding(headers));

    let mut response = if not_modified(headers, file) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        // Read even for HEAD, so a file removed since startup falls back to rendering.
        let Ok(bytes) = tokio::fs::read(&file.path).await else {
            return next.run(request).await;
        };
        let length = bytes.len();
        let body = if request.method() == Method::HEAD { Body::empty() } else { Body::from(bytes) };
        let mut response = Response::new(body);
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
        headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
        if let Some(encoding) = file.encoding {
            headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static(encoding));
        }
        response
    };
    let headers = response.headers_mut();
    headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    headers.insert(header::ETAG, file.etag.clone());
    headers.insert(header::LAST_MODIFIED, file.last_modified.clone());
    response.extensions_mut().insert(Exported);
    response.extensions_mut().insert(Precompressed);
    response
}

/// `If-None-Match` matches the file's ETag, or, when there is no `If-None-Match` (RFC 9110
/// says to ignore `If-Modified-Since` then), the file is no newer than `If-Modified-Since`.
fn not_modified(headers: &HeaderMap, file: &File) -> bool {
    if headers.contains_key(header::IF_NONE_MATCH) {
        return negotiate::if_none_match(headers, &file.etag);
    }
    headers
        .get(header::IF_MODIFIED_SINCE)
        .and_then(|value| httpdate::parse_http_date(value.to_str().ok()?).ok())
        .is_some_and(|since| file.modified <= since)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_safe_paths_only() {
        for good in ["/", "/a", "/a/b", "/sms-terms", "/caf%C3%A9"] {
            assert_eq!(key(good), Some(good));
        }
        for bad in ["", "a", "//", "/a/", "/a//b", "/..", "/a/../b", "/./a", "/a\\b", "/a\0"] {
            assert_eq!(key(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn page_dir_stays_inside() {
        let dir = Path::new("/export");
        assert_eq!(page_dir(dir, "/"), Some(PathBuf::from("/export")));
        assert_eq!(page_dir(dir, "/a/b"), Some(PathBuf::from("/export/a/b")));
        assert_eq!(page_dir(dir, "/../etc"), None);
    }
}
