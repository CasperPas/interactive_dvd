//! Window capture for scripted runs: asks eframe for the next rendered
//! frame and writes it as a PNG.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui;

/// Outcome of a capture once the frame arrived: `Ok(size)` or an error.
pub type CaptureResult = Arc<Mutex<Option<Result<[usize; 2], String>>>>;

/// Requests a capture of the next frame into `path`.
pub fn request(ctx: &egui::Context, path: PathBuf) -> CaptureResult {
    let result: CaptureResult = Arc::new(Mutex::new(None));
    let slot = result.clone();
    let wake = ctx.clone();
    ctx.request_screenshot(move |image| {
        let outcome = write_png(&path, &image);
        if let Ok(mut s) = slot.lock() {
            *s = Some(outcome);
        }
        wake.request_repaint();
    });
    result
}

fn write_png(path: &Path, image: &egui::ColorImage) -> Result<[usize; 2], String> {
    let [w, h] = image.resolution();
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let rgba: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
    writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    Ok([w, h])
}
