//! Opt-in document and sharing tags for a root layout. The layout places the result and
//! any raw [`Meta::head`] markup independently.

use std::borrow::Cow;

use axum::http::Uri;

use crate::prelude::*;

/// Whether a page inherits, sets, or suppresses a field.
#[derive(Clone, Debug, Default)]
pub enum Field<T> {
    #[default]
    Inherit,
    Set(T),
    Omit,
}

impl<T> Field<T> {
    fn resolve<'a>(&'a self, fallback: Option<&'a T>) -> Option<&'a T> {
        match self {
            Self::Inherit => fallback,
            Self::Set(value) => Some(value),
            Self::Omit => None,
        }
    }
}

impl Field<String> {
    fn text<'a>(&'a self, fallback: Option<&'a str>) -> Option<&'a str> {
        match self {
            Self::Inherit => fallback,
            Self::Set(value) => Some(value),
            Self::Omit => None,
        }
    }
}

/// A complete sharing image. Replacing it also replaces its alt text and dimensions.
#[derive(Clone, Copy, Debug)]
pub struct Image<T> {
    pub url: T,
    pub alt: Option<T>,
    /// Width and height in pixels, for Open Graph.
    pub dimensions: Option<(u32, u32)>,
}

/// Per-channel overrides for the fields that Open Graph and Twitter share.
#[derive(Clone, Debug, Default)]
pub struct Social {
    pub title: Field<String>,
    pub description: Field<String>,
    pub image: Field<Image<String>>,
}

/// Per-page metadata, supplied with [`crate::Page::with`].
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    /// Use the page's title as written, bypassing the site template.
    pub absolute_title: bool,
    /// Ask crawlers not to follow links on this page. Indexing still uses [`Meta::noindex`].
    pub nofollow: bool,
    pub description: Field<String>,
    pub image: Field<Image<String>>,
    /// Inherits the page's URL. Independent of indexing and of `og_url`.
    pub canonical: Field<String>,
    pub og_url: Field<String>,
    pub og_type: Field<String>,
    /// Omit to suppress the entire channel, including its site defaults.
    pub open_graph: Field<Social>,
    pub twitter: Field<Social>,
}

/// Optional Open Graph defaults. Use this even when no extra Open Graph defaults are needed.
#[derive(Clone, Debug, Default)]
pub struct OpenGraph<'a> {
    pub kind: Option<&'a str>,
    pub site_name: Option<&'a str>,
    pub locale: Option<&'a str>,
}

/// Defaults supplied by a root layout.
#[derive(Clone, Debug, Default)]
pub struct Site<'a> {
    /// Replaces each `{title}` with the page title, for example `"{title} | Example"`.
    pub title_template: Option<&'a str>,
    pub description: Option<&'a str>,
    pub image: Option<Image<&'a str>>,
    /// Enables Open Graph.
    pub open_graph: Option<OpenGraph<'a>>,
    /// Enables Twitter cards, with the given card type.
    pub twitter_card: Option<&'a str>,
}

impl Site<'_> {
    /// Render a title and the chosen head tags. URLs use the supplied HTTP(S) site origin
    /// and the page path. URL overrides and images accept root-relative paths or absolute
    /// HTTP(S) URLs. Indexing comes from `meta.noindex`, independently of canonical and Open
    /// Graph URLs.
    ///
    /// Panics on an invalid configured origin or URL. Pass trusted configuration and
    /// explicit publication choices, particularly for private and personalized pages.
    pub fn render(&self, origin: &str, meta: &Meta) -> Markup {
        self.render_with_robots(origin, meta, false)
    }

    /// Render the same metadata as [`Self::render`], with both indexing and link-following
    /// directives written out in one robots tag, such as `index, follow` or `noindex, follow`.
    /// The choices still come from [`Meta::noindex`] and [`Overrides::nofollow`].
    pub fn render_with_explicit_robots(&self, origin: &str, meta: &Meta) -> Markup {
        self.render_with_robots(origin, meta, true)
    }

    fn render_with_robots(&self, origin: &str, meta: &Meta, explicit_robots: bool) -> Markup {
        let origin = site_origin(origin);
        let default_overrides = Overrides::default();
        let overrides = meta.get::<Overrides>().unwrap_or(&default_overrides);
        let title = match self.title_template {
            Some(template) if !overrides.absolute_title => Cow::Owned(template.replace("{title}", &meta.title)),
            _ => Cow::Borrowed(meta.title.as_str()),
        };
        let title = title.as_ref();
        let description = overrides.description.text(meta.description.as_deref().or(self.description));
        let path = if meta.path.starts_with('/') { meta.path.as_str() } else { "/" };
        let canonical = page_url(origin, path, &overrides.canonical);
        let default_social = Social::default();
        let document = ResolvedSocial {
            title: Some(title),
            description,
            image: image(&overrides.image, self.image.as_ref().map(Image::borrowed)),
        };
        let graph = self.open_graph.as_ref().zip(overrides.open_graph.resolve(Some(&default_social)));
        let twitter = self.twitter_card.zip(overrides.twitter.resolve(Some(&default_social)));
        let robots = match (meta.noindex, overrides.nofollow) {
            (true, true) => Some("noindex, nofollow"),
            (true, false) if explicit_robots => Some("noindex, follow"),
            (true, false) => Some("noindex"),
            (false, true) if explicit_robots => Some("index, nofollow"),
            (false, true) => Some("nofollow"),
            (false, false) if explicit_robots => Some("index, follow"),
            (false, false) => None,
        };

        let head = rsx! {
            <title>(title)</title>
            @if let Some(description) = description {
                <meta name="description" content=(description)>
            }
            @if let Some(robots) = robots {
                <meta name="robots" content=(robots)>
            }
            @if let Some(canonical) = &canonical {
                <link rel="canonical" href=(canonical)>
            }
            @if let Some((site, social)) = graph {
                (render_open_graph(origin, path, site, overrides, document.apply(social)))
            }
            @if let Some((card, social)) = twitter {
                (render_twitter(origin, card, document.apply(social)))
            }
        };
        Markup::new(head.render().into_inner())
    }
}

