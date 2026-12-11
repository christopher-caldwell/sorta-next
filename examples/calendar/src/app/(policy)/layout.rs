use sorta_next::prelude::*;

use crate::constants::BUSINESS;

/// The card around the policy pages. `(policy)` is a group, so the URLs stay `/privacy`
/// and `/sms-terms`.
pub fn layout(meta: &Meta, children: &str) -> String {
    rsx! {
        <article class="policy rounded-lg border border-text/10 bg-surface px-6 py-10 text-sm leading-relaxed text-text/80 sm:px-12 sm:py-12">
            <h1 class="font-heading text-2xl font-semibold text-white">(meta.title)</h1>
            <p class="mt-2 text-text/60">"Effective " (BUSINESS.policies_effective)</p>
            (Raw::dangerously_create(children))
        </article>
    }
    .render()
    .into_inner()
}
