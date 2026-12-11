use sorta_next::prelude::*;

use axum::http::StatusCode;

pub async fn page() -> Page {
    Page::new(
        "Not found",
        rsx! {
            <div class="rounded-lg border border-text/10 bg-surface px-6 py-16 text-center sm:px-12">
                <h1 class="font-heading text-2xl font-semibold text-white">"That page " <span class="text-primary">"isn’t on tap."</span></h1>
                <p class="mx-auto mt-3 max-w-md text-sm text-text/70">"It may have moved, or the link may be wrong."</p>
                <a href="/" class="mt-8 inline-block rounded-full bg-primary px-6 py-3 text-sm font-semibold text-background transition-colors hover:bg-secondary motion-reduce:transition-none">"Book a call"</a>
            </div>
        },
    )
    .description("This page doesn’t exist.")
    .noindex()
    .status(StatusCode::NOT_FOUND)
}
