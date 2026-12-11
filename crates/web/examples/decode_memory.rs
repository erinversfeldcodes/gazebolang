//! In-process peak-memory measurement of `thumbnail::make_thumbnail`
//! (ticket #104). Needs no database and does not start the server.
//!
//! One case per process, so `VmHWM` (peak resident set, from
//! `/proc/self/status`) is that case's own:
//!
//! ```text
//! decode_memory <jpeg|png|webp> <WIDTH> <HEIGHT> <N>
//! ```
//!
//! It builds a `WIDTH`x`HEIGHT` test image, encodes it, drops the pixels,
//! resets the peak counter (`/proc/self/clear_refs`), then runs `N`
//! `make_thumbnail` calls at once on `N` threads and prints one table row.
//! Run every case with `scripts/decode-memory.sh`. Linux only.

// Truncating noise bytes and MB figures is the point of a test image.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use std::io::Cursor;
use std::sync::{Arc, Barrier};

fn status_kb(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("/proc/self/status (Linux only)")
        .lines()
        .find_map(|l| {
            l.strip_prefix(field)?
                .trim()
                .strip_suffix("kB")?
                .trim()
                .parse()
                .ok()
        })
        .unwrap_or_else(|| panic!("{field} not in /proc/self/status"))
}

fn mb(kb: u64) -> u64 {
    kb / 1024
}

/// A photo-like test image: smooth gradients plus a little noise, so the
/// encoded size is realistic (a few MB), not the incompressible worst case.
fn encode(format: &str, width: u32, height: u32) -> Vec<u8> {
    let mut seed: u32 = 7;
    let img = image::RgbImage::from_fn(width, height, |x, y| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = ((seed >> 24) & 7) as u8;
        image::Rgb([
            ((x * 255 / width) as u8).wrapping_add(noise),
            ((y * 255 / height) as u8).wrapping_add(noise),
            (((x + y) * 255 / (width + height)) as u8).wrapping_add(noise),
        ])
    });
    let mut out = Vec::new();
    match format {
        "jpeg" => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
            .encode_image(&img)
            .unwrap(),
        "png" => img
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap(),
        "webp" => img
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::WebP)
            .unwrap(),
        other => panic!("unknown format {other}"),
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 || args.len() > 7 {
        eprintln!("usage: decode_memory <jpeg|png|webp> <WIDTH> <HEIGHT> <N> [PAD_MIB [COPIES]]");
        std::process::exit(2);
    }
    let (format, width, height, n) = (&args[1], &args[2], &args[3], &args[4]);
    // PAD_MIB: append zero bytes (decoders ignore trailing data) so the file
    // is that size, to measure an upload at the byte cap.
    let pad_mib: usize = args.get(5).map_or(0, |v| v.parse().unwrap());
    // COPIES: extra whole-file buffers held while decoding, standing in for
    // the upload path's multipart field bytes and `to_vec` copies.
    let copies: usize = args.get(6).map_or(0, |v| v.parse().unwrap());
    let (width, height, n): (u32, u32, usize) = (
        width.parse().unwrap(),
        height.parse().unwrap(),
        n.parse().unwrap(),
    );
    let mut encoded = encode(format, width, height);
    if pad_mib > 0 {
        encoded.resize(pad_mib * 1_048_576, 0);
    }
    let bytes = Arc::new(encoded);
    // Held for the whole run, per decode in flight, like the upload path's.
    let held: Vec<Vec<Vec<u8>>> = (0..n)
        .map(|_| (0..copies).map(|_| bytes.to_vec()).collect())
        .collect();
    // Reset the peak so building the test image is not counted.
    std::fs::write("/proc/self/clear_refs", "5").expect("reset VmHWM");
    let baseline = status_kb("VmRSS:");

    let started = std::time::Instant::now();
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|_| {
            let (bytes, barrier) = (bytes.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                web::thumbnail::make_thumbnail(&bytes)
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    drop(held);
    let elapsed_ms = started.elapsed().as_millis();
    let peak = status_kb("VmHWM:");
    let outcome = match &results[0] {
        Ok(Some(t)) => format!("thumbnail {} KB", t.len() / 1024),
        Ok(None) => "original used".to_string(),
        Err(e) => format!("refused: {e}"),
    };
    println!(
        "| {format} | {width}x{height} ({:.1} MP) | {n} | {copies} | {:.1} | {} | {} | {elapsed_ms} | {outcome} |",
        f64::from(width) * f64::from(height) / 1e6,
        bytes.len() as f64 / 1_048_576.0,
        mb(baseline),
        mb(peak),
    );
}
