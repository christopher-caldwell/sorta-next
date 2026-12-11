//! Writing `.prerender()` pages to files at build time: the `export` feature.
//!
//! A site wires it as a subcommand in `main.rs`, `<site> export <dir>`:
//!
//! ```ignore
//! match sorta_next::export::export(router(), app::FIXED_PATHS, Path::new(&dir)).await {
//!     Ok(report) => print!("{report}"),
//!     Err(error) => { eprintln!("export: {error}"); std::process::exit(1) }
//! }
//! ```
//!
//! and serves the result with [`sorta_next::exported::serve`](crate::exported::serve).

use std::{
    fmt, fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};

use crate::{
    Prerender,
    exported::{Bypass, MARKER_FILE, page_dir},
};

/// Brotli's best quality, and its largest window (4 MiB) that common decoders accept.
const BROTLI_QUALITY: u32 = 11;
const BROTLI_WINDOW: u32 = 22;

/// What [`export`] did, one entry per path asked for. Its `Display` prints one line per page.
#[derive(Debug, Default)]
pub struct Report {
    /// Pages written, in the order asked for.
    pub written: Vec<Written>,
    /// Pages not marked `.prerender()`: they stay rendered per request.
    pub skipped: Vec<Skipped>,
}

/// One page [`export`] wrote, with the size of each file in bytes.
#[derive(Debug)]
pub struct Written {
    pub path: String,
    pub html: usize,
    pub br: usize,
    pub gz: usize,
}

/// One page [`export`] did not write, because it is not marked `.prerender()`.
#[derive(Debug)]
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
            .map(|page| page.path.len())
            .chain(self.skipped.iter().map(|page| page.path.len()))
            .max()
            .unwrap_or(0);
        for page in &self.written {
            writeln!(f, "{:<width$}  exported  html {} B, br {} B, gz {} B", page.path, page.html, page.br, page.gz)?;
        }
        for page in &self.skipped {
            writeln!(
                f,
                "{:<width$}  skipped   not .prerender(), rendered per request ({}, {} B)",
                page.path, page.status, page.bytes
            )?;
        }
        Ok(())
    }
}

/// Why [`export`] failed. Nothing in the directory has been changed unless the error is
/// [`Error::Io`] while writing.
#[derive(Debug)]
pub enum Error {
    /// The directory is not empty and has no marker file from an earlier export.
    UnsafeDir(PathBuf),
    /// A page marked `.prerender()` answered something other than 200 OK.
    Status {
        path: String,
        status: StatusCode,
    },
    /// A path that cannot name a file inside the directory.
    BadPath(String),
    Io {
        path: PathBuf,
        error: io::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnsafeDir(dir) => write!(
                f,
                "refusing to export into {}: it is not empty and has no {MARKER_FILE} file, so no earlier export wrote it. Export deletes everything in its directory; give it a new or empty one.",
                dir.display()
            ),
            Error::Status { path, status } => write!(
                f,
                "{path} is marked .prerender() but answered {status}. Only a page that always answers 200 OK can be exported; remove .prerender() from a page that can fail, redirect or 404."
            ),
            Error::BadPath(path) => write!(
                f,
                "{path:?} cannot be exported: a path must start with `/` and have no empty, `.` or `..` segment and no trailing `/`."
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

/// Renders each of `paths` through `router`, in-process, and writes every response marked
/// [`Page::prerender`](crate::Page::prerender) to `dir`: `<dir>/<path>/index.html` (`/` is
/// `<dir>/index.html`), plus `index.html.br` (brotli, best quality) and `index.html.gz`
/// (gzip level 9). Unmarked responses are skipped. Pass `app::FIXED_PATHS`: every page URL
/// without a path parameter.
///
/// `dir` ends up holding this export and nothing else: if it exists, everything in it is
/// deleted first, but only if an earlier export wrote it (it has the marker file
/// [`MARKER_FILE`]) or it is empty. Every page is rendered before anything is deleted, so a
/// failing page leaves the previous export as it was.
///
/// Requests carry an extension that makes [`exported::serve`](crate::exported::serve) pass
/// them to the router, so exporting while an export directory is configured renders fresh
/// pages.
pub async fn export(router: Router, paths: &[&str], dir: &Path) -> Result<Report, Error> {
    check_dir(dir)?;

    let mut report = Report::default();
    let mut pages = Vec::new();
    for &path in paths {
        let target = page_dir(dir, path).ok_or_else(|| Error::BadPath(path.to_owned()))?;
        let mut request = Request::get(path).body(Body::empty()).map_err(|_| Error::BadPath(path.to_owned()))?;
        request.extensions_mut().insert(Bypass);
        let response = crate::fetch_request(&router, request).await;
        let (marked, status, body) = (response.extensions.get::<Prerender>().is_some(), response.status, response.body);
        if !marked {
            report.skipped.push(Skipped { path: path.to_owned(), status, bytes: body.len() });
        } else if status != StatusCode::OK {
            return Err(Error::Status { path: path.to_owned(), status });
        } else {
            pages.push((path, target, body));
        }
    }

    clear_dir(dir)?;
    let marker = dir.join(MARKER_FILE);
    fs::write(&marker, "Written by `<site> export`. The next export deletes everything in this directory.\n")
        .map_err(io(&marker))?;
    for (path, target, html) in pages {
        fs::create_dir_all(&target).map_err(io(&target))?;
        let br = brotli(&html);
        let gz = gzip(&html);
        for (name, bytes) in [("index.html", &html[..]), ("index.html.br", &br), ("index.html.gz", &gz)] {
            let file = target.join(name);
            fs::write(&file, bytes).map_err(io(&file))?;
        }
        report.written.push(Written { path: path.to_owned(), html: html.len(), br: br.len(), gz: gz.len() });
    }
    Ok(report)
}

/// Fails unless `dir` is missing, empty, or has the marker file.
fn check_dir(dir: &Path) -> Result<(), Error> {
    let mut entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(Error::Io { path: dir.to_path_buf(), error }),
    };
    if entries.next().is_some() && !dir.join(MARKER_FILE).is_file() {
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
