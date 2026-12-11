use axum::extract::{Path, State};
use sorta_next::prelude::*;

use crate::AppState;

pub async fn page(State(state): State<AppState>, Path(id): Path<u32>) -> Page {
    let note = state.notes.lock().unwrap().iter().find(|note| note.id == id).cloned();
    // No such note: answer with the site's 404 page (src/app/not_found.rs), status included.
    let Some(note) = note else { return crate::app::not_found().await };

    Page::new(&note.title, rsx_borrow! { <h1 class="text-2xl text-ink">(note.title)</h1><p>(note.body)</p> })
}
