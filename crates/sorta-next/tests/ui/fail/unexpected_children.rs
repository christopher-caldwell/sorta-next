use sorta_next::prelude::*;

#[component]
fn greeting<'a>(name: &'a str) -> impl Renderable {
    rsx! { <p>(name)</p> }
}

fn main() {
    let _ = rsx! { <Greeting name="Ada">"Body"</Greeting> }.render();
}
