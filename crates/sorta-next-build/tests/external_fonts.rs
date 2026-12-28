use std::fs;

use sorta_next_build::fonts::{self, Display, Face, Format, Source, Style, Weight};

#[test]
fn uses_staged_files_to_generate_css_and_preload_markup() {
    let root = tempfile::tempdir().unwrap();
    let staged = root.path().join("assets/staged.woff2");
    fs::create_dir_all(staged.parent().unwrap()).unwrap();
    fs::write(&staged, b"wOF2").unwrap();
    let face = Face {
        family: "Example",
        sources: &[Source::new("/fonts/example.hash.woff2", Format::Woff2).with_file("assets/staged.woff2")],
        weight: Weight::Range(100, 900),
        style: Style::Normal,
        display: Display::Swap,
        unicode_range: None,
        preload: true,
    };

    let generated = fonts::generate(root.path(), &[face, face]).unwrap();
    assert_eq!(generated.files().collect::<Vec<_>>(), [staged.as_path()]);
    assert!(generated.css().contains(r#"src: url("/fonts/example.hash.woff2") format("woff2");"#));
    assert_eq!(
        generated.preloads(),
        r#"<link rel="preload" href="/fonts/example.hash.woff2" as="font" type="font/woff2" crossorigin>"#,
    );

    fs::remove_file(&staged).unwrap();
    let error = fonts::generate(root.path(), &[face]).unwrap_err();
    assert!(error.contains("could not read local font") && error.contains("staged.woff2"));
}
