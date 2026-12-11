use sorta_next::prelude::*;

pub fn layout(meta: &Meta, children: &str) -> String {
    rsx! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <title>(meta.title)</title>
                <link rel="stylesheet" href=(crate::styles::HREF)>
                (Raw::dangerously_create(&meta.head))
            </head>
            <body>(Raw::dangerously_create(children))</body>
        </html>
    }
    .render()
    .into_inner()
}
