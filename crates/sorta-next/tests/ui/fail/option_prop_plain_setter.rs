use sorta_next::prelude::*;

#[component]
fn link<'a>(label: &'a str, href: Option<&'a str>) -> impl Renderable {
    rsx! { @if let Some(href) = href { <a href=(href)>(label)</a> } @else { (label) } }
}

fn main() {
    let url: Option<&str> = Some("/maybe");
    // The plain setter takes the value inside the Option; `maybe_href` takes the Option.
    let _ = rsx! { <Link label="maybe" href=(url) /> }.render();
}
