use axum::extract::State;
use sorta_next::prelude::*;

use crate::{AppState, guards::Admin};

/// Taking `Admin` is the whole guard: without the cookie this never runs.
pub async fn page(_: Admin, State(state): State<AppState>) -> Page {
    let count = state.notes.lock().unwrap().len();
    Page::new("Admin", rsx! { <h1 class="text-2xl">"Admin"</h1><p>(count) " notes"</p> })
}
