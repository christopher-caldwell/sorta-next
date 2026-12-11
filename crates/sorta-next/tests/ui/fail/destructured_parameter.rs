use sorta_next::prelude::*;

#[component]
fn point((a, b): (u8, u8)) -> impl Renderable {
    rsx! { <p>(a) "," (b)</p> }
}

fn main() {}
