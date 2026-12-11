use sorta_next::prelude::*;

#[component]
fn link<'a>(label: &'a str, href: Option<&'a str>) -> impl Renderable {
    rsx! { @if let Some(href) = href { <a href=(href)>(label)</a> } @else { (label) } }
}

fn main() {
    let url: Option<&str> = Some("/maybe");
    // `attr=[option]` is how an element takes an Option; a component prop does not.
    let _ = rsx! { <Link label="maybe" href=[url] /> }.render();
}
