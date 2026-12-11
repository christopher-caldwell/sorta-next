use axum::extract::State;
use sorta_next::prelude::*;

use crate::{AppState, components::NoteCard};

pub async fn page(State(state): State<AppState>) -> Page {
    let notes = state.notes.lock().unwrap().clone();
    Page::new(
        "All notes",
        rsx_borrow! {
            <h1 class="mb-4 text-2xl font-bold text-ink">"Notes"</h1>
            <div class="space-y-3">
            @for n in &notes {
                <NoteCard title=(&n.title) href=(&format!("/notes/{}", n.id)) maybe_tag=(n.tag.as_deref())>(&n.body)</NoteCard>
            }
            </div>
        },
    )
}
