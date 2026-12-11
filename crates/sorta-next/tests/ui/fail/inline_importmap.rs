use sorta_next::prelude::*;

fn main() {
    // An import map is executable as far as CSP is concerned: not a data block.
    let _ = rsx! { <script type="importmap">r#"{"imports": {}}"#</script> }.render();
}
