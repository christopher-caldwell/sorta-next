use sorta_next::prelude::*;

pub fn layout(meta: &Meta, children: &Markup) -> impl Renderable {
    rsx! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <title>(meta.title)</title>
                <link rel="stylesheet" href=(crate::styles::HREF)>
                (&meta.head)
            </head>
            <body>(children)</body>
        </html>
    }
}
