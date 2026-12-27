//! Local font declarations for [`crate::tailwind_with_fonts`] and [`crate::stylesheet_with_fonts`].

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt::Write as _,
    fs::{self, File},
    io::Read as _,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Woff,
    Woff2,
    /// A WOFF2 file with the existing `woff2-variations` CSS format hint.
    Woff2Variations,
}

impl Format {
    fn hint(self) -> &'static str {
        match self {
            Self::Woff => "woff",
            Self::Woff2 => "woff2",
            Self::Woff2Variations => "woff2-variations",
        }
    }

    fn mime(self) -> &'static str {
        match self {
            Self::Woff => "font/woff",
            Self::Woff2 | Self::Woff2Variations => "font/woff2",
        }
    }

    fn signature(self) -> [u8; 4] {
        match self {
            Self::Woff => *b"wOFF",
            Self::Woff2 | Self::Woff2Variations => *b"wOF2",
        }
    }
}

/// A local file and the public path the site already serves it at.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub file: &'a str,
    pub url: &'a str,
    pub format: Format,
}

#[derive(Clone, Copy, Debug)]
pub enum Weight {
    Fixed(u16),
    Range(u16, u16),
}

#[derive(Clone, Copy, Debug)]
pub enum Style {
    Normal,
    Italic,
    Oblique,
}

impl Style {
    fn css(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Italic => "italic",
            Self::Oblique => "oblique",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Display {
    Auto,
    Block,
    Swap,
    Fallback,
    Optional,
}

impl Display {
    fn css(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Block => "block",
            Self::Swap => "swap",
            Self::Fallback => "fallback",
            Self::Optional => "optional",
        }
    }
}

/// One CSS `@font-face` rule, optionally for a Unicode subset.
#[derive(Clone, Copy, Debug)]
pub struct Face<'a> {
    pub family: &'a str,
    /// Sources in CSS preference order. Must be nonempty.
    pub sources: &'a [Source<'a>],
    pub weight: Weight,
    pub style: Style,
    pub display: Display,
    pub unicode_range: Option<&'a str>,
    /// Preload the first source. Multiple faces requesting the same URL share one preload.
    pub preload: bool,
}

pub(crate) struct Generated {
    pub(crate) css: String,
    pub(crate) preloads: String,
    pub(crate) files: BTreeSet<PathBuf>,
}

