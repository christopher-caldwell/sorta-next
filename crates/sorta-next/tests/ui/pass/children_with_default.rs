// The case the vendored hypertext patch exists for: children plus an omitted default prop.
use sorta_next::prelude::*;

#[component]
fn card<'a, R: Renderable>(title: &'a str, #[default("card")] class: &'a str, children: &R) -> impl Renderable {
    rsx! { <section class=(class)><h2>(title)</h2>(children)</section> }
}

fn main() {
    let html = rsx! {
        <Card title="One"><p>"Body"</p></Card>
        <Card title="Two" class="wide">"Text"</Card>
    }
    .render()
    .into_inner();
    assert_eq!(
        html,
        r#"<section class="card"><h2>One</h2><p>Body</p></section><section class="wide"><h2>Two</h2>Text</section>"#
    );
}
