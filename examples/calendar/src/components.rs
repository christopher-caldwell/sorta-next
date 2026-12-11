//! Components for the calendar site.

use sorta_next::prelude::*;

use crate::constants::HOST;

/// The icons [`Icon`] can draw. A name that is not here does not compile.
#[derive(Clone, Copy)]
pub enum IconName {
    Clock,
    Video,
    Calendar,
    Globe,
    Person,
    People,
    ArrowLeft,
    ChevronLeft,
    ChevronRight,
    Check,
    X,
}

/// A line icon, as inline SVG: `<Icon name=(IconName::Clock) />`.
#[component]
pub fn icon<'a>(name: IconName, #[default("h-5 w-5")] class: &'a str) -> impl Renderable {
    rsx! {
        <svg class=(class) viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            @match name {
                IconName::Clock => { <circle cx="12" cy="12" r="9"> </circle> <path d="M12 7v5l3 2"> </path> }
                IconName::Video => { <rect x="3" y="6" width="12" height="12" rx="2"> </rect> <path d="m15 10 6-3v10l-6-3"> </path> }
                IconName::Calendar => { <rect x="3" y="5" width="18" height="16" rx="2"> </rect> <path d="M3 10h18M8 3v4M16 3v4"> </path> }
                IconName::Globe => { <circle cx="12" cy="12" r="9"> </circle> <path d="M3 12h18M12 3c2.5 2.7 3.8 5.7 3.8 9s-1.3 6.3-3.8 9c-2.5-2.7-3.8-5.7-3.8-9S9.5 5.7 12 3z"> </path> }
                IconName::Person => { <circle cx="12" cy="8" r="4"> </circle> <path d="M4 21c1.5-4 4.5-6 8-6s6.5 2 8 6"> </path> }
                IconName::People => { <circle cx="9" cy="8" r="3.5"> </circle> <path d="M2.5 20c1-3.5 3.5-5.5 6.5-5.5s5.5 2 6.5 5.5M16 4.8a3.5 3.5 0 0 1 0 6.4M18.5 15c1.6.9 2.6 2.6 3 5"> </path> }
                IconName::ArrowLeft => { <path d="M19 12H5m6-6-6 6 6 6"> </path> }
                IconName::ChevronLeft => { <path d="m15 18-6-6 6-6"> </path> }
                IconName::ChevronRight => { <path d="m9 18 6-6-6-6"> </path> }
                IconName::Check => { <path d="m5 12.5 4.5 4.5L19 7.5"> </path> }
                IconName::X => { <path d="m6 6 12 12M18 6 6 18"> </path> }
            }
        </svg>
    }
}

/// The horizontal logo, clipped to its artwork by the `.logo-lockup` rule.
#[component]
pub fn logo_lockup<'a>(#[default("")] class: &'a str) -> impl Renderable {
    rsx! {
        <img
            src="/assets/horizontal-cropped.6utIdbA5_BFt9N.webp"
            srcset="/assets/horizontal-cropped.6utIdbA5_BFt9N.webp 1x, /assets/horizontal-cropped.6utIdbA5_1jdAlt.webp 2x, /assets/horizontal-cropped.6utIdbA5_Z1KROMK.webp 3x"
            alt=""
            loading="eager"
            decoding="async"
            width="79"
            height="40"
            class={ "logo-lockup " (class) }>
    }
}

/// The host's photo on the booking card.
#[component]
pub fn host_avatar<'a>(
    size: u32,
    #[default("")] class: &'a str,
    #[default("lazy")] loading: &'a str,
) -> impl Renderable {
    // Astro generates one file per displayed size; the two built sizes are 64 and 56.
    let (src, srcset) = if size == 64 {
        (
            "/assets/avatar.wLzXHRAi_ZOvs1T.webp",
            "/assets/avatar.wLzXHRAi_ZOvs1T.webp 1x, /assets/avatar.wLzXHRAi_ZBLupm.webp 2x",
        )
    } else {
        (
            "/assets/avatar.wLzXHRAi_1l81Xn.webp",
            "/assets/avatar.wLzXHRAi_1l81Xn.webp 1x, /assets/avatar.wLzXHRAi_Foeln.webp 2x",
        )
    };
    rsx! {
        <img src=(src) srcset=(srcset) alt="" loading=(loading) decoding="async" width=(size) height=(size) class={ "rounded-full " (class) }>
    }
}

