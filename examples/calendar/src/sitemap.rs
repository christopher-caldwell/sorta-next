//! The sitemap: which pages search engines are told about, and how. The framework gives only
//! the paths (`app::FIXED_PATHS`); what a sitemap says about each is the site's, here, keyed
//! by path. Every fixed page is either in [`LISTED`] or in [`UNLISTED`]; a test checks both
//! ways, so a new page fails the tests until someone decides.

use axum::http::header;

use crate::constants::SITE_ORIGIN;

pub struct Entry {
    pub path: &'static str,
    pub changefreq: &'static str,
    pub priority: &'static str,
}

/// In the order the sitemap lists them.
pub const LISTED: &[Entry] = &[
    Entry { path: "/", changefreq: "weekly", priority: "1.0" },
    Entry { path: "/privacy", changefreq: "yearly", priority: "0.3" },
    Entry { path: "/sms-terms", changefreq: "yearly", priority: "0.3" },
];

/// Pages no search should list: `/manage` is reached from a booking email, and shows
/// nothing without its link's code. Read only by the test: the decision, written down.
#[cfg_attr(not(test), allow(dead_code))]
pub const UNLISTED: &[&str] = &["/manage"];

/// `GET /sitemap.xml`.
pub async fn sitemap() -> ([(header::HeaderName, &'static str); 1], String) {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for entry in LISTED {
        xml.push_str(&format!(
            "<url><loc>{SITE_ORIGIN}{}</loc><changefreq>{}</changefreq><priority>{}</priority></url>\n",
            entry.path, entry.changefreq, entry.priority
        ));
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], xml)
}
