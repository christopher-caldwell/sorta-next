use sorta_next::prelude::*;

#[component]
fn greeting<'a>(name: &'a str, #[default("Hello")] word: &'a str) -> impl Renderable {
    rsx! { <h1>(word) ", " (name)</h1> }
}

pub async fn page() -> Page {
    Page::new("Hello", rsx! {
        <Greeting name="world" />
        <p><a href=(crate::app::routes::ABOUT)>"About"</a> " " <button type="button" data-greet>"Greet"</button></p>
    })
    .head(rsx! { <script type="module" src=(crate::scripts::HELLO)></script> })
}
