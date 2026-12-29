//! Serving what `<site> export <dir>` wrote to files: the `.prerender()` pages, and any extra
//! routes the export was asked for (`robots.txt`, a sitemap, `security.txt`).
//!
//! ```ignore
//! let router = app::router().with_state(state).layer(sorta_next::compression());
//! let router = match std::env::var_os("SORTA_NEXT_EXPORT_DIR") {
//!     Some(dir) => sorta_next::exported::serve(router, dir),
//!     None => router,
//! };
//! ```
//!
//! [`serve`] reads the directory once, at startup. A GET or HEAD for an exported path is
//! answered from the file; every other request, and every path that was not exported, goes to
//! the router as if this layer were not there. Restart the server after a new export: the
//! directory is not read again.
//!
//! A site that wants a log line saying which mode is on, or an error to handle instead of a
//! panic, opens the directory itself with [`Dir::open`] and serves it with [`Dir::serve`].
//!
//! On disk, the page for `/a/b` is `<dir>/a/b/index.html`, with `index.html.br` and
//! `index.html.gz` beside it; `/` is `<dir>/index.html`. An extra route `/robots.txt` is
//! `<dir>/robots.txt`, with `.br` and `.gz` copies where they are smaller. What the export
//! wrote, and with which content type, is listed in the marker file `.sorta-next-export`.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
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
pub(crate) const MARKER_FILE: &str = ".sorta-next-export";

/// What the marker file says first. The lines after it, `file<TAB>/path<TAB>content-type`,
/// are the extra routes the export wrote.
pub(crate) const MARKER_TEXT: &str =
    "Written by `<site> export`. The next export deletes everything in this directory.";

pub(crate) fn read_marker(dir: &Path) -> io::Result<String> {
    let path = dir.join(MARKER_FILE);
    if fs::symlink_metadata(&path)?.is_file() {
        let marker = fs::read_to_string(path)?;
        if marker.lines().next() == Some(MARKER_TEXT) {
            return Ok(marker);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, format!("invalid {MARKER_FILE} file")))
}

/// The content type of an exported page.
const HTML: &str = "text/html; charset=utf-8";

/// The response extension on every response answered from an exported file, so later layers
/// can tell it from a rendered one. Such responses also carry [`Precompressed`].
#[derive(Clone, Copy, Debug)]
pub struct Exported;

/// The response extension on the router's answer to a GET or HEAD whose path is in the index
/// but whose file could not be read (removed or unreadable since [`Dir::open`]). The answer
/// itself is unchanged. Such a response never carries [`Exported`].
#[derive(Clone, Copy, Debug)]
pub struct ExportReadFailed;

/// A request extension that sends the request to the router even when its path is exported.
/// `sorta_next::export` sets it, so exporting never reads the previous export.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bypass;

/// The canonical form of a URL path, as the index keys it, or `None` if it is not a path an
/// exported page can have: it must start with `/`, and have no empty, `.` or `..` segment,
/// no trailing `/` (other than `/` itself), and no `\` or NUL. The query string is not part
/// of the path. Such a path names a directory inside the export directory and nothing else.
pub(crate) fn key(path: &str) -> Option<&str> {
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
pub(crate) fn page_dir(dir: &Path, path: &str) -> Option<PathBuf> {
    let path = key(path)?;
    let mut out = dir.to_path_buf();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        out.push(segment);
    }
    Some(out)
}

/// One stored encoding of a page or file.
#[derive(Clone, Debug)]
struct File {
    /// `br`, `gzip`, or `None` for the original.
    encoding: Option<&'static str>,
    path: PathBuf,
    etag: HeaderValue,
    last_modified: HeaderValue,
    /// The modification time to whole seconds, as `Last-Modified` gives it.
    modified: SystemTime,
}

/// The stored files of one exported URL: the original, and whichever of its brotli and gzip
/// copies exist.
#[derive(Clone, Debug)]
struct Entry {
    content_type: HeaderValue,
    empty_page: bool,
    /// Best first: brotli, gzip, then the original, which is always present.
    files: Vec<File>,
}

