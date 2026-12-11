use sorta_next::prelude::*;

#[component]
fn counter(count: &mut u32) -> impl Renderable {
    *count += 1;
    rsx! { <p>"x"</p> }
}

fn main() {}
