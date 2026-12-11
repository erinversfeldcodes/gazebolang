#![cfg(feature = "ssr")]
// The Err(String) here is already the full explanation; an `# Errors` doc
// section would just restate it.
#![allow(clippy::missing_errors_doc)]

use s3::{AddressingStyle, Auth, Client, Credentials};

/// A random hex object key for storing a new upload — shared by every path
/// that writes into the bucket (a direct file upload, an image imported
/// from a search result), so there's one place naming the convention.
#[must_use]
pub fn random_key() -> String {
    use rand::RngExt;
    use std::fmt::Write as _;

    let bytes: [u8; 16] = rand::rng().random();
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").unwrap();
    }
    out
}

/// Uploaded-image storage: an S3-compatible bucket — Tigris in prod/preview
/// (see fly.toml/flake.nix), Garage locally (see docker-compose.yml), so the
/// whole stack stays Docker-emulatable the way the project was set up to be
/// from day one.
#[derive(Clone)]
pub struct Storage {
    client: Client,
    bucket: String,
    public_base_url: String,
    decode_gate: std::sync::Arc<crate::thumbnail::DecodeGate>,
}

impl Storage {
    /// `None` when any of the required env vars are unset — card creation
    /// then just skips the upload and keeps whatever `image_url` (e.g. a
    /// pasted link) the form already had.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let bucket = std::env::var("S3_BUCKET").ok()?;
        let endpoint = std::env::var("S3_ENDPOINT").ok()?;
        let access_key = std::env::var("S3_ACCESS_KEY").ok()?;
        let secret_key = std::env::var("S3_SECRET_KEY").ok()?;
        let public_base_url = std::env::var("S3_PUBLIC_URL").unwrap_or_else(|_| endpoint.clone());
        let region = std::env::var("S3_REGION").unwrap_or_else(|_| "auto".to_string());
        // Garage (local dev) needs path-style URLs; Tigris (prod/preview)
        // works with the default auto-detection.
        let path_style = std::env::var("S3_PATH_STYLE").is_ok_and(|v| v == "true");

        // Past this point every S3_* var the user intended to set is
        // actually present, so any further failure is a real
        // misconfiguration (bad credentials, bad endpoint) worth logging —
        // unlike the `?`s above, which just mean storage wasn't configured
        // at all, the normal/expected case in local dev.
        let credentials = Credentials::new(access_key, secret_key)
            .inspect_err(|e| {
                log::error!("storage: S3_* vars are set but building credentials failed: {e}");
            })
            .ok()?;
        let mut builder = Client::builder(&endpoint)
            .inspect_err(|e| {
                log::error!("storage: S3_* vars are set but building the client failed: {e}");
            })
            .ok()?
            .region(region)
            .auth(Auth::Static(credentials));
        if path_style {
            builder = builder.addressing_style(AddressingStyle::Path);
        }
        let client = builder
            .build()
            .inspect_err(|e| {
                log::error!("storage: S3_* vars are set but building the client failed: {e}");
            })
            .ok()?;

