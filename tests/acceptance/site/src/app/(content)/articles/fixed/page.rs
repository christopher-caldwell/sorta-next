use sorta_next::prelude::*;

pub async fn page() -> Page {
    Page::new("Fixed article", "").prerender()
}