impl Entry {
    /// Reads the metadata (not the contents) of `original` and its `.br` and `.gz` copies.
    /// `Ok(None)` if there is no `original`. Symbolic links are not followed.
    fn from_files(original: &Path, content_type: &str) -> io::Result<Option<Self>> {
        let Ok(content_type) = HeaderValue::from_str(content_type) else {
            return Err(io::Error::other(format!("{content_type:?} is not a content type")));
        };
        let with = |suffix: &str| {
            let mut name = original.as_os_str().to_owned();
            name.push(suffix);
            PathBuf::from(name)
        };
        let mut files = Vec::new();
        let mut empty_page = false;
        for (path, encoding, tag) in
            [(with(".br"), Some("br"), "br"), (with(".gz"), Some("gzip"), "gz"), (original.to_path_buf(), None, "id")]
        {
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.is_file() => metadata,
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if encoding.is_none() {
                empty_page = original.ends_with("index.html") && metadata.len() == 0;
            }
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
        Ok(files.last().is_some_and(|file| file.encoding.is_none()).then_some(Self { content_type, empty_page, files }))
    }

    /// The best file the client accepts: brotli, then gzip, then the original. The original
    /// is the answer even when the client refuses `identity`.
    fn choose(&self, accept_encoding: &str) -> &File {
        self.files
            .iter()
            .find(|file| negotiate::accepts(accept_encoding, file.encoding.unwrap_or("identity")))
            .unwrap_or_else(|| self.files.last().expect("an entry always has its original"))
    }
}

/// An export directory, read: the URL paths it answers, and the files behind them. Open it
/// with [`Dir::open`], then [`serve`](Dir::serve) a router with it; [`serve`] is both in one
/// call that panics at startup if the directory is not usable.
#[derive(Clone, Debug)]
pub struct Dir {
    path: PathBuf,
    entries: Arc<HashMap<String, Arc<Entry>>>,
}

impl Dir {
    /// Reads `dir`: every page (a directory holding an `index.html`) and every extra route
    /// the export listed in its marker file. Symbolic links are not followed.
    ///
    /// Fails, naming `dir`, if it does not exist (a configured export that was never run, or a
    /// wrong path), cannot be read, or was not written by an export: it has no
    /// `.sorta-next-export` file, and serving it would serve whatever HTML it holds.
    pub fn open(dir: impl AsRef<Path>) -> io::Result<Self> {
        let dir = dir.as_ref();
        let located = |error: io::Error| io::Error::new(error.kind(), format!("{}: {error}", dir.display()));
        let marker = match read_marker(dir) {
            Ok(marker) => marker,
            Err(error) if error.kind() == io::ErrorKind::NotFound && !dir.exists() => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "the export directory {0} does not exist. Run `<site> export {0}` first, or leave the export directory unset (SORTA_NEXT_EXPORT_DIR in the example sites) to render every page.",
                        dir.display()
                    ),
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::other(format!(
                    "{} is not an export directory: it has no {MARKER_FILE} file. Point it at the directory `<site> export <dir>` wrote.",
                    dir.display()
                )));
            }
            Err(error) => return Err(located(error)),
        };
        let mut entries = HashMap::new();
        let mut pending = vec![(dir.to_path_buf(), String::from("/"))];
        while let Some((page_dir, path)) = pending.pop() {
            if let Some(entry) = Entry::from_files(&page_dir.join("index.html"), HTML).map_err(located)? {
                entries.insert(path.clone(), Arc::new(entry));
            }
            for child in fs::read_dir(&page_dir).map_err(located)? {
                let child = child.map_err(located)?;
                if !child.file_type().map_err(located)?.is_dir() {
                    continue;
                }
                let Some(name) = child.file_name().to_str().map(str::to_owned) else { continue };
                let child_path = if path == "/" { format!("/{name}") } else { format!("{path}/{name}") };
                if key(&child_path).is_some() {
                    pending.push((child.path(), child_path));
                }
            }
        }
        for line in marker.lines().skip(1) {
            let mut fields = line.split('\t');
            let (Some("file"), Some(path), Some(content_type)) = (fields.next(), fields.next(), fields.next()) else {
                continue;
            };
            let Some(original) = file_path(dir, path) else { continue };
            if let Some(entry) = Entry::from_files(&original, content_type).map_err(located)? {
                entries.insert(path.to_owned(), Arc::new(entry));
            }
        }
        Ok(Self { path: dir.to_path_buf(), entries: Arc::new(entries) })
    }

    /// The directory this was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The indexed identity file for an exported URL, if present. Use this when
    /// another serving layer needs the same artifact, such as a branded 404.
    pub fn original_file(&self, path: &str) -> Option<&Path> {
        let entry = self.entries.get(path)?;
        entry.files.last().map(|file| file.path.as_path())
    }

    /// The URL paths it answers, sorted: pages and extra routes.
    pub fn paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.entries.keys().cloned().collect();
        paths.sort();
        paths
    }

    /// Checks the index built by [`open`](Self::open) before serving. Lists every missing
    /// page or extra file and zero-byte page in one error. Pass exact URL paths, omitting dynamic routes.
    /// This does not read the files again or require compressed copies.
    ///
    /// ```no_run
    /// # fn main() -> std::io::Result<()> {
    /// let dir = sorta_next::exported::Dir::open("public")?;
    /// dir.require_paths(["/", "/about", "/robots.txt"])?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn require_paths(&self, paths: impl IntoIterator<Item = impl AsRef<str>>) -> io::Result<()> {
        let mut missing = Vec::new();
        let mut empty = Vec::new();
        for path in paths {
            let path = path.as_ref();
            match self.entries.get(path) {
                None => missing.push(path.to_owned()),
                Some(entry) if entry.empty_page => empty.push(path.to_owned()),
                Some(_) => {}
            }
        }
        if missing.is_empty() && empty.is_empty() {
            return Ok(());
        }
        let mut errors = Vec::new();
        if !missing.is_empty() {
            errors.push(format!("export is missing required URLs: {}", missing.join(", ")));
        }
        if !empty.is_empty() {
            errors.push(format!("empty required pages: {}", empty.join(", ")));
        }
        let kind = if missing.is_empty() { io::ErrorKind::InvalidData } else { io::ErrorKind::NotFound };
        Err(io::Error::new(kind, format!("{}: {}", self.path.display(), errors.join("; "))))
    }

    /// How many URL paths it answers.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `router`, with GET and HEAD for every exported path answered from its file, and
    /// everything else (other methods, paths not exported) sent to `router`. In development,
    /// do not call it: every page renders.
    pub fn serve(self, router: Router) -> Router {
        router.layer(axum::middleware::from_fn_with_state(self, answer))
    }
}

