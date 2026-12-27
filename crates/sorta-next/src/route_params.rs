//! Validation shared by generated route builders and the app's concrete path list.

use std::fmt::{self, Write as _};

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The raw value cannot be used as one path segment.
    InvalidSegment(String),
    /// A generated URL is already a fixed page.
    FixedPath(String),
    /// More than one record produces the same URL.
    DuplicatePath(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSegment(segment) => write!(f, "{segment:?} is not a valid raw route segment"),
            Self::FixedPath(path) => write!(f, "generated path {path:?} is already a fixed page"),
            Self::DuplicatePath(path) => write!(f, "more than one record generates path {path:?}"),
        }
    }
}

impl std::error::Error for Error {}

/// Collects paths from one or more builders, sorted by URL. Returns an error on an invalid
/// record or a duplicate URL. Run before exporting or publishing the collected paths.
pub fn collect_paths(paths: impl IntoIterator<Item = Result<String, Error>>) -> Result<Vec<String>, Error> {
    let mut paths: Vec<_> = paths.into_iter().collect::<Result<_, _>>()?;
    paths.sort_unstable();
    if let Some(pair) = paths.windows(2).find(|pair| pair[0] == pair[1]) {
        return Err(Error::DuplicatePath(pair[0].clone()));
    }
    Ok(paths)
}

#[doc(hidden)]
pub fn build(prefix: &str, suffix: &str, segment: &str, fixed_paths: &[&str]) -> Result<String, Error> {
    if matches!(segment, "" | "." | "..") || segment.contains(['/', '\\']) {
        return Err(Error::InvalidSegment(segment.into()));
    }
    let mut path = String::with_capacity(prefix.len() + segment.len() + suffix.len());
    path.push_str(prefix);
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            path.push(char::from(byte));
        } else {
            write!(path, "%{byte:02X}").unwrap();
        }
    }
    path.push_str(suffix);
    if fixed_paths.binary_search(&path.as_str()).is_ok() {
        return Err(Error::FixedPath(path));
    }
    Ok(path)
}
