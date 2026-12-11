use sorta_next::prelude::*;

const SCRIPT: &str = "/scripts.0123456789/menu.js";

fn main() {
    let data = r#"{"@type": "Organization"}"#;
    let html = rsx! {
        <script type="module" src=(SCRIPT)></script>
        <script src="/plain.js" defer></script>
        <script type="application/ld+json">(Raw::dangerously_create(data))</script>
        <script type="application/json" id="config">r#"{"a": 1}"#</script>
        <button type="button" data-onclick="menu">"Menu"</button>
        <a href="/javascript:not-a-scheme">"A path"</a>
        // The escape hatch: deliberate, and visible in review.
        (Raw::dangerously_create("<script>window.ok = 1</script>"))
    }
    .render()
    .into_inner();
    assert!(html.contains(r#"<script type="module" src="/scripts.0123456789/menu.js"></script>"#));
    assert!(html.contains("<script>window.ok = 1</script>"));
}
