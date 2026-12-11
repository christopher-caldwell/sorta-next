//! The prelude alone is enough: the forked macros, and the `Renderable` derive beside the
//! trait. (That a site needs no `hypertext` dependency is `just acceptance`'s job: an
//! integration test here can always see this crate's own dependencies.)

use sorta_next::prelude::*;

#[derive(Renderable)]
#[rsx(<p class="greeting">"Hello, " (self.name)</p>)]
struct Greeting<'a> {
    name: &'a str,
}

#[test]
fn derive_and_macros_come_from_the_prelude() {
    let name = "Ada";
    assert_eq!(rsx! { <p>(name)</p> }.render().into_inner(), "<p>Ada</p>");
    assert_eq!(maud! { p { (name) } }.render().into_inner(), "<p>Ada</p>");
    assert_eq!(Greeting { name }.render().into_inner(), r#"<p class="greeting">Hello, Ada</p>"#);
}

#[test]
fn a_self_closed_element_that_is_not_void_gets_its_closing_tag() {
    let icon = rsx! {
        <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 7v5" /></svg>
        <br />
        <div class="spacer" />
    };
    assert_eq!(
        icon.render().into_inner(),
        r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"></circle><path d="M12 7v5"></path></svg><br><div class="spacer"></div>"#
    );
}
