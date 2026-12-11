use sorta_next::prelude::*;

#[component]
fn badge<'a>(#[default] compact: bool, #[default("note")] kind: &'a str) -> impl Renderable {
    rsx! { <b class=(kind)>(compact)</b> }
}

fn main() {
    let html = rsx! {
        <Badge />
        <Badge compact=true />
        <Badge kind="warning" />
        <Badge compact=true kind="error" />
    }
    .render()
    .into_inner();
    assert_eq!(
        html,
        r#"<b class="note">false</b><b class="note">true</b><b class="warning">false</b><b class="error">true</b>"#
    );
}
