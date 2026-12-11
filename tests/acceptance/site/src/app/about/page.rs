use sorta_next::prelude::*;

pub async fn page() -> Page {
    Page::new("About", rsx! { <p>"A site with nothing but sorta-next."</p> }).prerender()
}
