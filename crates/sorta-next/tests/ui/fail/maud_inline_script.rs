use sorta_next::prelude::*;

fn main() {
    // The same rule in `maud!`.
    let _ = maud! { script { "alert(1)" } }.render();
}
