//! Exact-path redirects for use inside a site's existing serving layer.

use std::{fmt, net::Ipv6Addr};

use axum::http::{Method, StatusCode, Uri};

/// The status of a read redirect.
#[derive(Clone, Copy, Debug)]
pub enum Status {
    Temporary,
    Permanent,
}

/// What to do with the request's raw query, including an empty query.
#[derive(Clone, Copy, Debug)]
pub enum Query {
    Preserve,
    Drop,
}

/// An exact source path, a destination, and explicit status and query policies.
#[derive(Clone, Copy, Debug)]
pub struct Rule<'a> {
    from: &'a str,
    to: &'a str,
    origin: Option<&'a str>,
    status: Status,
    query: Query,
}

impl<'a> Rule<'a> {
    /// Redirect to a page on the serving origin.
    pub const fn page(from: &'a str, to: &'a str, status: Status, query: Query) -> Self {
        Self { from, to, origin: None, status, query }
    }

    /// Redirect to a file on a distinct, app-trusted HTTP(S) origin.
    /// Both paths are origin-relative. The origin is configuration, never request data.
    pub const fn moved_file(from: &'a str, origin: &'a str, to: &'a str, status: Status, query: Query) -> Self {
        Self { from, to, origin: Some(origin), status, query }
    }
}

/// A redirect table validated once at site setup. Reads use exact, case-sensitive paths.
#[derive(Debug)]
pub struct Table<'a>(Box<[Rule<'a>]>);

impl<'a> Table<'a> {
    /// Validate rules against the site's live paths. The app can use generated fixed
    /// routes, app-owned checks for dynamic routes and files, or both.
    pub fn new(rules: impl IntoIterator<Item = Rule<'a>>, is_live: impl Fn(&str) -> bool) -> Result<Self, Error<'a>> {
        let rules: Box<[_]> = rules.into_iter().collect();
        for (index, rule) in rules.iter().enumerate() {
            let Rule { from, to, origin, .. } = *rule;
            if !valid_path(from) {
                return Err(Error::Source(from));
            }
            if !valid_path(to) {
                return Err(Error::Destination { from, to });
            }
            if rules[..index].iter().any(|earlier| earlier.from == from) {
                return Err(Error::Duplicate(from));
            }
            if let Some(origin) = origin {
                if !valid_origin(origin) {
                    return Err(Error::Origin { from, origin });
                }
            } else if rules.iter().any(|rule| rule.from == to) {
                return Err(Error::RedirectTarget { from, to });
            }
        }
        for &Rule { from, to, origin, .. } in &rules {
            if is_live(from) {
                return Err(Error::ShadowsLive(from));
            }
            if origin.is_none() && !is_live(to) {
                return Err(Error::MissingDestination { from, to });
            }
        }
        Ok(Self(rules))
    }

    /// Resolve a GET or HEAD using the URI's raw path and query. The site decides
    /// when to call this and how to handle any method or path that does not match.
    pub fn resolve(&self, method: &Method, uri: &Uri) -> Option<Resolved> {
        if !matches!(*method, Method::GET | Method::HEAD) {
            return None;
        }
        let rule = self.0.iter().find(|rule| rule.from == uri.path())?;
        let mut location = format!("{}{}", rule.origin.unwrap_or("").trim_end_matches('/'), rule.to);
        if let (Query::Preserve, Some(query)) = (rule.query, uri.query()) {
            location.push('?');
            location.push_str(query);
        }
        let status = match rule.status {
            Status::Temporary => StatusCode::TEMPORARY_REDIRECT,
            Status::Permanent => StatusCode::PERMANENT_REDIRECT,
        };
        Some(Resolved { status, location })
    }
}

/// Data for the site's response.
#[derive(Debug, PartialEq, Eq)]
pub struct Resolved {
    pub status: StatusCode,
    pub location: String,
}

/// A bad declaration, reported with the paths involved.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error<'a> {
    Source(&'a str),
    Destination { from: &'a str, to: &'a str },
    Origin { from: &'a str, origin: &'a str },
    Duplicate(&'a str),
    RedirectTarget { from: &'a str, to: &'a str },
    ShadowsLive(&'a str),
    MissingDestination { from: &'a str, to: &'a str },
}

impl fmt::Display for Error<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Source(from) => write!(f, "invalid redirect source path {from:?}"),
            Self::Destination { from, to } => write!(f, "redirect {from:?} has invalid destination path {to:?}"),
            Self::Origin { from, origin } => write!(f, "redirect {from:?} has invalid external origin {origin:?}"),
            Self::Duplicate(from) => write!(f, "duplicate redirect source {from:?}"),
            Self::RedirectTarget { from, to } => write!(f, "redirect {from:?} targets another redirect source {to:?}"),
            Self::ShadowsLive(from) => write!(f, "redirect {from:?} shadows a live path"),
            Self::MissingDestination { from, to } => write!(f, "redirect {from:?} targets unknown local path {to:?}"),
        }
    }
}

