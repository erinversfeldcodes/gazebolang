#![cfg(feature = "ssr")]
//! Small previews of uploaded card images. The card grid and the review
//! screen show these (a few tens of KB) instead of the full-size original
//! (often 200-800 KB); the full image loads only on a card's own page.

// The Err(String) is already the full explanation, as in storage.rs.
#![allow(clippy::missing_errors_doc)]

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ImageFormat, ImageReader};
use std::io::Cursor;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::Semaphore;

/// Longest edge of a thumbnail, in pixels. Enough to look sharp when a
/// card is shown at ~300-400 CSS pixels wide on a high-density screen.
pub const THUMB_MAX_DIM: u32 = 640;

/// JPEG quality of generated thumbnails.
const THUMB_QUALITY: u8 = 80;

/// An image already this small (in both pixels and bytes) is used as-is:
/// re-encoding it would only cost quality (and, for a small PNG, likely
/// grow it).
const SKIP_BELOW_BYTES: usize = 60_000;

/// Refuse to decode anything claiming more pixels than this. See the
/// measurement in `examples/decode_memory.rs` (and the pull request's table)
/// for what a decode at this size costs.
pub const MAX_PIXELS: u64 = 16_000_000;

/// Longest edge accepted, so a thin strip cannot slip under the pixel cap
/// while still being absurd.
pub const MAX_EDGE: u32 = 8192;

/// Largest image upload accepted, in bytes. Audio and video keep the
/// router's larger body limit; an image is refused above this.
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;

/// Decodes allowed at once, across all requests and the backfill.
pub const DECODE_CONCURRENCY: usize = 1;

/// How long a caller waits for a decode slot before giving up. One decode
/// at the pixel cap takes well under a second (see the measurement), so a
/// wait this long means the server is badly backed up; the upload is then
/// kept without a thumbnail and the backfill retries.
pub const DECODE_WAIT: Duration = Duration::from_secs(20);

/// `Err` when an upload is over [`MAX_IMAGE_BYTES`].
pub fn check_image_size(len: usize) -> Result<(), String> {
    if len > MAX_IMAGE_BYTES {
        return Err(format!(
            "image is {len} bytes; the limit is {MAX_IMAGE_BYTES}"
        ));
    }
    Ok(())
}

/// Why a thumbnail was not made.
#[derive(Debug)]
pub enum ThumbError {
    /// No decode slot came free within the wait. The image itself is fine;
    /// a later backfill makes the thumbnail.
    Busy { waited: Duration, in_flight: usize },
    /// The bytes cannot be (or must not be) decoded.
    Failed(String),
}

impl std::fmt::Display for ThumbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy { waited, in_flight } => write!(
                f,
                "no decode slot after {waited:?} ({in_flight} decodes in flight)"
            ),
            Self::Failed(e) => f.write_str(e),
        }
    }
}

/// Limits how many blocking decodes run at once. The slot is owned by the
/// blocking task itself, so it is released when the decode finishes, not
/// when the caller stops waiting for it.
pub struct DecodeGate {
    slots: Arc<Semaphore>,
    capacity: usize,
    wait: Duration,
}

impl DecodeGate {
    #[must_use]
    pub fn new(capacity: usize, wait: Duration) -> Self {
        Self {
            slots: Arc::new(Semaphore::new(capacity)),
            capacity,
            wait,
        }
    }

    /// Decodes currently holding a slot.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.capacity - self.slots.available_permits()
    }

    /// Runs `work` on the blocking pool once a slot is free.
    pub async fn run<T, F>(&self, work: F) -> Result<T, ThumbError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, String> + Send + 'static,
    {
        let acquired = tokio::time::timeout(self.wait, self.slots.clone().acquire_owned()).await;
        let Ok(acquired) = acquired else {
            let in_flight = self.in_flight();
            log::warn!(
                "thumbnail: no decode slot after {:?} ({in_flight} decodes in flight); \
                 keeping the upload without a thumbnail, the backfill will retry",
                self.wait
            );
            return Err(ThumbError::Busy {
                waited: self.wait,
                in_flight,
            });
        };
        let permit = acquired.map_err(|e| ThumbError::Failed(e.to_string()))?;
        // No await between acquiring and spawning: the permit moves into the
        // blocking task, which drops it only when `work` returns.
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await
        .map_err(|e| ThumbError::Failed(e.to_string()))?
        .map_err(ThumbError::Failed)
    }
}

