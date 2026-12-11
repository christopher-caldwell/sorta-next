use sorta_next::prelude::*;

fn main() {
    let _ = rsx! { <a href="  JavaScript:void(0)">"Nowhere"</a> }.render();
}
