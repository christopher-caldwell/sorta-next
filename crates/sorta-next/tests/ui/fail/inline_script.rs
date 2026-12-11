use sorta_next::prelude::*;

fn main() {
    let _ = rsx! { <script>"alert(1)"</script> }.render();
}