impl<T: AsRef<str>> Image<T> {
    fn borrowed(&self) -> Image<&str> {
        Image { url: self.url.as_ref(), alt: self.alt.as_ref().map(AsRef::as_ref), dimensions: self.dimensions }
    }
}

fn image<'a>(field: &'a Field<Image<String>>, fallback: Option<Image<&'a str>>) -> Option<Image<&'a str>> {
    match field {
        Field::Inherit => fallback,
        Field::Set(value) => Some(value.borrowed()),
        Field::Omit => None,
    }
}

struct ResolvedSocial<'a> {
    title: Option<&'a str>,
    description: Option<&'a str>,
    image: Option<Image<&'a str>>,
}

impl<'a> ResolvedSocial<'a> {
    fn apply(&self, social: &'a Social) -> Self {
        Self {
            title: social.title.text(self.title),
            description: social.description.text(self.description),
            image: image(&social.image, self.image),
        }
    }
}

fn render_open_graph(
    origin: &str,
    path: &str,
    site: &OpenGraph<'_>,
    page: &Overrides,
    social: ResolvedSocial<'_>,
) -> Markup {
    let url = page_url(origin, path, &page.og_url);
    let head = rsx! {
        @if let Some(kind) = page.og_type.text(site.kind) {
            <meta property="og:type" content=(kind)>
        }
        @if let Some(site_name) = site.site_name {
            <meta property="og:site_name" content=(site_name)>
        }
        @if let Some(locale) = site.locale {
            <meta property="og:locale" content=(locale)>
        }
        @if let Some(url) = &url {
            <meta property="og:url" content=(url)>
        }
        @if let Some(title) = social.title {
            <meta property="og:title" content=(title)>
        }
        @if let Some(description) = social.description {
            <meta property="og:description" content=(description)>
        }
        @if let Some(image) = social.image {
            <meta property="og:image" content=(absolute_url(origin, image.url))>
            @if let Some(alt) = image.alt {
                <meta property="og:image:alt" content=(alt)>
            }
            @if let Some((width, height)) = image.dimensions {
                <meta property="og:image:width" content=(width)>
                <meta property="og:image:height" content=(height)>
            }
        }
    };
    Markup::new(head.render().into_inner())
}

fn render_twitter(origin: &str, card: &str, social: ResolvedSocial<'_>) -> Markup {
    let head = rsx! {
        <meta name="twitter:card" content=(card)>
        @if let Some(title) = social.title {
            <meta name="twitter:title" content=(title)>
        }
        @if let Some(description) = social.description {
            <meta name="twitter:description" content=(description)>
        }
        @if let Some(image) = social.image {
            <meta name="twitter:image" content=(absolute_url(origin, image.url))>
            @if let Some(alt) = image.alt {
                <meta name="twitter:image:alt" content=(alt)>
            }
        }
    };
    Markup::new(head.render().into_inner())
}

fn site_origin(value: &str) -> &str {
    let origin = value.strip_suffix('/').unwrap_or(value);
    assert!(
        origin.parse::<Uri>().ok().filter(http_url).is_some_and(|uri| {
            origin
                .split_once("://")
                .is_some_and(|(_, rest)| uri.authority().is_some_and(|authority| rest == authority.as_str()))
        }),
        "metadata origin must be an HTTP(S) origin with no path, query or fragment"
    );
    origin
}

fn http_url(uri: &Uri) -> bool {
    matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.authority().is_some_and(|authority| !authority.host().is_empty() && !authority.as_str().contains('@'))
}

fn page_url<'a>(origin: &str, path: &str, field: &'a Field<String>) -> Option<Cow<'a, str>> {
    match field {
        Field::Inherit => Some(Cow::Owned(format!("{origin}{path}"))),
        Field::Set(value) => Some(absolute_url(origin, value)),
        Field::Omit => None,
    }
}

fn absolute_url<'a>(origin: &str, value: &'a str) -> Cow<'a, str> {
    if value.starts_with('/') && !value.starts_with("//") {
        return Cow::Owned(format!("{origin}{value}"));
    }
    assert!(
        value.parse::<Uri>().is_ok_and(|uri| http_url(&uri)),
        "metadata URL must be root-relative or absolute HTTP(S)"
    );
    Cow::Borrowed(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_explicit_origins_and_url_overrides() {
        for origin in ["https://preview.test:8443", "http://localhost:4020/"] {
            assert_eq!(site_origin(origin), origin.trim_end_matches('/'));
        }
        for origin in [
            "",
            "//example.test",
            "https://example.test/page",
            "https://example.test?query",
            "https://example.test/#fragment",
            "https://user@example.test",
        ] {
            assert!(std::panic::catch_unwind(|| site_origin(origin)).is_err(), "{origin}");
        }
        assert!(std::panic::catch_unwind(|| absolute_url("https://example.test", "//other.test/image.png")).is_err());
    }
}
