//! The final mux: a single ffmpeg call that writes every track, tag,
//! chapter and attachment at once, with the joined video, one
//! input per audio/subtitle track placed with `-itsoffset`, the ffmetadata
//! input for global tags and chapters, and the four attachments with
//! explicit file names and MIME types. ffmpeg runs in the work directory
//! with short relative paths (Windows command-line limit).

use crate::ffmpeg_command::{common_args, strings};

/// Kind of a muxed track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

/// One audio or subtitle track.
#[derive(Debug, Clone, PartialEq)]
pub struct MuxTrack {
    pub kind: TrackKind,
    pub domain: String,
    /// Physical stream number on the disc.
    pub stream: u8,
    /// Input file relative to the work directory.
    pub input: String,
    /// Timeline start of the input's first timestamp; `None` when the
    /// input already carries timeline timestamps.
    pub offset: Option<f64>,
    /// ISO 639 language code, when the disc names one.
    pub language: Option<String>,
    pub title: String,
    /// Default flag for plain players.
    pub default: bool,
}

impl MuxTrack {
    /// Value of the per-track `DVD_TRACK` tag: `<domain>/audio/<n>` or
    /// `<domain>/subpicture/<n>`; identifies the track when reading back.
    pub fn tag(&self) -> String {
        track_tag(&self.domain, self.kind, self.stream)
    }
}

/// `<domain>/audio/<n>` or `<domain>/subpicture/<n>`: the `DVD_TRACK` tag
/// of a track, also the key of the per-track pack options.
pub fn track_tag(domain: &str, kind: TrackKind, stream: u8) -> String {
    let kind = match kind {
        TrackKind::Audio => "audio",
        TrackKind::Subtitle => "subpicture",
    };
    format!("{domain}/{kind}/{stream}")
}

/// One attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// File relative to the work directory.
    pub path: String,
    /// Name stored in the Matroska file.
    pub filename: String,
    pub mimetype: String,
}

/// Everything the final mux needs.
#[derive(Debug, Clone, PartialEq)]
pub struct MuxPlan {
    pub video: String,
    pub tracks: Vec<MuxTrack>,
    /// ffmetadata file (global tags, chapters).
    pub metadata: String,
    pub attachments: Vec<Attachment>,
}

/// Arguments of the mux into `output`. `headers_only` writes the same
/// track layout with one millisecond of media and no attachments, for
/// reading the track numbers back before the manifest exists.
pub fn mux_args(plan: &MuxPlan, output: &str, headers_only: bool) -> Vec<String> {
    let mut a = common_args();
    // Inputs keep their own timestamps: the subtitle pairs carry timeline
    // times already, the other inputs start at 0 plus `-itsoffset`.
    a.extend(strings(&["-copyts", "-i", &plan.video]));
    for t in &plan.tracks {
        if let Some(offset) = t.offset {
            a.extend(strings(&["-itsoffset", &format!("{offset:.3}")]));
        }
        a.extend(strings(&["-i", &t.input]));
    }
    let meta_input = plan.tracks.len() + 1;
    a.extend(strings(&["-f", "ffmetadata", "-i", &plan.metadata]));
    a.extend(strings(&["-map", "0:v:0"]));
    for (n, t) in plan.tracks.iter().enumerate() {
        let sel = match t.kind {
            TrackKind::Audio => "a:0",
            TrackKind::Subtitle => "s:0",
        };
        a.extend(["-map".to_owned(), format!("{}:{sel}", n + 1)]);
    }
    a.extend([
        "-map_metadata".to_owned(),
        meta_input.to_string(),
        "-map_chapters".to_owned(),
        meta_input.to_string(),
    ]);
    a.extend(strings(&["-c", "copy", "-disposition:v:0", "default"]));
    let (mut audio, mut subs) = (0, 0);
    for t in &plan.tracks {
        let spec = match t.kind {
            TrackKind::Audio => {
                audio += 1;
                format!("a:{}", audio - 1)
            }
            TrackKind::Subtitle => {
                subs += 1;
                format!("s:{}", subs - 1)
            }
        };
        let meta = |a: &mut Vec<String>, kv: String| {
            a.extend([format!("-metadata:s:{spec}"), kv]);
        };
        meta(&mut a, format!("title={}", t.title));
        meta(&mut a, format!("DVD_TRACK={}", t.tag()));
        if let Some(lang) = &t.language {
            meta(&mut a, format!("language={lang}"));
        }
        let disposition = if t.default { "default" } else { "0" };
        a.extend([format!("-disposition:{spec}"), disposition.to_owned()]);
    }
    if headers_only {
        // Not `-t 0`: with no packet at all the muxer leaves the AV1
        // CodecPrivate unfilled and the file unreadable.
        a.extend(strings(&["-t", "0.001"]));
    } else {
        for (n, att) in plan.attachments.iter().enumerate() {
            a.extend(strings(&["-attach", &att.path]));
            a.extend([
                format!("-metadata:s:t:{n}"),
                format!("mimetype={}", att.mimetype),
                format!("-metadata:s:t:{n}"),
                format!("filename={}", att.filename),
            ]);
        }
    }
    // Interleave packets by timestamp alone, not by the default 10 s window of
    // ffmpeg's muxer. With the default, a file's first block on disk can be an
    // audio packet that starts later than the video; players then take that
    // audio time as the file start and misplace seeks.
    a.extend(strings(&[
        "-max_interleave_delta",
        "0",
        "-f",
        "matroska",
        output,
    ]));
    a
}