pub(crate) fn generate(root: &Path, faces: &[Face<'_>]) -> Result<Generated, String> {
    let mut out = Generated { css: String::new(), preloads: String::new(), files: BTreeSet::new() };
    let mut urls = HashMap::new();
    let mut checked = HashSet::new();
    let mut preloaded = HashSet::new();
    for face in faces {
        let context = || format!("font face {:?}", face.family);
        if face.family.trim().is_empty() || face.family.chars().any(char::is_control) {
            return Err(format!("{}: invalid font family", context()));
        }
        let Some(first) = face.sources.first() else {
            return Err(format!("{}: no local font sources", context()));
        };
        let (min, max) = match face.weight {
            Weight::Fixed(value) => (value, value),
            Weight::Range(min, max) => (min, max),
        };
        if min == 0 || min > max || max > 1000 {
            return Err(format!("{}: invalid font weight {min}–{max}", context()));
        }
        if let Some(ranges) = face.unicode_range
            && !ranges.split(',').all(valid_unicode_range)
        {
            return Err(format!("{}: invalid unicode-range {ranges:?}", context()));
        }

        let family = face.family.replace('\\', "\\\\").replace('"', "\\\"");
        writeln!(out.css, "@font-face {{\n  font-family: \"{family}\";").unwrap();
        writeln!(out.css, "  font-style: {};", face.style.css()).unwrap();
        writeln!(out.css, "  font-display: {};", face.display.css()).unwrap();
        if min == max {
            writeln!(out.css, "  font-weight: {min};").unwrap();
        } else {
            writeln!(out.css, "  font-weight: {min} {max};").unwrap();
        }
        out.css.push_str("  src: ");
        for (index, source) in face.sources.iter().enumerate() {
            if !valid_url(source.url) {
                return Err(format!("{}: invalid local font URL {:?}", context(), source.url));
            }
            let path = Path::new(source.file);
            if path.as_os_str().is_empty() || path.is_absolute() || source.file.chars().any(char::is_control) {
                return Err(format!("{}: expected a crate-relative font file, got {:?}", context(), source.file));
            }
            let mime = source.format.mime();
            if let Some(other) = urls.insert(source.url, (source.file, mime))
                && other != (source.file, mime)
            {
                return Err(format!("font URL {:?} names both {:?} and {:?}", source.url, other.0, source.file));
            }
            if checked.insert((source.file, mime)) {
                let file = root.join(path);
                check_file(&file, source.format)?;
                out.files.insert(file);
            }
            if index > 0 {
                out.css.push_str(", ");
            }
            write!(out.css, "url(\"{}\") format(\"{}\")", source.url, source.format.hint()).unwrap();
        }
        out.css.push_str(";\n");
        if let Some(ranges) = face.unicode_range {
            writeln!(out.css, "  unicode-range: {ranges};").unwrap();
        }
        out.css.push_str("}\n");
        if face.preload && preloaded.insert(first.url) {
            write!(
                out.preloads,
                "<link rel=\"preload\" href=\"{}\" as=\"font\" type=\"{}\" crossorigin>",
                first.url,
                first.format.mime()
            )
            .unwrap();
        }
    }
    Ok(out)
}

fn check_file(path: &Path, format: Format) -> Result<(), String> {
    let problem = |error: std::io::Error| format!("could not read local font {}: {error}", path.display());
    if !fs::metadata(path).map_err(problem)?.is_file() {
        return Err(format!("local font {} is not a regular file", path.display()));
    }
    let mut magic = [0; 4];
    File::open(path).and_then(|mut file| file.read_exact(&mut magic)).map_err(problem)?;
    if magic != format.signature() {
        return Err(format!("local font {} does not match format {}", path.display(), format.hint()));
    }
    Ok(())
}

fn valid_url(url: &str) -> bool {
    url.strip_prefix('/').is_some_and(|path| {
        path.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
        })
    })
}

