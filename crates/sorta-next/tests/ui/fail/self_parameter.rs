use sorta_next::prelude::*;

struct Widget;

impl Widget {
    #[component]
    fn view(&self) -> impl Renderable {
        rsx! { <p>"x"</p> }
    }
}

fn main() {}