static GATE: LazyLock<Arc<DecodeGate>> =
    LazyLock::new(|| Arc::new(DecodeGate::new(DECODE_CONCURRENCY, DECODE_WAIT)));

/// The process-wide decode gate shared by uploads and the backfill.
#[must_use]
pub fn shared_gate() -> Arc<DecodeGate> {
    GATE.clone()
}

/// A JPEG thumbnail of `bytes` no larger than [`THUMB_MAX_DIM`] on its
/// longest edge, or `Ok(None)` when the original should just be used: it's
/// already small, it isn't a format we resize (e.g. GIF, which may be
/// animated), or the re-encoded result wouldn't be smaller. `Err` means the
/// bytes aren't a decodable image at all.
///
/// Transparency is flattened onto white — JPEG has no alpha, and card
/// images are shown on a light background.
pub fn make_thumbnail(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let reader = || ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let format = reader()
        .map_err(|e| e.to_string())?
        .format()
        .ok_or_else(|| "unrecognised image format".to_string())?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Ok(None);
    }
    let (width, height) = reader()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS || width.max(height) > MAX_EDGE {
        return Err(format!("image too large to process ({width}x{height})"));
    }
    if width.max(height) <= THUMB_MAX_DIM && bytes.len() <= SKIP_BELOW_BYTES {
        return Ok(None);
    }

    let decoded = reader()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let resized = if width.max(height) > THUMB_MAX_DIM {
        decoded.resize(THUMB_MAX_DIM, THUMB_MAX_DIM, FilterType::Triangle)
    } else {
        decoded
    };

    let rgba = resized.to_rgba8();
    let (out_width, out_height) = rgba.dimensions();
    let mut rgb = Vec::with_capacity(out_width as usize * out_height as usize * 3);
    for pixel in rgba.pixels() {
        let [red, green, blue, alpha] = pixel.0;
        let alpha = u16::from(alpha);
        // Composite over white: c*a + 255*(1-a).
        for channel in [red, green, blue] {
            let blended = (u16::from(channel) * alpha + 255 * (255 - alpha)) / 255;
            rgb.push(u8::try_from(blended).unwrap_or(255));
        }
    }

    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, THUMB_QUALITY)
        .encode(&rgb, out_width, out_height, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok((out.len() < bytes.len()).then_some(out))
}

/// What one backfill batch did.
#[derive(Debug, serde::Serialize)]
pub struct BackfillSummary {
    /// Images that now have a thumbnail row (a real thumbnail, or a marker
    /// that the original is fine as it is).
    pub processed: usize,
    /// Of those, how many got a new, smaller thumbnail.
    pub thumbnails_made: usize,
    /// Downloads/uploads that failed and will be retried by a later batch.
    pub failed: usize,
    /// Images still without a thumbnail row after this batch.
    pub remaining: i64,
}

/// Largest original the backfill will download.
const MAX_DOWNLOAD_BYTES: usize = 15 * 1024 * 1024;

async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let response = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("status {}", response.status()));
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_DOWNLOAD_BYTES {
        return Err(format!("{} bytes is over the limit", bytes.len()));
    }
    Ok(bytes.to_vec())
}

/// One backfill step: downloads the original and makes (and stores) its
/// thumbnail. Returns the thumbnail URL, or the image URL itself when the
/// original is fine as it is. `Err` (no decode slot, download failed) leaves
/// the image for a later batch.
pub(crate) async fn backfill_image(
    storage: &crate::storage::Storage,
    client: &reqwest::Client,
    url: &str,
) -> Result<String, String> {
    let bytes = download(client, url).await?;
    match storage.make_and_upload_thumbnail(bytes, url).await {
        crate::storage::Thumb::Url(thumb_url) => Ok(thumb_url),
        crate::storage::Thumb::Pending => Err("no decode slot free".to_string()),
    }
}

