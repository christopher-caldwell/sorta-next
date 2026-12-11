use sorta_next::prelude::*;

use crate::components::{EventPanel, HostAvatar, Icon, IconName, Picker};
use crate::constants::{BUSINESS, FEATURES, HOST, SCHEDULER_URL};

const FIELD: &str = "mt-2 block w-full rounded-md border border-text/15 bg-background px-3.5 py-2.5 text-base text-text placeholder:text-text/50 hover:border-text/40";
const LABEL: &str = "block text-sm font-semibold text-white";
const CARD: &str = "overflow-hidden rounded-lg border border-text/10 bg-surface";

pub async fn page() -> Page {
    Page::new(
        "Book a call",
        rsx! {
            <div id="booking" data-scheduler-url=(SCHEDULER_URL)>
                <p data-page-error role="alert" hidden class="mb-4 rounded-md border border-primary/40 bg-primary/10 px-4 py-3 text-sm text-text"></p>

                <div class=(CARD)>
                    <p data-loading class="px-6 py-16 text-center text-sm text-text/70">"Loading…"</p>

                    <section data-view="meetings" hidden aria-labelledby="meetings-title" class="px-6 py-10 sm:px-12 sm:py-12">
                        <div class="text-center">
                            <HostAvatar size=64 loading="eager" class="mx-auto h-16 w-16" />
                            <p class="mt-4 text-sm font-semibold text-text/70">(HOST.name)</p>
                            <h1 id="meetings-title" class="mt-1 font-heading text-2xl font-semibold text-white">"Book a call"</h1>
                            <p class="mx-auto mt-3 max-w-md text-sm leading-relaxed text-text/70">"Pick the kind of call, then a time that works for you."</p>
                        </div>
                        <ul data-meeting-list class="mx-auto mt-10 max-w-2xl border-t border-text/10"></ul>
                    </section>

                    <section data-view="schedule" hidden>
                        <div class="lg:flex">
                            <aside class="border-b border-text/10 p-6 sm:p-8 lg:w-64 lg:shrink-0 lg:border-b-0 lg:border-r">
                                <EventPanel />
                            </aside>

                            <div class="min-w-0 flex-1 p-6 sm:p-8">
                                <div data-step="picker">
                                    <h2 class="font-heading text-xl font-semibold text-white">"Select a Date & Time"</h2>
                                    <Picker />
                                </div>

                                <div data-step="details" hidden>
                                    <h2 class="font-heading text-xl font-semibold text-white">"Enter Details"</h2>
                                    <form data-details-form class="mt-6 max-w-2xl space-y-5" novalidate>
                                        <div class="mb-3 grid gap-5 sm:grid-cols-2">
                                            <div>
                                                <label for="booking-name" class=(LABEL)>"Name *"</label>
                                                <input id="booking-name" name="name" type="text" autocomplete="name" required maxlength="100" class=(FIELD)>
                                            </div>
                                            <div>
                                                <label for="booking-email" class=(LABEL)>"Email *"</label>
                                                <input id="booking-email" name="email" type="email" autocomplete="email" required class=(FIELD)>
                                            </div>
                                        </div>
                                        <div data-guests>
                                            <button type="button" data-guests-open aria-expanded="false" aria-controls="booking-guests-panel" class="link text-sm text-text/70 hover:text-text">"Need to add someone?"</button>
                                            <div id="booking-guests-panel" data-guests-panel hidden class="mt-5">
                                                <label for="booking-guest" class=(LABEL)>
                                                    "Guests " <span class="font-normal text-text/60">"(they get the calendar invite too)"</span>
                                                </label>
                                                <div data-guests-entry class="mt-2">
                                                    <div class="flex items-center gap-2">
                                                        <div data-guests-box class="min-w-0 flex-1 cursor-text rounded-md border border-text/15 bg-background px-2.5 py-2 focus-within:outline-2 focus-within:outline-offset-4 focus-within:outline-secondary hover:border-text/40">
                                                            <input id="booking-guest" data-guests-input type="text" inputmode="email" autocomplete="off" autocapitalize="off" spellcheck="false" enterkeyhint="done" placeholder="name@company.com" aria-describedby="booking-guests-hint" class="w-full bg-transparent px-1 py-0.5 text-base text-text placeholder:text-text/50 focus:outline-hidden">
                                                        </div>
                                                        <button type="button" data-guests-add aria-label="Add this guest" aria-disabled="true" data-tip="Type an email address first" data-tip-align="end" class="ml-2 shrink-0 rounded-full bg-text p-2 text-background transition-colors hover:bg-white aria-disabled:cursor-not-allowed aria-disabled:bg-text/40 motion-reduce:transition-none">
                                                            <Icon name=(IconName::Check) class="h-5 w-5" />
                                                        </button>
                                                        <button type="button" data-guests-dismiss aria-label="Never mind" title="Never mind" class="shrink-0 rounded-full p-2 text-text/60 hover:bg-text/10 hover:text-text">
                                                            <Icon name=(IconName::X) class="h-5 w-5" />
                                                        </button>
                                                    </div>
                                                </div>
                                                <p id="booking-guests-hint" data-guests-hint role="status" class="mt-2 text-sm text-text/60 empty:hidden"></p>
                                                <div data-guests-list class="mt-3 flex flex-wrap gap-2 empty:hidden"></div>
                                                <button type="button" data-guests-more hidden class="link mt-3 text-sm text-text/70 hover:text-text">"Add another"</button>
                                            </div>
                                        </div>
                                        @if FEATURES.text_reminders {
                                            <div>
                                                <label for="booking-mobile" class=(LABEL)>
                                                    "Mobile number " <span class="font-normal text-text/60">"(optional, for a text reminder)"</span>
                                                </label>
                                                <input id="booking-mobile" name="mobile" type="tel" inputmode="tel" autocomplete="tel" maxlength="20" placeholder="(512) 555-0123" aria-describedby="booking-sms-consent-text" class=(FIELD)>
                                                <div class="mt-3 flex items-start gap-3">
                                                    <input id="booking-sms-consent" name="sms_consent" type="checkbox" class="mt-0.5 h-4 w-4 shrink-0 accent-primary">
                                                    <label id="booking-sms-consent-text" for="booking-sms-consent" class="text-sm leading-relaxed text-text/70">
                                                        "By checking this box, I agree to receive appointment reminder texts from " (BUSINESS.legal_name) " at the mobile number above. 1 message per booking. Message and data rates may apply. Reply STOP to opt out or HELP for help. Consent is not a condition of booking. See our "
                                                        <a href="/privacy" target="_blank" class="link">"Privacy Policy"</a>
                                                        " and "
                                                        <a href="/sms-terms" target="_blank" class="link">"SMS Terms"</a>
                                                        "."
                                                    </label>
                                                </div>
                                            </div>
                                        }
                                        <div>
                                            <label for="booking-notes" class=(LABEL)>"What should I know before we talk?"</label>
                                            <textarea id="booking-notes" name="notes" rows="4" maxlength="2000" placeholder="The process that's giving you trouble, and the tools it runs on today." class=(FIELD)></textarea>
                                        </div>
                                        <div class="booking-honeypot" aria-hidden="true">
                                            <label for="booking-url">"Leave this empty"</label>
                                            <input id="booking-url" name="url" type="text" tabindex="-1" autocomplete="off">
                                        </div>
                                        <p data-details-error role="alert" hidden class="rounded-md border border-primary/40 bg-primary/10 px-4 py-3 text-sm text-text"></p>
                                        <button type="submit" data-details-submit aria-disabled="true" data-tip="Enter your name and email first" data-tip-align="start" class="rounded-full bg-primary px-6 py-3 text-sm font-semibold text-background transition-colors hover:bg-secondary disabled:cursor-wait disabled:opacity-70 aria-disabled:cursor-not-allowed aria-disabled:bg-primary/50 motion-reduce:transition-none">
                                            <span data-submit-label>"Schedule call"</span>
                                        </button>
                                    </form>
                                </div>
                            </div>
                        </div>
                    </section>

                    <section data-view="done" hidden aria-labelledby="done-title" class="px-6 py-12 sm:px-12 sm:py-14">
                        <div class="mx-auto max-w-lg text-center">
                            <HostAvatar size=56 class="mx-auto h-14 w-14" />
                            <h1 id="done-title" class="mt-5 font-heading text-2xl font-semibold text-white">
                                <span class="mr-2 inline-flex h-7 w-7 items-center justify-center rounded-full bg-primary align-[-0.2em] text-background">
                                    <Icon name=(IconName::Check) class="h-4 w-4" />
                                </span>"You’re scheduled"
                            </h1>
                            <p class="mt-3 text-sm text-text/70">
                                "A calendar invitation has been sent to " <span data-done-email class="font-semibold text-text"></span><span data-done-guests></span>"."
                            </p>
                        </div>

                        <div class="mx-auto mt-8 max-w-lg rounded-lg border border-text/10 p-6">
                            <p data-done-title class="font-heading text-lg font-semibold text-white"></p>
                            <ul class="mt-4 space-y-3 text-sm font-medium text-text/80">
                                <li class="flex items-start gap-3"><Icon name=(IconName::Person) class="mt-px h-5 w-5 shrink-0 text-text/60" /><span>(HOST.name)</span></li>
                                <li class="flex items-start gap-3"><Icon name=(IconName::Calendar) class="mt-px h-5 w-5 shrink-0 text-text/60" /><span data-done-when></span></li>
                                <li class="flex items-start gap-3"><Icon name=(IconName::Globe) class="mt-px h-5 w-5 shrink-0 text-text/60" /><span data-done-timezone></span></li>
                                <li data-done-guests-row hidden><div class="flex items-start gap-3"><Icon name=(IconName::People) class="mt-px h-5 w-5 shrink-0 text-text/60" /><span data-done-guest-list class="min-w-0 break-words"></span></div></li>
                                <li class="flex items-start gap-3"><Icon name=(IconName::Video) class="mt-px h-5 w-5 shrink-0 text-text/60" /><span>"Google Meet. The link is in your invite."</span></li>
                            </ul>
                        </div>

                        <p class="mt-8 text-center">
                            <a data-done-manage href="/manage" class="link text-sm font-semibold">"Reschedule or cancel"</a>
                        </p>
                    </section>
                </div>
            </div>
        },
    )
    .head(rsx! {
        <script type="module" src=(crate::scripts::BOOKING)></script>
    })
    .description("Pick a time to talk through one problem in how your operation runs.")
    .prerender()
}