impl std::error::Error for Error<'_> {}

fn valid_path(path: &str) -> bool {
    if !path.starts_with('/') || path.starts_with("//") {
        return false;
    }
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            if !bytes.next().is_some_and(|b| b.is_ascii_hexdigit())
                || !bytes.next().is_some_and(|b| b.is_ascii_hexdigit())
            {
                return false;
            }
        } else if !byte.is_ascii_alphanumeric() && !b"/-._~!$&'()*+,;=:@".contains(&byte) {
            return false;
        }
    }
    // Browsers resolve these segments even when their dots are percent-encoded.
    !path.split('/').any(|segment| {
        matches!(segment, "." | "..")
            || (segment.contains('%')
                && matches!(segment.to_ascii_lowercase().replace("%2e", ".").as_str(), "." | ".."))
    })
}

fn valid_origin(origin: &str) -> bool {
    let origin = origin.strip_suffix('/').unwrap_or(origin);
    let Ok(uri) = origin.parse::<Uri>() else { return false };
    let Some(authority) = uri.authority() else { return false };
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || !origin.split_once("://").is_some_and(|(_, rest)| rest == authority.as_str())
        || authority.as_str().contains('@')
    {
        return false;
    }
    let host = authority.host();
    let port = &authority.as_str()[host.len()..];
    if !port.is_empty() && authority.port_u16().is_none() {
        return false;
    }
    if let Some(ip) = host.strip_prefix('[').and_then(|ip| ip.strip_suffix(']')) {
        return ip.parse::<Ipv6Addr>().is_ok();
    }
    host.strip_suffix('.').unwrap_or(host).split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Query::{Drop, Preserve};
    use Status::{Permanent, Temporary};

    #[test]
    fn exact_reads_preserve_raw_query_and_use_configured_status() {
        let table =
            Table::new([Rule::page("/old%20page", "/new", Temporary, Preserve)], |path| path == "/new").unwrap();
        for method in [Method::GET, Method::HEAD] {
            for query in ["", "?", "?a=%2f&a=%2F&x=a+b&x=a%20b&bare&&"] {
                let uri = format!("/old%20page{query}").parse().unwrap();
                assert_eq!(
                    table.resolve(&method, &uri),
                    Some(Resolved { status: StatusCode::TEMPORARY_REDIRECT, location: format!("/new{query}") })
                );
            }
        }
        for path in ["/Old%20page", "/old%20page/", "/old%20page/more", "/old%20page/index.html"] {
            assert_eq!(table.resolve(&Method::GET, &path.parse().unwrap()), None);
        }
        for method in [Method::POST, Method::OPTIONS, Method::PUT] {
            assert_eq!(table.resolve(&method, &"/old%20page".parse().unwrap()), None);
        }
    }

    #[test]
    fn files_use_only_the_configured_origin_and_either_query_policy() {
        let table = Table::new(
            [
                Rule::moved_file("/file", "https://assets.example:8443/", "/new/file", Permanent, Drop),
                Rule::moved_file("/other", "http://[::1]:4000", "/other", Permanent, Preserve),
                Rule::page("/home", "/", Permanent, Drop),
            ],
            |path| path == "/",
        )
        .unwrap();
        for (asked, target) in [
            ("https://request.example/file?a=1&a=2", "https://assets.example:8443/new/file"),
            ("/other?a=%2f&a=%2F", "http://[::1]:4000/other?a=%2f&a=%2F"),
            ("/home?a=1", "/"),
        ] {
            let answer = table.resolve(&Method::HEAD, &asked.parse().unwrap()).unwrap();
            assert_eq!(answer.status, StatusCode::PERMANENT_REDIRECT);
            assert_eq!(answer.location, target);
        }
    }

    #[test]
    fn rejects_bad_paths_in_either_position() {
        for path in [
            "",
            "relative",
            "https://evil.example/x",
            "//evil.example",
            "/\\evil.example",
            "/x?y",
            "/x#y",
            "/./x",
            "/a/../x",
            "/%2E/x",
            "/a/.%2e/",
            "/a/%2e%2E/",
            "/{slug}",
            "/a b",
            "/café",
            "/x\r\n",
            "/bad%",
            "/bad%2",
            "/bad%zz",
        ] {
            assert_eq!(
                Table::new([Rule::page(path, "/new", Permanent, Drop)], |_| false).unwrap_err(),
                Error::Source(path),
            );
            assert_eq!(
                Table::new([Rule::page("/old", path, Permanent, Drop)], |_| false).unwrap_err(),
                Error::Destination { from: "/old", to: path },
            );
            assert!(matches!(
                Table::new([Rule::moved_file("/old", "https://example.com", path, Permanent, Drop)], |_| false),
                Err(Error::Destination { .. })
            ));
        }
    }

    #[test]
    fn requires_an_explicit_origin_without_credentials_path_query_or_fragment() {
        for origin in [
            "",
            "file:///tmp",
            "//example.com",
            "https:///example.com",
            "https://",
            "https://example.com/x",
            "https://example.com//",
            "https://example.com?",
            "https://example.com#x",
            "https://user@example.com",
            "https://example.com:bad",
            "https://example.com:",
            "https://example.com:65536",
            "https://.",
            "http://[broken]",
        ] {
            let rule = Rule::moved_file("/old", origin, "/new", Permanent, Drop);
            assert_eq!(Table::new([rule], |_| false).unwrap_err(), Error::Origin { from: "/old", origin });
        }
    }

    #[test]
    fn rejects_duplicates_across_kinds_and_chains_or_cycles() {
        let page = Rule::page("/a", "/b", Permanent, Drop);
        let duplicate = Rule::moved_file("/a", "https://assets.example", "/new", Permanent, Drop);
        assert_eq!(Table::new([page, duplicate], |_| false).unwrap_err(), Error::Duplicate("/a"));
        let file = Rule::moved_file("/b", "https://assets.example", "/b", Permanent, Drop);
        for rules in [
            vec![Rule::page("/a", "/a", Permanent, Drop)],
            vec![page, Rule::page("/b", "/a", Permanent, Drop)],
            vec![page, Rule::page("/b", "/c", Permanent, Drop)],
            vec![page, file],
        ] {
            assert!(matches!(Table::new(rules, |_| true), Err(Error::RedirectTarget { .. })));
        }
    }

    #[test]
    fn checks_live_source_conflicts_and_local_destination_membership() {
        let page = Rule::page("/old", "/new", Permanent, Preserve);
        let file = Rule::moved_file("/old", "https://assets.example", "/new", Permanent, Drop);
        for rule in [page, file] {
            assert_eq!(Table::new([rule], |_| true).unwrap_err(), Error::ShadowsLive("/old"));
        }
        assert_eq!(Table::new([page], |_| false).unwrap_err(), Error::MissingDestination { from: "/old", to: "/new" });
        assert!(Table::new([file], |_| false).is_ok());
    }
}