/// Makes thumbnails for up to `limit` already-stored card images that don't
/// have one. Safe to call repeatedly: finished images get a row (even when
/// the original is used as-is) so they're never reprocessed; transient
/// failures leave no row and are retried next time.
pub async fn backfill_thumbnails(
    storage: &crate::storage::Storage,
    pool: &sqlx::PgPool,
    limit: i64,
) -> Result<BackfillSummary, String> {
    let (urls, _) = crate::db::images_without_thumbnails(pool, storage.public_url_prefix(), limit)
        .await
        .map_err(|e| e.to_string())?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let (mut processed, mut made, mut failed) = (0, 0, 0);
    for url in &urls {
        let thumb_url = match backfill_image(storage, &client, url).await {
            Ok(thumb_url) => thumb_url,
            Err(e) => {
                log::warn!("thumbnail backfill: {url} failed, will retry: {e}");
                failed += 1;
                continue;
            }
        };
        if let Err(e) = crate::db::record_thumbnail(pool, url, &thumb_url).await {
            log::warn!("thumbnail backfill: recording {url} failed: {e}");
            failed += 1;
            continue;
        }
        processed += 1;
        if thumb_url != *url {
            made += 1;
        }
    }
    let (_, remaining) = crate::db::images_without_thumbnails(pool, storage.public_url_prefix(), 0)
        .await
        .map_err(|e| e.to_string())?;
    Ok(BackfillSummary {
        processed,
        thumbnails_made: made,
        failed,
        remaining,
    })
}

#[derive(Debug, serde::Deserialize)]
pub struct BackfillQuery {
    limit: Option<i64>,
}

