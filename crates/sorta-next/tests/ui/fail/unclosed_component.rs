use sorta_next::prelude::*;

#[component]
fn frame<R: Renderable>(children: &R) -> impl Renderable {
    rsx! { <div>(children)</div> }
}

fn main() {
    let _ = rsx! { <Frame><p>"one"</p> }.render();
}