fn valid_unicode_range(range: &str) -> bool {
    fn codepoint(hex: &str) -> Option<u32> {
        if hex.is_empty() || hex.len() > 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().filter(|point| *point <= 0x10FFFF)
    }

    let range = range.trim();
    let Some(value) = range.strip_prefix("U+").or_else(|| range.strip_prefix("u+")) else { return false };
    if let Some((start, end)) = value.split_once('-') {
        return codepoint(start).zip(codepoint(end)).is_some_and(|(start, end)| start <= end);
    }
    if value.contains('?') {
        return value.trim_end_matches('?').bytes().all(|byte| byte.is_ascii_hexdigit())
            && codepoint(&value.replace('?', "F")).is_some();
    }
    codepoint(value).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LATIN: Source<'static> =
        Source { file: "static/latin.woff2", url: "/_astro/family-latin.4821.woff2", format: Format::Woff2 };
    const FALLBACK: Source<'static> =
        Source { file: "static/latin.woff", url: "/_astro/family-latin.8521.woff", format: Format::Woff };
    const VARIABLE: Source<'static> =
        Source { file: "static/var.woff2", url: "/fonts/family-var.woff2", format: Format::Woff2Variations };
    const SUBSET: Face<'static> = Face {
        family: "Local Family",
        sources: &[LATIN, FALLBACK],
        weight: Weight::Fixed(400),
        style: Style::Normal,
        display: Display::Swap,
        unicode_range: Some("U+??, U+1E00-1E9F"),
        preload: true,
    };

    fn files() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("static")).unwrap();
        for source in [LATIN, FALLBACK, VARIABLE] {
            fs::write(root.path().join(source.file), source.format.signature()).unwrap();
        }
        root
    }

    #[test]
    fn emits_bracketed_weights_ordered_sources_and_only_unique_preloads() {
        let root = files();
        let generated = generate(
            root.path(),
            &[
                SUBSET,
                Face { weight: Weight::Fixed(700), ..SUBSET },
                Face {
                    family: "Variable Family",
                    sources: &[VARIABLE],
                    weight: Weight::Range(100, 900),
                    style: Style::Italic,
                    display: Display::Optional,
                    unicode_range: Some("U+400-45F"),
                    preload: false,
                },
            ],
        )
        .unwrap();
        assert_eq!(generated.css.matches("@font-face").count(), 3);
        assert!(generated.css.contains(
            r#"src: url("/_astro/family-latin.4821.woff2") format("woff2"), url("/_astro/family-latin.8521.woff") format("woff");"#
        ));
        for rule in [
            "font-weight: 400;",
            "font-weight: 700;",
            "font-weight: 100 900;",
            "font-style: italic;",
            "font-display: optional;",
            "unicode-range: U+??, U+1E00-1E9F;",
            "unicode-range: U+400-45F;",
            r#"src: url("/fonts/family-var.woff2") format("woff2-variations");"#,
        ] {
            assert!(generated.css.contains(rule), "{rule}");
        }
        assert_eq!(
            generated.preloads,
            r#"<link rel="preload" href="/_astro/family-latin.4821.woff2" as="font" type="font/woff2" crossorigin>"#
        );
        assert_eq!(generated.files.len(), 3);
    }

    #[test]
    fn supports_a_woff_preload_or_no_preloads() {
        let root = files();
        let face = Face { sources: &[FALLBACK], preload: false, ..SUBSET };
        assert!(generate(root.path(), &[face]).unwrap().preloads.is_empty());
        let requested = Face { preload: true, ..face };
        assert_eq!(
            generate(root.path(), &[requested]).unwrap().preloads,
            r#"<link rel="preload" href="/_astro/family-latin.8521.woff" as="font" type="font/woff" crossorigin>"#
        );
    }

    #[test]
    fn refuses_missing_or_mislabeled_files_and_ambiguous_urls() {
        let root = files();
        fs::remove_file(root.path().join(LATIN.file)).unwrap();
        let missing = generate(root.path(), &[SUBSET]).err().unwrap();
        assert!(missing.contains(LATIN.file) && missing.contains("could not read local font"), "{missing}");
        fs::write(root.path().join(LATIN.file), b"wOFF").unwrap();
        let wrong = generate(root.path(), &[SUBSET]).err().unwrap();
        assert!(wrong.contains(LATIN.file) && wrong.contains("does not match format woff2"), "{wrong}");
        fs::write(root.path().join(LATIN.file), b"wOF2").unwrap();
        let conflicting = Source { url: LATIN.url, ..VARIABLE };
        let other = Face { sources: &[conflicting], ..SUBSET };
        let error = generate(root.path(), &[SUBSET, other]).err().unwrap();
        assert!(error.contains(LATIN.url) && error.contains(LATIN.file) && error.contains(VARIABLE.file), "{error}");
    }

    #[test]
    fn validates_local_urls_and_unicode_ranges_before_generating_markup() {
        let root = files();
        for url in ["https://example.test/f.woff", "//cdn.test/f.woff", "/../f.woff", "/f\".woff"] {
            let sources = [Source { url, ..LATIN }];
            let face = Face { sources: &sources, ..SUBSET };
            assert!(generate(root.path(), &[face]).err().unwrap().contains("invalid local font URL"), "{url}");
        }
        for range in ["U+12G", "U+999-100", "U+110000", "U+?1", "U+??; @import"] {
            assert!(!valid_unicode_range(range), "{range}");
        }
        assert!(valid_unicode_range("U+1F??"));
    }
}
