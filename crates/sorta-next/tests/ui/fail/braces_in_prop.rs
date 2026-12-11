use sorta_next::prelude::*;

#[component]
fn link<'a>(href: &'a str) -> impl Renderable {
    rsx! { <a href=(href)>"x"</a> }
}

fn main() {
    let id = 3;
    let _ = rsx! { <Link href={ "/notes/" (id) } /> }.render();
}
