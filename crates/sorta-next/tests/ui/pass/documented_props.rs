// Doc comments on props: moved off the function (rustc rejects them there) onto the setters.
#![deny(missing_docs)]
//! A crate that must document everything public.

use sorta_next::prelude::*;

/// A card.
#[component]
pub fn card<'a>(
    /// The heading.
    title: &'a str,
    /// Where the card links to, if anywhere.
    href: Option<&'a str>,
    /// Smaller padding.
    #[default]
    compact: bool,
    /// A ninth argument is fine: `too_many_arguments` is allowed on components.
    a: u8,
    /// Two.
    b: u8,
    /// Three.
    c: u8,
    /// Four.
    d: u8,
    /// Five.
    e: u8,
) -> impl Renderable {
    let _ = (compact, a, b, c, d, e);
    rsx! { <h2>(title)</h2> @if let Some(href) = href { <a href=(href)>"More"</a> } }
}

fn main() {
    let html = rsx! { <Card title="T" href="/x" a=1 b=2 c=3 d=4 e=5 /> }.render().into_inner();
    assert_eq!(html, r#"<h2>T</h2><a href="/x">More</a>"#);
}
