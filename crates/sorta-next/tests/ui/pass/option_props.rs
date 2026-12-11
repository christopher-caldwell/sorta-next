use sorta_next::prelude::*;

#[component]
fn link<'a>(label: &'a str, href: Option<&'a str>) -> impl Renderable {
    rsx! {
        @if let Some(href) = href { <a href=(href)>(label)</a> } @else { <span>(label)</span> }
    }
}

fn main() {
    let url: Option<&str> = Some("/maybe");
    let none: Option<&str> = None;
    let html = rsx! {
        <Link label="omitted" />
        <Link label="plain" href="/plain" />
        <Link label="maybe" maybe_href=(url) />
        <Link label="maybe-none" maybe_href=(none) />
    }
    .render()
    .into_inner();
    assert_eq!(
        html,
        r#"<span>omitted</span><a href="/plain">plain</a><a href="/maybe">maybe</a><span>maybe-none</span>"#
    );
}
