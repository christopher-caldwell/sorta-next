use sorta_next::prelude::*;

#[component]
fn counter(count: u32) -> impl Renderable {
    rsx! { <p>(count)</p> }
}

fn main() {
    let _ = rsx! { <Counter count="three" /> }.render();
}
