use sorta_next::prelude::*;

use crate::components::{EventPanel, Picker};
use crate::constants::SCHEDULER_URL;

const CARD: &str = "overflow-hidden rounded-lg border border-text/10 bg-surface";
const PRIMARY: &str = "rounded-full bg-primary px-6 py-3 text-sm font-semibold text-background transition-colors hover:bg-secondary disabled:cursor-wait disabled:opacity-70 motion-reduce:transition-none";
const SECONDARY: &str = "rounded-full border border-text/25 px-6 py-3 text-sm font-semibold text-text transition-colors hover:border-text/60 disabled:cursor-wait disabled:opacity-70 motion-reduce:transition-none";
const HEADING: &str = "font-heading text-xl font-semibold text-white";

pub async fn page() -> Page {
    Page::new(
        "Your booking",
        rsx! {
            <div id="manage-booking" data-scheduler-url=(SCHEDULER_URL)>
                <p data-page-error role="alert" hidden class="mb-4 rounded-md border border-primary/40 bg-primary/10 px-4 py-3 text-sm text-text"></p>
                <p data-notice role="status" hidden class="mb-4 rounded-md border border-text/15 bg-text/5 px-4 py-3 text-sm text-text"></p>

                <div class=(CARD)>
                    <p data-loading class="px-6 py-16 text-center text-sm text-text/70">"Loading your booking…"</p>

                    <section data-view="booking" hidden>
                        <div class="lg:flex">
                            <aside class="border-b border-text/10 p-6 sm:p-8 lg:w-64 lg:shrink-0 lg:border-b-0 lg:border-r">
                                <EventPanel />
                            </aside>

                            <div class="min-w-0 flex-1 p-6 sm:p-8">
                                <div data-step="summary">
                                    <h2 data-summary-title class=(HEADING)></h2>
                                    <p data-summary-text class="mt-3 max-w-md text-sm leading-relaxed text-text/70"></p>
                                    <div data-actions hidden class="mt-8">
                                        <div class="flex flex-col gap-3 sm:flex-row">
                                            <button type="button" data-reschedule class=(PRIMARY)>"Reschedule"</button>
                                            <button type="button" data-cancel class=(SECONDARY)>"Cancel"</button>
                                        </div>
                                    </div>
                                    <p data-book-again hidden class="mt-8">
                                        <a href="/" class=(PRIMARY)>"Book a new time"</a>
                                    </p>
                                </div>

                                <div data-step="picker" hidden>
                                    <h2 class=(HEADING)>"Select a New Date & Time"</h2>
                                    <Picker />
                                </div>

                                <div data-step="confirm" hidden>
                                    <h2 class=(HEADING)>"Confirm the new time"</h2>
                                    <p class="mt-3 max-w-md text-sm leading-relaxed text-text/70">"We’ll both get an updated calendar invite and a confirmation email."</p>
                                    <p data-confirm-error role="alert" hidden class="mt-6 max-w-md rounded-md border border-primary/40 bg-primary/10 px-4 py-3 text-sm text-text"></p>
                                    <div class="mt-8 flex flex-col gap-3 sm:flex-row">
                                        <button type="button" data-confirm-yes class=(PRIMARY)>"Reschedule call"</button>
                                        <button type="button" data-confirm-no class=(SECONDARY)>"Pick a different time"</button>
                                    </div>
                                </div>

                                <div data-step="cancel" hidden>
                                    <h2 class=(HEADING)>"Cancel this call?"</h2>
                                    <p class="mt-3 max-w-md text-sm leading-relaxed text-text/70">"We’ll both get a cancellation email, and the calendar invite is removed. This can’t be undone."</p>
                                    <div class="mt-8 flex flex-col gap-3 sm:flex-row">
                                        <button type="button" data-cancel-yes class=(PRIMARY)>"Cancel call"</button>
                                        <button type="button" data-cancel-no class=(SECONDARY)>"Keep it"</button>
                                    </div>
                                </div>
                            </div>
                        </div>
                    </section>
                </div>
            </div>
        },
    )
    .head(rsx! {
        <script type="module" src=(crate::scripts::MANAGE)></script>
    })
    .description("Reschedule or cancel your call.")
    .noindex()
    .prerender()
}