/// `POST /api/admin/backfill-thumbnails?limit=20` — signed-in users only.
/// Processes one small batch (the machine is small; callers loop until
/// `remaining` is 0) and returns what it did.
pub async fn backfill_handler(
    axum::extract::State(state): axum::extract::State<crate::state::AppState>,
    cookies: tower_cookies::Cookies,
    axum::extract::Query(query): axum::extract::Query<BackfillQuery>,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    if crate::auth::require_user(&state.db_pool, &cookies)
        .await
        .is_err()
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(storage) = &state.storage else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "image storage isn't configured",
        )
            .into_response();
    };
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    match backfill_thumbnails(storage, &state.db_pool, limit).await {
        Ok(summary) => axum::Json(summary).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)] // truncating noise bytes is the point
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, Rgba};

    /// Deterministic noise, so the encoded image is genuinely large.
    fn noisy_png(width: u32, height: u32) -> Vec<u8> {
        let mut seed: u32 = 12345;
        let img = ImageBuffer::from_fn(width, height, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgb([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8])
        });
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
            .unwrap();
        out
    }

    fn dimensions(bytes: &[u8]) -> (u32, u32) {
        ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap()
    }

    #[test]
    fn a_large_image_becomes_a_much_smaller_jpeg_within_the_size_cap() {
        let original = noisy_png(1600, 1000);
        let thumb = make_thumbnail(&original).unwrap().expect("a thumbnail");
        assert_eq!(
            ImageReader::new(Cursor::new(&thumb))
                .with_guessed_format()
                .unwrap()
                .format(),
            Some(ImageFormat::Jpeg)
        );
        let (w, h) = dimensions(&thumb);
        assert_eq!(w, THUMB_MAX_DIM, "the longest edge is capped");
        assert_eq!(h, 400, "aspect ratio is kept (1600x1000 -> 640x400)");
        assert!(
            thumb.len() * 5 < original.len(),
            "{} vs {}",
            thumb.len(),
            original.len()
        );
    }

    #[test]
    fn a_small_image_is_used_as_is() {
        assert!(make_thumbnail(&noisy_png(40, 40)).unwrap().is_none());
    }

    #[test]
    fn transparency_is_flattened_onto_white() {
        // Fully transparent, but with noisy colour data underneath so the
        // PNG is big enough to be thumbnailed.
        let mut seed: u32 = 99;
        let img = ImageBuffer::from_fn(1200, 900, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Rgba([
                (seed >> 8) as u8,
                (seed >> 16) as u8,
                (seed >> 24) as u8,
                0u8,
            ])
        });
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let thumb = make_thumbnail(&png).unwrap().expect("a thumbnail");
        let decoded = image::load_from_memory(&thumb).unwrap().to_rgb8();
        let p = decoded.get_pixel(10, 10);
        assert!(p.0.iter().all(|c| *c >= 250), "expected ~white, got {p:?}");
    }

    #[test]
    fn garbage_and_empty_input_are_errors_not_panics() {
        assert!(make_thumbnail(b"definitely not an image").is_err());
        assert!(make_thumbnail(&[]).is_err());
    }

    #[test]
    fn a_truncated_image_is_an_error() {
        let png = noisy_png(900, 900);
        assert!(make_thumbnail(&png[..png.len() / 2]).is_err());
    }

    // --- bounds (ticket #104) ---

    #[test]
    fn an_image_over_the_pixel_cap_is_refused_before_decoding() {
        // 4001x4001 = 16.008 MP, just over MAX_PIXELS; flat colour so the
        // PNG is tiny and a decode would have been wasteful.
        let img = ImageBuffer::from_pixel(4001, 4001, Rgb([9u8, 9, 9]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let err = make_thumbnail(&png).unwrap_err();
        assert!(err.contains("too large"), "{err}");
    }

    #[test]
    fn an_image_over_the_edge_limit_is_refused_even_under_the_pixel_cap() {
        let img = ImageBuffer::from_pixel(MAX_EDGE + 1, 2, Rgb([9u8, 9, 9]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        assert!(make_thumbnail(&png).unwrap_err().contains("too large"));
    }

    #[test]
    fn the_byte_cap_refuses_an_oversized_upload() {
        assert!(check_image_size(MAX_IMAGE_BYTES).is_ok());
        assert!(check_image_size(MAX_IMAGE_BYTES + 1).is_err());
    }

    #[tokio::test]
    async fn a_decode_slot_is_held_until_the_blocking_decode_finishes() {
        let gate = Arc::new(DecodeGate::new(1, Duration::from_millis(100)));
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
        let first = {
            let gate = gate.clone();
            tokio::spawn(async move {
                gate.run(move || {
                    started_tx.send(()).unwrap();
                    let _ = release_rx.recv();
                    Ok(())
                })
                .await
            })
        };
        tokio::task::spawn_blocking(move || started_rx.recv().unwrap())
            .await
            .unwrap();
        assert_eq!(gate.in_flight(), 1);

        // Cancel the caller mid-decode: the decode is still running, so the
        // slot must still be taken.
        first.abort();
        let _ = first.await;
        assert_eq!(gate.in_flight(), 1, "slot freed when only the caller left");
        assert!(matches!(
            gate.run(|| Ok(())).await,
            Err(ThumbError::Busy { in_flight: 1, .. })
        ));

        // Once the decode itself finishes, the slot comes back.
        release_tx.send(()).unwrap();
        for _ in 0..100 {
            if gate.in_flight() == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(gate.in_flight(), 0);
        assert!(gate.run(|| Ok(7)).await.is_ok());
    }

    #[tokio::test]
    async fn decodes_beyond_the_capacity_wait_and_time_out_as_busy() {
        let gate = Arc::new(DecodeGate::new(2, Duration::from_millis(50)));
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Arc::new(std::sync::Mutex::new(release_rx));
        let mut running = Vec::new();
        for _ in 0..2 {
            let (gate, rx) = (gate.clone(), release_rx.clone());
            running.push(tokio::spawn(async move {
                gate.run(move || {
                    let _ = rx.lock().unwrap().recv();
                    Ok(())
                })
                .await
            }));
        }
        while gate.in_flight() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let waited = std::time::Instant::now();
        let err = gate.run(|| Ok(())).await.unwrap_err();
        assert!(waited.elapsed() >= Duration::from_millis(50));
        assert!(
            matches!(err, ThumbError::Busy { in_flight: 2, waited } if waited == Duration::from_millis(50)),
            "{err:?}"
        );
        release_tx.send(()).unwrap();
        release_tx.send(()).unwrap();
        for r in running {
            r.await.unwrap().unwrap();
        }
    }
}
