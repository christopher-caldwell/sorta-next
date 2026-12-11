//! Helpers for tests that write their pages and layouts as strings of HTML.
#![allow(dead_code)]

use sorta_next::{Layout, Markup, prelude::*};

/// HTML the test wrote and trusts, as a page's body or `head`.
pub fn raw(html: impl Into<String>) -> Raw<String> {
    Raw::dangerously_create(html.into())
}

/// What a layout was handed (its `children`, or `meta.head`) as a string, to build its output from.
pub fn html(markup: &Markup) -> String {
    markup.render().into_inner()
}

/// A layout whose output is the string `html`.
pub fn doc(html: String) -> Layout {
    Layout::new(raw(html))
}
