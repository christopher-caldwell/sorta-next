use axum::{Form, extract::State, http::StatusCode, response::Redirect};
use sorta_next::prelude::*;
use serde::Deserialize;

use crate::{AppState, Note, components::NoteForm};

/// GET /new: the empty form. It is the same for everyone, so it is exported; `post`
/// below still runs per request, and re-renders the form with what was typed.
pub async fn page() -> Page {
    form_page(&NewNote::default(), None).prerender()
}

#[derive(Default, Deserialize)]
pub struct NewNote {
    title: String,
    body: String,
    tag: String,
}

/// POST /new: the same URL's form handler. Because it lives in `page.rs`, the `Page` it
/// returns on bad input is wrapped in the layouts like any other page.
pub async fn post(State(state): State<AppState>, Form(form): Form<NewNote>) -> Result<Redirect, Page> {
    if form.title.trim().is_empty() {
        return Err(form_page(&form, Some("Title is required")).status(StatusCode::UNPROCESSABLE_ENTITY));
    }
    let mut notes = state.notes.lock().unwrap();
    let id = notes.iter().map(|note| note.id).max().unwrap_or(0) + 1;
    let tag = tag_of(&form.tag);
    notes.push(Note { id, title: form.title, body: form.body, tag });
    // 303: the browser follows with a GET, so a reload does not post again.
    Ok(Redirect::to(&format!("/notes/{id}")))
}

/// The tag as typed, trimmed; none when blank.
fn tag_of(typed: &str) -> Option<String> {
    Some(typed.trim().to_owned()).filter(|tag| !tag.is_empty())
}

/// The form, filled with what the visitor typed and the error, if any.
fn form_page(form: &NewNote, error: Option<&str>) -> Page {
    Page::new(
        "New note",
        rsx! {
            <h1 class="mb-4 text-2xl">"New note"</h1>
            <NoteForm maybe_error=(error) title=(&form.title) body=(&form.body) tag=(&form.tag) />
        },
    )
}

/// Tests of this page's own functions live here, beside them. Tests that render pages
/// through the router, with snapshots, live in `src/tests.rs` (CONVENTIONS, "Tests").
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_tag_is_none() {
        assert_eq!(tag_of("  work "), Some("work".to_owned()));
        assert_eq!(tag_of("   "), None);
    }

    /// Named `post`, and mentions `pub async fn put(` in a string: neither adds a route,
    /// since only this file's top-level `pub async fn`s are handlers.
    #[tokio::test]
    async fn post() {
        let answer = sorta_next::testing::post_form(&crate::router(), "/new", &[("title", "")]).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "not pub async fn put(form)");
    }
}
