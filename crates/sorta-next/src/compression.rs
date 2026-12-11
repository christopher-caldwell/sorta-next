use axum::http::{Extensions, HeaderMap, StatusCode, Version};
use tower_http::compression::{
    CompressionLayer, CompressionLevel, Predicate,
    predicate::{DefaultPredicate, NotForContentType},
};

use crate::Precompressed;

/// The response compression layer for rendered pages: brotli or gzip, whichever the client
/// accepts (brotli first), at the **fastest** level. This is the default for a site:
///
/// ```ignore
/// app::router().with_state(state).layer(sorta_next::compression())
/// ```
///
/// Why the fastest level: a page is compressed on every request, and default-level brotli
/// needs far more working memory per concurrent response. On `examples/calendar` at 50
/// concurrent requests it added about 9 MB of resident memory over no compression, the
/// fastest level about 2 MB, for output roughly 40% larger than an exported page's. Pages declared `.prerender()` and
/// exported are compressed once, at the best level, by `<site> export`, and this layer
/// leaves them alone, as it does embedded assets (it never compresses a response that
/// already has a `content-encoding`, nor one marked [`Precompressed`](crate::Precompressed)).
///
/// For another level, build the layer yourself:
/// `tower_http::compression::CompressionLayer::new().quality(CompressionLevel::Default)`.
///
/// Also skipped: responses under 32 bytes, images, fonts, video, audio, gRPC and event
/// streams. Media is already compressed and may be served in ranges, so this layer is safe
/// on the whole site, including a `ServeDir` of images, fonts or videos.
pub fn compression() -> CompressionLayer<impl Predicate> {
    let predicate = DefaultPredicate::new()
        .and(NotForContentType::const_new("font/"))
        .and(NotForContentType::const_new("video/"))
        .and(NotForContentType::const_new("audio/"))
        .and(|_: StatusCode, _: Version, _: &HeaderMap, extensions: &Extensions| {
            extensions.get::<Precompressed>().is_none()
        });
    CompressionLayer::new().br(true).gzip(true).quality(CompressionLevel::Fastest).compress_when(predicate)
}
