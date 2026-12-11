use sorta_next::prelude::*;

fn main() {
    let _ = rsx! { <button type="button" onclick="go()">"Go"</button> }.render();
}