/// The original file of an extra route `path` under `dir`: `dir/robots.txt` for `/robots.txt`.
/// `None` for `/` (a page's) and for any path [`key`] rejects.
pub(crate) fn file_path(dir: &Path, path: &str) -> Option<PathBuf> {
    (path != "/").then(|| page_dir(dir, path)).flatten()
}

/// [`Dir::open`] then [`Dir::serve`]: answers GET and HEAD for everything exported to `dir`
/// from its files, and sends everything else to `router`. Panics at startup, naming `dir`, if
/// it does not exist, cannot be read, or was not written by an export.
pub fn serve(router: Router, dir: impl AsRef<Path>) -> Router {
    match Dir::open(dir) {
        Ok(dir) => dir.serve(router),
        Err(error) => panic!("sorta_next::exported::serve: {error}"),
    }
}

async fn answer(State(dir): State<Dir>, request: Request, next: Next) -> Response {
    let method = request.method();
    if !(method == Method::GET || method == Method::HEAD) || request.extensions().get::<Bypass>().is_some() {
        return next.run(request).await;
    }
    let Some(entry) = key(request.uri().path()).and_then(|path| dir.entries.get(path)).cloned() else {
        return next.run(request).await;
    };
    let headers = request.headers();
    let file = entry.choose(negotiate::accept_encoding(headers));

    let mut response = if not_modified(headers, file) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        // Read even for HEAD, so a file removed since startup falls back to rendering.
        let Ok(bytes) = tokio::fs::read(&file.path).await else {
            let mut response = next.run(request).await;
            response.extensions_mut().insert(ExportReadFailed);
            return response;
        };
        let length = bytes.len();
        let body = if request.method() == Method::HEAD { Body::empty() } else { Body::from(bytes) };
        let mut response = Response::new(body);
        let headers = response.headers_mut();
        headers.insert(header::CONTENT_TYPE, entry.content_type.clone());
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

    #[tokio::test]
    async fn a_bypassing_request_reads_no_file_so_reports_no_failure() {
        use tower::ServiceExt as _;

        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(MARKER_FILE), MARKER_TEXT).unwrap();
        fs::write(dir.path().join("index.html"), "file").unwrap();
        let router =
            Dir::open(dir.path()).unwrap().serve(Router::new().route("/", axum::routing::get(|| async { "rendered" })));
        fs::remove_file(dir.path().join("index.html")).unwrap();

        let mut request = Request::new(Body::empty());
        request.extensions_mut().insert(Bypass);
        let response = router.oneshot(request).await.unwrap();
        assert!(response.extensions().get::<ExportReadFailed>().is_none());
    }

    #[test]
    fn page_dir_stays_inside() {
        let dir = Path::new("/export");
        assert_eq!(page_dir(dir, "/"), Some(PathBuf::from("/export")));
        assert_eq!(page_dir(dir, "/a/b"), Some(PathBuf::from("/export/a/b")));
        assert_eq!(page_dir(dir, "/../etc"), None);
    }
}
