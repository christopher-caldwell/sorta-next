use axum::http::{Extensions, HeaderMap, StatusCode, Version};
use tower_http::compression::{
    CompressionLayer, CompressionLevel, Predicate,
    predicate::{DefaultPredicate, NotForContentType},
};

use crate::Precompressed;

/// The response compression layer for a site: brotli or gzip, whichever the client accepts
/// (brotli first), at tower-http's fastest level (brotli quality 0). Put it once, outermost,
/// over the whole site:
///
/// ```ignore
/// app::router(&state).with_state(state).layer(sorta_next::compression())
/// ```
///
/// **Why the fastest level.** A page is compressed on every request, and the encoder's
/// working memory grows with its quality. On a real site with 10 to 17 KB pages, a burst of
/// 300 requests at 30 concurrent ended at about 24 MiB with the fastest level and about
/// 97 MiB at quality 4, which is what tower-http's own default level is (not 11). Behind a
/// CDN that recompresses HTML, the origin's quality does not decide what a visitor
/// downloads. The numbers are in CONVENTIONS, "Static pages and compression". Pages declared
/// `.prerender()` are compressed once, at quality 11, by `<site> export`, and this layer
/// leaves them alone.
///
/// For another trade-off use [`compression_level`].
///
/// **Safe over everything**, including a `ServeDir` of files in front of the pages. It does
/// not compress a response that already has a `content-encoding` (a precompressed file), one
/// marked [`Precompressed`] (an exported page, an embedded asset), a range (`206`, or any
/// `content-range`), a body under 32 bytes, images, fonts, video, audio, gRPC or event
/// streams. Media is already compressed and may be served in ranges, so that layer needs no
/// predicate of its own.
pub fn compression() -> CompressionLayer<impl Predicate> {
    layer(CompressionLevel::Fastest)
}

/// [`compression()`] at another quality, from `0` (the default: fastest, largest, least
/// memory) to `11` (best, smallest; more than 12 ms for a 17 KB page, so never per request).
/// Raise it only for a site with no CDN in front and memory to spare.
/// Values above 11 are 11. Brotli takes the number as its quality; gzip uses it as its level,
/// at most 9.
///
/// ```ignore
/// .layer(sorta_next::compression_level(4))   // smaller pages, more memory per request
/// ```
pub fn compression_level(quality: u8) -> CompressionLayer<impl Predicate> {
    layer(CompressionLevel::Precise(i32::from(quality.min(11))))
}

fn layer(level: CompressionLevel) -> CompressionLayer<impl Predicate> {
    let predicate = DefaultPredicate::new()
        .and(NotForContentType::const_new("font/"))
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("audio/"))
        .and(|_: StatusCode, _: Version, _: &HeaderMap, extensions: &Extensions| {
            extensions.get::<Precompressed>().is_none()
        });
    CompressionLayer::new().br(true).gzip(true).quality(level).compress_when(predicate)
}
