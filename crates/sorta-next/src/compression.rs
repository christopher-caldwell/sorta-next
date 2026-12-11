use axum::http::{Extensions, HeaderMap, StatusCode, Version};
use tower_http::compression::{
    CompressionLayer, CompressionLevel, Predicate,
    predicate::{DefaultPredicate, NotForContentType},
};

use crate::Precompressed;

/// The quality [`compression()`] uses: brotli quality 4 (gzip level 4).
const DEFAULT_QUALITY: u8 = 4;

/// The response compression layer for a site: brotli or gzip, whichever the client accepts
/// (brotli first), at quality 4. Put it once, outermost, over the whole site:
///
/// ```ignore
/// app::router().with_state(state).layer(sorta_next::compression())
/// ```
///
/// **Why quality 4.** A page is compressed on every request, and the encoder's working
/// memory grows with its quality. Measured on `examples/calendar`'s pages and a 44 KB
/// listing page, one encoder at brotli quality 4 peaks at about 1.2 MB of heap, against 0.2
/// MB at quality 0 (what `tower_http`'s "fastest" level is) and 4.3 MB at quality 11
/// (tower-http's "default", the best); its output is about 17% smaller than quality 0's,
/// where quality 11's is 30% smaller. The numbers, and the resident memory of a server under
/// load, are in CONVENTIONS, "Static pages and compression". Pages declared `.prerender()`
/// are compressed once, at quality 11, by `<site> export`, and this layer leaves them alone.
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
    compression_level(DEFAULT_QUALITY)
}

/// [`compression()`] at another quality, from `0` (fastest, largest, least memory) to `11`
/// (best, smallest, most memory; more than 12 ms for a 17 KB page, so never per request).
/// Values above 11 are 11. Brotli takes the number as its quality; gzip uses it as its level,
/// at most 9.
///
/// ```ignore
/// .layer(sorta_next::compression_level(1))   // the least memory
/// ```
pub fn compression_level(quality: u8) -> CompressionLayer<impl Predicate> {
    let predicate = DefaultPredicate::new()
        .and(NotForContentType::const_new("font/"))
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("audio/"))
        .and(|_: StatusCode, _: Version, _: &HeaderMap, extensions: &Extensions| {
            extensions.get::<Precompressed>().is_none()
        });
    CompressionLayer::new()
        .br(true)
        .gzip(true)
        .quality(CompressionLevel::Precise(i32::from(quality.min(11))))
        .compress_when(predicate)
}
