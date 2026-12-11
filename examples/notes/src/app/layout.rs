use sorta_next::prelude::*;

pub fn layout(meta: &Meta, children: &str) -> String {
    rsx! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>(meta.title)</title>
                <link rel="stylesheet" href=(crate::styles::HREF)>
                (Raw::dangerously_create(&meta.head))
            </head>
            <body class="bg-paper text-ink">
                <header class="p-4 bg-ink text-paper"><a href="/">"Notes"</a> " " <a href="/new">"New"</a></header>
                <main class="mx-auto max-w-2xl p-4">(Raw::dangerously_create(children))</main>
            </body>
        </html>
    }
    .render()
    .into_inner()
}