        Some(Self {
            client,
            bucket,
            public_base_url,
            decode_gate: crate::thumbnail::shared_gate(),
        })
    }

    /// Where this storage's public objects live — the prefix of every URL
    /// `upload` returns.
    #[must_use]
    pub fn public_url_prefix(&self) -> &str {
        self.public_base_url.trim_end_matches('/')
    }

    pub async fn upload(
        &self,
        key: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<String, String> {
        let bucket = &self.bucket;
        // Card media keys are random and never rewritten, so what's behind a
        // URL can't change: let browsers keep it for a year instead of
        // re-fetching after an hour. Other keys (health checks) are fixed
        // and rewritten, so they keep the default.
        let cache_control = if key.starts_with("cards/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        self.client
            .objects()
            .put(bucket, key)
            .content_type(content_type)
            .and_then(|put| put.cache_control(cache_control))
            .inspect_err(|e| log::error!("storage: upload to {bucket}/{key} failed: {e}"))
            .map_err(|e| e.to_string())?
            .body_bytes(bytes.to_vec())
            .send()
            .await
            .inspect_err(|e| log::error!("storage: upload to {bucket}/{key} failed: {e}"))
            .map_err(|e| e.to_string())?;
        Ok(format!("{}/{key}", self.public_url_prefix()))
    }

    /// Uploads an image for a card, plus a small preview of it when one
    /// helps (see `thumbnail::make_thumbnail`), and records the pairing in
    /// `image_thumbnails`. A thumbnail that can't be made or stored is
    /// logged and skipped — the card just falls back to showing the full
    /// image, which is no worse than before. An image over
    /// `thumbnail::MAX_IMAGE_BYTES` is refused. When no decode slot came
    /// free in time, the upload is kept, no thumbnail row is written (so the
    /// backfill retries it) and `thumbnail_pending` tells the caller.
    pub async fn upload_card_image(
        &self,
        pool: &sqlx::PgPool,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<CardImageUpload, String> {
        crate::thumbnail::check_image_size(bytes.len())?;
        let key = format!("cards/{}", random_key());
        let url = self.upload(&key, content_type, bytes).await?;
        match self.make_and_upload_thumbnail(bytes.to_vec(), &url).await {
            Thumb::Url(thumb_url) => {
                if let Err(e) = crate::db::record_thumbnail(pool, &url, &thumb_url).await {
                    log::warn!("storage: recording the thumbnail for {url} failed: {e}");
                }
                Ok(CardImageUpload {
                    url,
                    thumbnail_pending: false,
                })
            }
            Thumb::Pending => Ok(CardImageUpload {
                url,
                thumbnail_pending: true,
            }),
        }
    }

    /// The thumbnail's URL, or `image_url` itself when the original should
    /// be used as-is (already small, unsupported format, or undecodable);
    /// [`Thumb::Pending`] when no decode slot was free in time.
    pub(crate) async fn make_and_upload_thumbnail(&self, bytes: Vec<u8>, image_url: &str) -> Thumb {
        let made = self
            .decode_gate
            .run(move || crate::thumbnail::make_thumbnail(&bytes))
            .await;
        match made {
            Ok(Some(jpeg)) => {
                let key = format!("cards/{}", random_key());
                match self.upload(&key, "image/jpeg", &jpeg).await {
                    Ok(thumb_url) => Thumb::Url(thumb_url),
                    Err(e) => {
                        log::warn!("storage: uploading the thumbnail for {image_url} failed: {e}");
                        Thumb::Url(image_url.to_string())
                    }
                }
            }
            Ok(None) => Thumb::Url(image_url.to_string()),
            Err(crate::thumbnail::ThumbError::Busy { .. }) => Thumb::Pending,
            Err(e) => {
                log::warn!("storage: no thumbnail for {image_url}: {e}");
                Thumb::Url(image_url.to_string())
            }
        }
    }

    /// A storage pointed at `endpoint` (a test double), path-style.
    #[cfg(test)]
    pub(crate) fn for_test(
        endpoint: &str,
        decode_gate: std::sync::Arc<crate::thumbnail::DecodeGate>,
    ) -> Self {
        let client = Client::builder(endpoint)
            .unwrap()
            .region("auto")
            .auth(Auth::Static(Credentials::new("k", "s").unwrap()))
            .addressing_style(AddressingStyle::Path)
            .build()
            .unwrap();
        Self {
            client,
            bucket: "b".to_string(),
            public_base_url: endpoint.to_string(),
            decode_gate,
        }
    }
}

/// What `upload_card_image` did.
#[derive(Debug)]
pub struct CardImageUpload {
    /// The stored original's URL.
    pub url: String,
    /// True when the image was saved without a thumbnail because no decode
    /// slot was free in time; the backfill makes it later.
    pub thumbnail_pending: bool,
}

/// Result of trying to make a thumbnail.
#[derive(Debug)]
pub(crate) enum Thumb {
    /// The thumbnail's URL, or the original's when it is fine as it is.
    Url(String),
    /// No decode slot in time; retry later.
    Pending,
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)] // truncating noise bytes is the point
mod tests {
    use super::Storage;

    // Exercises whatever S3-compatible service S3_* points at (local Garage
    // via `just db-up && just storage-init`, or unset — in which case
    // `from_env` returns `None` and this is a no-op, same as in production
    // when storage isn't configured). Not run in CI: no S3_* vars are set
    // there, same tradeoff as the Resend-backed tests in email.rs skipping
    // without a real account.
    #[tokio::test]
    async fn upload_round_trips_against_configured_storage() {
        let Some(storage) = Storage::from_env() else {
            return;
        };
        let url = storage
            .upload("storage-test/smoke.txt", "text/plain", b"hello from garage")
            .await
            .expect("upload should succeed");
        assert!(url.ends_with("/storage-test/smoke.txt"));
    }

    use crate::thumbnail::{DecodeGate, backfill_image};
    use std::sync::Arc;
    use std::time::Duration;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn big_png() -> Vec<u8> {
        let mut seed: u32 = 1;
        let img = image::RgbImage::from_fn(1600, 1000, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(seed >> 8) as u8, (seed >> 16) as u8, (seed >> 24) as u8])
        });
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    async fn puts(server: &MockServer) -> usize {
        server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.method.as_str() == "PUT")
            .count()
    }

    #[tokio::test]
    async fn a_busy_decode_keeps_the_upload_tells_the_caller_and_the_backfill_makes_the_thumbnail()
    {
        let server = MockServer::start().await;
        Mock::given(method("PUT"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let gate = Arc::new(DecodeGate::new(1, Duration::from_millis(50)));
        let storage = Storage::for_test(&server.uri(), gate.clone());
        let pool = sqlx::PgPool::connect_lazy("postgres://unused@127.0.0.1:1/unused").unwrap();

        // Another decode holds the only slot.
        let (release, hold) = std::sync::mpsc::channel::<()>();
        let holder = {
            let gate = gate.clone();
            tokio::spawn(async move {
                gate.run(move || {
                    let _ = hold.recv();
                    Ok(())
                })
                .await
            })
        };
        while gate.in_flight() == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }

        let png = big_png();
        let uploaded = storage
            .upload_card_image(&pool, "image/png", &png)
            .await
            .expect("the upload succeeds even though no decode slot was free");
        assert!(uploaded.thumbnail_pending, "the caller is told");
        assert!(uploaded.url.starts_with(&server.uri()));
        assert_eq!(puts(&server).await, 1, "only the original was stored");

        // Later, with a free slot, the backfill makes the thumbnail.
        release.send(()).unwrap();
        holder.await.unwrap().unwrap();
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(png))
            .mount(&server)
            .await;
        let thumb_url = backfill_image(&storage, &reqwest::Client::new(), &uploaded.url)
            .await
            .unwrap();
        assert_ne!(
            thumb_url, uploaded.url,
            "a real thumbnail, not the original"
        );
        assert_eq!(puts(&server).await, 2, "the thumbnail was stored");
    }

    #[tokio::test]
    async fn the_backfill_leaves_an_image_for_later_when_no_slot_is_free() {
        let server = MockServer::start().await;
        let gate = Arc::new(DecodeGate::new(0, Duration::from_millis(20)));
        let storage = Storage::for_test(&server.uri(), gate);
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(big_png()))
            .mount(&server)
            .await;
        let err = backfill_image(
            &storage,
            &reqwest::Client::new(),
            &format!("{}/cards/x", server.uri()),
        )
        .await
        .unwrap_err();
        assert!(err.contains("no decode slot"), "{err}");
    }
}
