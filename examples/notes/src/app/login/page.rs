use sorta_next::prelude::*;

/// The same for everyone, so it is exported: see "Static pages" in CONVENTIONS.md.
pub async fn page() -> Page {
    Page::new("Login", rsx! { <h1>"Login"</h1><p>"Set the cookie admin=1 to enter."</p> }).prerender()
}
