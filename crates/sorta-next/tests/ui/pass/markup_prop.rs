use sorta_next::prelude::*;

#[component]
fn panel<H: Renderable>(header: &H) -> impl Renderable {
    rsx! { <div class="panel">(header)</div> }
}

fn main() {
    let html = rsx! { <Panel header=(rsx! { <b>"Hi"</b> }) /> }.render().into_inner();
    assert_eq!(html, r#"<div class="panel"><b>Hi</b></div>"#);
}
