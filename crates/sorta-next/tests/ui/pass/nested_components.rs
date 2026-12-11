use sorta_next::prelude::*;

#[component]
fn item<'a>(label: &'a str) -> impl Renderable {
    rsx! { <li>(label)</li> }
}

#[component]
fn list<'a>(items: &'a [&'a str]) -> impl Renderable {
    rsx! { <ul>@for label in items { <Item label=(*label) /> }</ul> }
}

#[component]
fn frame<R: Renderable>(children: &R) -> impl Renderable {
    rsx! { <div>(children)</div> }
}

fn main() {
    let items = ["a", "b"];
    let html = rsx! { <Frame><List items=(&items) /></Frame> }.render().into_inner();
    assert_eq!(html, "<div><ul><li>a</li><li>b</li></ul></div>");
}
