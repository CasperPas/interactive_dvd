//! Subpicture (SPU) decoding and the images and files made from it.
//!
//! - [`DecodedSpu`]: control sequences ([`spu_unit`]) and 2-bit RLE
//!   ([`rle_decode`]) to pixel codes, clamped to the frame.
//! - [`palette`]: PGC YCrCb palette to RGB, contrast to alpha.
//! - [`render_button_set`]: base, selected and activated images of a button
//!   set; [`ButtonSetOverlay`] pairs collected sets with their subpicture.
//! - [`OverlayStore`]: content-named PNGs and the stored `overlays.zip`.
//! - [`VobSubWriter`]: `.idx`/`.sub` pairs for title subpicture streams.
//!
//! All input is untrusted: sizes and offsets are checked, output is clamped
//! to the frame, and malformed units give an [`SpuError`], never a panic.

mod button_set_overlay;
mod decoded_spu;
mod error;
mod overlay_archive;
pub mod palette;
pub mod render_button_set;
mod rgba_image;
pub mod rle_decode;
pub mod spu_unit;
mod stored_zip_writer;
mod vobsub_writer;

pub use button_set_overlay::{ButtonSetOverlay, RenderedOverlay};
pub use decoded_spu::DecodedSpu;
pub use error::SpuError;
pub use overlay_archive::OverlayStore;
pub use render_button_set::{ButtonImages, RenderedButtonSet};
pub use rgba_image::RgbaImage;
pub use stored_zip_writer::StoredZipWriter;
pub use vobsub_writer::{IdxHeader, VobSubWriter};
