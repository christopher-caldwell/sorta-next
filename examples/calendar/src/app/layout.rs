use sorta_next::prelude::*;

use crate::components::LogoLockup;
use crate::constants::SITE_ORIGIN;

pub fn layout(meta: &Meta, children: &str) -> String {
    let full_title = format!("{} | Craft Code", meta.title);
    let description = meta.description.as_deref().unwrap_or("Book a call with Craft Code.");
    let canonical = format!("{SITE_ORIGIN}{}", meta.path);
    let image = format!("{SITE_ORIGIN}/og-image.png");
    rsx! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="UTF-8">
                <meta name="viewport" content="width=device-width, initial-scale=1.0">
                <meta name="color-scheme" content="dark">
                <meta name="theme-color" content="#1A1A1A">
                @if meta.noindex {
                    <meta name="robots" content="noindex">
                }
                <title>(full_title)</title>
                <meta name="description" content=(description)>
                @if !meta.noindex {
                    <link rel="canonical" href=(canonical)>
                }
                <meta property="og:type" content="website">
                <meta property="og:site_name" content="Craft Code">
                @if !meta.noindex {
                    <meta property="og:url" content=(canonical)>
                }
                <meta property="og:title" content=(full_title)>
                <meta property="og:description" content=(description)>
                <meta property="og:image" content=(image)>
                <meta property="og:image:width" content="1200">
                <meta property="og:image:height" content="630">
                <meta name="twitter:card" content="summary_large_image">
                <link rel="icon" type="image/png" sizes="32x32" href="/favicon-32.png">
                <link rel="icon" type="image/png" sizes="192x192" href="/favicon-192.png">
                <link rel="apple-touch-icon" href="/apple-touch-icon.png">
                <link rel="preload" href="/assets/montserrat-latin-wght-normal.l_AIctKy.woff2" as="font" type="font/woff2" crossorigin>
                <link rel="preload" href="/assets/inter-latin-wght-normal.Dx4kXJAl.woff2" as="font" type="font/woff2" crossorigin>
                <link rel="stylesheet" href=(crate::styles::HREF)>
                // Whatever the page added with `.head(...)`: its own scripts.
                (Raw::dangerously_create(&meta.head))
            </head>
            <body class="bg-background text-text antialiased">
                <div class="mx-auto min-h-screen w-full max-w-[1060px] px-4 pb-16 pt-6 sm:px-6 lg:pt-10">
                    <header class="mb-6 lg:mb-8">
                        <a href="/" class="inline-block rounded-xs" aria-label="Book a call with Craft Code">
                            <LogoLockup class="[--logo-h:2.25rem] sm:[--logo-h:2.5rem]" />
                        </a>
                    </header>
                    <main>(Raw::dangerously_create(children))</main>
                    <footer class="mt-8 flex justify-center gap-6 text-xs text-text/60">
                        <a href="/privacy" class="link-quiet">"Privacy Policy"</a>
                        <a href="/sms-terms" class="link-quiet">"SMS Terms"</a>
                    </footer>
                </div>
            </body>
        </html>
    }
    .render()
    .into_inner()
}
