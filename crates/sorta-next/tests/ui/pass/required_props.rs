use sorta_next::prelude::*;

#[component]
fn greeting<'a>(name: &'a str, count: u32) -> impl Renderable {
    rsx! { <p>(name) " x" (count)</p> }
}

fn main() {
    let name = String::from("Ada");
    let html = rsx! { <Greeting name=(&name) count=3 /> }.render().into_inner();
    assert_eq!(html, "<p>Ada x3</p>");
}
