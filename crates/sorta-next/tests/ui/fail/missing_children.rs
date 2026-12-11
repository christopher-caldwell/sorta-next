use sorta_next::prelude::*;

#[component]
fn card<'a, R: Renderable>(title: &'a str, children: &R) -> impl Renderable {
    rsx! { <section><h2>(title)</h2>(children)</section> }
}

fn main() {
    let _ = rsx! { <Card title="Plain" /> }.render();
}
