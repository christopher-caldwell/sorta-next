//! Opt-in responsive image markup from application-provided URLs.

use std::fmt::{self, Display, Write};

use crate::prelude::*;

/// One descriptor type per candidate list. Each pair is a URL and its density or width.
#[derive(Clone, Copy, Debug)]
pub enum Candidates<'a> {
    /// Pixel density, such as 1.0 or 2.0.
    Density(&'a [(&'a str, f64)]),
    /// Intrinsic width in pixels.
    Widths(&'a [(&'a str, u32)]),
}

impl Candidates<'_> {
    /// Validate and serialize the list in order. Pass this value as an escaped RSX
    /// attribute when using the same candidates in an app-owned `<picture>` source.
    pub fn srcset(self) -> Result<String, Error> {
        match self {
            Self::Density(values) => srcset(values, 'x', |value| value.is_finite() && value > 0.0),
            Self::Widths(values) => srcset(values, 'w', |value| value > 0),
        }
    }
}

fn srcset<T: Copy + Display + PartialEq>(
    values: &[(&str, T)],
    suffix: char,
    valid: impl Fn(T) -> bool,
) -> Result<String, Error> {
    if values.is_empty() {
        return Err(Error::EmptyCandidates);
    }

    let mut output = String::new();
    for (index, &(url, descriptor)) in values.iter().enumerate() {
        // The browser treats whitespace and commas at the edges as separators.
        if url.is_empty()
            || url.starts_with(',')
            || url.ends_with(',')
            || url.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
        {
            return Err(Error::CandidateUrl(index));
        }
        if !valid(descriptor) {
            return Err(Error::Descriptor(index));
        }
        if values[..index].iter().any(|&(_, previous)| previous == descriptor) {
            return Err(Error::DuplicateDescriptor(index));
        }
        if index > 0 {
            output.push_str(", ");
        }
        write!(output, "{url} {descriptor}{suffix}").expect("writing to String");
    }
    Ok(output)
}

/// A single image. The app chooses URLs, alt text, dimensions and display options.
#[derive(Clone, Copy, Debug)]
pub struct Image<'a> {
    pub src: &'a str,
    pub alt: &'a str,
    pub width: u32,
    pub height: u32,
    pub candidates: Option<Candidates<'a>>,
    /// Required for width candidates.
    pub sizes: Option<&'a str>,
    pub class: Option<&'a str>,
    pub style: Option<&'a str>,
    pub eager: bool,
    pub high_priority: bool,
}

impl<'a> Image<'a> {
    /// A lazy, fallback-only image. Pass an empty alt for decorative images.
    pub const fn new(src: &'a str, alt: &'a str, width: u32, height: u32) -> Self {
        Self {
            src,
            alt,
            width,
            height,
            candidates: None,
            sizes: None,
            class: None,
            style: None,
            eager: false,
            high_priority: false,
        }
    }

    /// Validate the image and return escaped markup for interpolation in RSX.
    pub fn render(self) -> Result<Markup, Error> {
        if self.src.trim().is_empty() || self.src.bytes().any(|b| b.is_ascii_control()) {
            return Err(Error::FallbackUrl);
        }
        if self.width == 0 || self.height == 0 {
            return Err(Error::Dimensions);
        }
        match (self.candidates, self.sizes) {
            (Some(Candidates::Widths(_)), Some(sizes)) if !sizes.trim().is_empty() => {}
            (Some(Candidates::Widths(_)), _) => return Err(Error::MissingSizes),
            (_, Some(_)) => return Err(Error::UnexpectedSizes),
            (_, None) => {}
        }

        let srcset = self.candidates.map(Candidates::srcset).transpose()?;
        let loading = if self.eager { "eager" } else { "lazy" };
        let priority = self.high_priority.then_some("high");
        let markup = rsx! {
            <img src=(self.src) srcset=[srcset.as_deref()] alt=(self.alt) sizes=[self.sizes]
                style=[self.style] loading=(loading) fetchpriority=[priority] decoding="async"
                width=(self.width) height=(self.height) class=[self.class]>
        };
        Ok(Markup::new(markup.render().into_inner()))
    }
}

/// An invalid responsive image declaration. Candidate indices are zero-based.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    FallbackUrl,
    Dimensions,
    MissingSizes,
    UnexpectedSizes,
    EmptyCandidates,
    CandidateUrl(usize),
    Descriptor(usize),
    DuplicateDescriptor(usize),
}

