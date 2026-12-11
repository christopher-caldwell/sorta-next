use sorta_next::prelude::*;

fn main() {
    let name = "x";
    let _ = rsx! { <p>{name}</p> }.render();
}
