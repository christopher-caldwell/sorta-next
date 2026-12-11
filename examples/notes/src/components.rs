use sorta_next::prelude::*;

/// A note summary card.
#[component]
pub fn note_card<'a, R: Renderable>(
    title: &'a str,
    href: &'a str,
    tag: Option<&'a str>,
    #[default("card")] kind: &'a str,
    children: &R,
) -> impl Renderable {
    rsx! {
        <article class="rounded-lg border border-ink/20 bg-white p-4" data-kind=(kind)>
            <h2 class="text-lg font-semibold text-ink"><a href=(href)>(title)</a></h2>
            @if let Some(t) = tag {
                <span class="text-xs text-ink/60">"#" (t)</span>
            }
            <div class="mt-2 text-ink/80">(children)</div>
        </article>
    }
}

/// The new-note form, with optional error and previous values. It loads its own script next
/// to its markup: a browser runs a module once per URL, however many tags name it.
#[component]
pub fn note_form<'a>(
    error: Option<&'a str>,
    #[default("")] title: &'a str,
    #[default("")] body: &'a str,
    #[default("")] tag: &'a str,
) -> impl Renderable {
    rsx! {
        <form method="post" action="/new" class="space-y-3" data-note-form>
            @if let Some(e) = error {
                <p role="alert" class="text-red-700">(e)</p>
            }
            <input name="title" value=(title) placeholder="Title" class="block w-full border p-2">
            <textarea name="body" class="block w-full border p-2">(body)</textarea>
            <input name="tag" value=(tag) placeholder="Tag" class="block w-full border p-2">
            <button class="rounded bg-ink px-4 py-2 text-paper">"Save"</button>
        </form>
        <script type="module" src=(crate::scripts::NOTE_FORM)></script>
    }
}
