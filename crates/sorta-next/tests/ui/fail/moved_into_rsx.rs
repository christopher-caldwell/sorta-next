use sorta_next::prelude::*;

#[component]
fn greeting(logged_in: bool) -> impl Renderable {
    rsx! { @if logged_in { <p>"Welcome back"</p> } }
}

fn main() {
    let lead: Option<String> = Some("Ada".to_owned());
    let markup = rsx! {
        <main>
            <Greeting logged_in=(lead.is_some()) />
        </main>
    };
    let name = lead.unwrap_or_default();
    let _ = (markup.render(), name);
}