impl Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FallbackUrl => f.write_str("expected a nonblank fallback URL without controls"),
            Self::Dimensions => f.write_str("image width and height must be positive"),
            Self::MissingSizes => f.write_str("width candidates require nonblank sizes"),
            Self::UnexpectedSizes => f.write_str("sizes requires width candidates"),
            Self::EmptyCandidates => f.write_str("expected at least one image candidate"),
            Self::CandidateUrl(index) => write!(f, "image candidate {index} needs a single URL token"),
            Self::Descriptor(index) => write!(f, "image candidate {index} needs a positive, finite descriptor"),
            Self::DuplicateDescriptor(index) => write!(f, "image candidate {index} repeats an earlier descriptor"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_renders_in_rsx_with_a_decorative_alt_and_lazy_loading() {
        let image = Image::new("/avatar.webp", "", 64, 64).render().unwrap();
        let page = rsx! { <div>(image)</div> }.render().into_inner();
        assert_eq!(
            page,
            r#"<div><img src="/avatar.webp" alt="" loading="lazy" decoding="async" width="64" height="64"></div>"#
        );
    }

    #[test]
    fn width_candidates_render_with_sizes_and_escape_attributes() {
        let candidates = Candidates::Widths(&[("/a?x=1&y=2", 640), ("/b", 1280)]);
        let image = Image {
            candidates: Some(candidates),
            sizes: Some("(width < 700px) 100vw, 50vw"),
            class: Some("hero\" wide"),
            style: Some("object-position:60% 40%"),
            eager: true,
            high_priority: true,
            ..Image::new("/a?x=1&y=2", "A & \"B\" <dog>", 1280, 720)
        };
        let html = image.render().unwrap().render().into_inner();
        assert_eq!(
            html,
            r#"<img src="/a?x=1&amp;y=2" srcset="/a?x=1&amp;y=2 640w, /b 1280w" alt="A &amp; &quot;B&quot; &lt;dog&gt;" sizes="(width &lt; 700px) 100vw, 50vw" style="object-position:60% 40%" loading="eager" fetchpriority="high" decoding="async" width="1280" height="720" class="hero&quot; wide">"#
        );
        assert_eq!(candidates.srcset().unwrap(), "/a?x=1&y=2 640w, /b 1280w");
    }

    #[test]
    fn density_candidates_keep_fractional_values_and_commas_inside_urls() {
        let image = Image {
            candidates: Some(Candidates::Density(&[("/w_64,h_64/avatar", 1.0), ("/w_96,h_96/avatar", 1.5)])),
            high_priority: true,
            ..Image::new("/w_64,h_64/avatar", "", 64, 64)
        };
        assert_eq!(
            image.render().unwrap().render().into_inner(),
            r#"<img src="/w_64,h_64/avatar" srcset="/w_64,h_64/avatar 1x, /w_96,h_96/avatar 1.5x" alt="" loading="lazy" fetchpriority="high" decoding="async" width="64" height="64">"#
        );
    }

    #[test]
    fn rejects_invalid_descriptors_and_duplicates() {
        for density in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            assert_eq!(Candidates::Density(&[("/a", density)]).srcset(), Err(Error::Descriptor(0)));
        }
        assert_eq!(Candidates::Widths(&[("/a", 0)]).srcset(), Err(Error::Descriptor(0)));
        assert_eq!(Candidates::Density(&[("/a", 1.5), ("/b", 1.5)]).srcset(), Err(Error::DuplicateDescriptor(1)));
        assert_eq!(Candidates::Widths(&[("/a", 640), ("/b", 640)]).srcset(), Err(Error::DuplicateDescriptor(1)));
    }

    #[test]
    fn rejects_incomplete_images_and_srcset_tokens() {
        assert_eq!(Candidates::Density(&[]).srcset(), Err(Error::EmptyCandidates));
        for url in ["", ",/a", "/a,", "/a 1x,/b", "/a\t", "/a\0"] {
            assert_eq!(Candidates::Widths(&[(url, 640)]).srcset(), Err(Error::CandidateUrl(0)));
        }
        let fallback = Image::new("/a", "", 640, 360);
        for sizes in [None, Some("  ")] {
            let image = Image { candidates: Some(Candidates::Widths(&[("/a", 640)])), sizes, ..fallback };
            assert_eq!(image.render().err(), Some(Error::MissingSizes));
        }
        let image = Image { sizes: Some("100vw"), ..fallback };
        assert_eq!(image.render().err(), Some(Error::UnexpectedSizes));
        assert_eq!(Image::new("", "", 640, 360).render().err(), Some(Error::FallbackUrl));
        assert_eq!(Image::new("/a", "", 0, 0).render().err(), Some(Error::Dimensions));
    }
}
