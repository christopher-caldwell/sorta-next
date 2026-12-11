//! The three ways to keep using a value after `rsx!` names it (CONVENTIONS, "When the
//! compiler says": `use of moved value`).
use sorta_next::prelude::*;

#[component]
fn greeting<'a>(logged_in: bool, name: &'a str) -> impl Renderable {
    rsx! { @if logged_in { <p>"Welcome back, " (name)</p> } }
}

fn main() {
    let lead: Option<String> = Some("Ada".to_owned());

    // 1. Bind what the markup needs first: a `bool` is copied into the block.
    let logged_in = lead.is_some();
    let first = rsx! { <Greeting logged_in=logged_in name="you" /> };

    // 2. `rsx_borrow!`: the block borrows, so it must be rendered while `lead` lives.
    let second = rsx_borrow! { <Greeting logged_in=(lead.is_some()) name=(lead.as_deref().unwrap_or("")) /> };

    // 3. Move a reference in: `rsx!` takes `lead_ref`, not `lead`.
    let lead_ref = &lead;
    let third = rsx! { <Greeting logged_in=(lead_ref.is_some()) name="you" /> };

    let html = (first.render(), second.render(), third.render());
    let name = lead.unwrap_or_default();
    let _ = (html, name);
}
