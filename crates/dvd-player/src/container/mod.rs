//! Reading what the player needs from a file before playing it.
//!
//! Interactive detection reads only Matroska metadata: the EBML header, the
//! segment's top-level elements up to the first cluster, the SeekHead
//! targets (Tags, Attachments) and then the two attachments by offset. The
//! media payload is never scanned. Everything read is untrusted: element
//! sizes are checked against the file and capped, zip entries are looked up
//! only by names the manifest gives, and images are size-limited.

mod container_error;
mod ebml_reader;
mod interactive_bundle;
mod matroska_probe;
mod overlay_images;
mod stored_zip_reader;

pub use container_error::ContainerError;
pub use interactive_bundle::{
    Detection, FORMAT_TAG, InteractiveBundle, SUPPORTED_FORMAT_MAJOR, detect,
};
pub use matroska_probe::{AttachmentRef, MatroskaInfo, probe_matroska, read_attachment};
pub use overlay_images::{OverlayImage, decode_png};
pub use stored_zip_reader::StoredZip;
