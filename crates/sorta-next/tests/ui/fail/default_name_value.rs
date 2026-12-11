use sorta_next::prelude::*;

#[component]
fn badge<'a>(#[default = "note"] kind: &'a str) -> impl Renderable {
    rsx! { <b>(kind)</b> }
}

fn main() {}