/// The left side of the booking card. Client scripts fill the data-panel-* hooks.
#[component]
pub fn event_panel() -> impl Renderable {
    rsx! {
        <div data-panel>
            <button type="button" data-panel-back hidden aria-label="Back" class="mb-6 rounded-full border border-text/25 p-2 text-primary transition-colors hover:border-primary motion-reduce:transition-none">
                <Icon name=(IconName::ArrowLeft) />
            </button>
            <p class="text-sm font-semibold text-text/70">(HOST.name)</p>
            <h1 data-panel-title class="mt-1 font-heading text-2xl font-semibold leading-tight text-white"></h1>
            <p data-panel-description class="mt-3 text-sm leading-relaxed text-text/70"></p>
            <ul class="mt-6 flex flex-col gap-3 text-sm font-medium text-text/80">
                <li class="flex items-start gap-3">
                    <Icon name=(IconName::Clock) class="mt-px h-5 w-5 shrink-0 text-text/60" />
                    <span data-panel-duration></span>
                </li>
                <li class="flex items-start gap-3">
                    <Icon name=(IconName::Video) class="mt-px h-5 w-5 shrink-0 text-text/60" />
                    <span>"Google Meet. The link comes with your invite."</span>
                </li>
                <li data-panel-when-row hidden>
                    <div class="flex items-start gap-3 text-text">
                        <Icon name=(IconName::Calendar) class="mt-px h-5 w-5 shrink-0 text-primary" />
                        <span data-panel-when></span>
                    </div>
                </li>
                <li data-panel-zone-row hidden>
                    <div class="flex items-start gap-3">
                        <Icon name=(IconName::Globe) class="mt-px h-5 w-5 shrink-0 text-text/60" />
                        <span data-panel-zone></span>
                    </div>
                </li>
                <li data-panel-former-row hidden>
                    <div class="flex items-start gap-3">
                        <Icon name=(IconName::Calendar) class="mt-px h-5 w-5 shrink-0 text-text/60" />
                        <span>
                            <span class="block text-xs font-semibold uppercase tracking-wider text-text/60">"Former time"</span>
                            <span data-panel-former class="line-through"></span>
                        </span>
                    </div>
                </li>
            </ul>
        </div>
    }
}

/// Month calendar, time zone, and the chosen day's times. picker.js fills it in.
#[component]
pub fn picker() -> impl Renderable {
    rsx! {
        <div data-picker class="mt-6 lg:grid lg:grid-cols-[minmax(0,1fr)_14rem] lg:gap-8">
            <div>
                <div class="flex items-center justify-center gap-6">
                    <button type="button" data-picker-prev aria-label="Previous month" class="rounded-full p-2 text-primary transition-colors hover:bg-primary/10 disabled:cursor-not-allowed disabled:text-text/30 disabled:hover:bg-transparent motion-reduce:transition-none">
                        <Icon name=(IconName::ChevronLeft) />
                    </button>
                    <h3 data-picker-month class="min-w-[10rem] text-center text-base font-medium text-text" aria-live="polite"></h3>
                    <button type="button" data-picker-next aria-label="Next month" class="rounded-full p-2 text-primary transition-colors hover:bg-primary/10 disabled:cursor-not-allowed disabled:text-text/30 disabled:hover:bg-transparent motion-reduce:transition-none">
                        <Icon name=(IconName::ChevronRight) />
                    </button>
                </div>
                <div class="mt-5 grid grid-cols-7 text-center text-xs font-medium uppercase tracking-wide text-text/60" aria-hidden="true">
                    <span>"Sun"</span><span>"Mon"</span><span>"Tue"</span><span>"Wed"</span><span>"Thu"</span><span>"Fri"</span><span>"Sat"</span>
                </div>
                <div data-picker-days class="mt-2 grid grid-cols-7 gap-y-1.5 tabular-nums"></div>
                <p data-picker-status class="mt-4 text-sm text-text/70" aria-live="polite"></p>
                <div class="mt-6">
                    <label for="picker-timezone" class="text-sm font-semibold text-white">"Time zone"</label>
                    <div class="relative mt-2">
                        <Icon name=(IconName::Globe) class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-text/60" />
                        <select id="picker-timezone" data-picker-timezone class="block w-full rounded-md border border-text/15 bg-background py-2.5 pl-9 pr-3 text-sm text-text hover:border-text/40 sm:max-w-xs"></select>
                    </div>
                </div>
            </div>
            <div class="lg:relative">
                <div data-picker-times-wrap hidden class="mt-8 lg:absolute lg:inset-0 lg:mt-0">
                    <div class="lg:flex lg:h-full lg:flex-col">
                        <p data-picker-day-label class="text-base font-medium text-text"></p>
                        <ul data-picker-times class="mt-4 max-h-[26rem] space-y-2 overflow-y-auto pr-1 lg:min-h-0 lg:max-h-none"></ul>
                    </div>
                </div>
            </div>
        </div>
    }
}
