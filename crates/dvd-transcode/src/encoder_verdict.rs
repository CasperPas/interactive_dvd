//! What a probe run found: the verdict per bit depth, the frames ffprobe
//! reports and the one-line reason shown for a refused encoder.

use crate::encoder_probe::{FORCED_AT, MIN_FRAMES, PROBE_FRAMES};
use crate::error::TranscodeError;
use crate::ffmpeg_command::KEYFRAME_LEAD;

/// Whether an encoder works at one bit depth, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Usable,
    Refused(String),
}

impl Verdict {
    pub fn is_usable(&self) -> bool {
        matches!(self, Self::Usable)
    }

    /// The reason an encoder is not usable.
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Usable => None,
            Self::Refused(why) => Some(why),
        }
    }
}

/// The probe result of one encoder at both bit depths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderProbe {
    pub eight_bit: Verdict,
    pub ten_bit: Verdict,
}

/// `(time, keyframe)` of each `pts_time,key_frame` csv line, in either order.
pub fn parse_frames(text: &str) -> Vec<(f64, bool)> {
    text.lines()
        .filter_map(|line| {
            let mut time = None;
            let mut key = None;
            for field in line.split(',').map(str::trim) {
                if field.contains('.') {
                    time = field.parse::<f64>().ok();
                } else if field == "1" || field == "0" {
                    key = Some(field == "1");
                }
            }
            Some((time?, key?))
        })
        .collect()
}

/// Usable when the frames are all there and one keyframe sits at the
/// forced time (the first frame at or after it, within one frame).
pub fn judge_frames(frames: &[(f64, bool)]) -> Verdict {
    if frames.len() < MIN_FRAMES {
        return Verdict::Refused(format!("wrote {} of {PROBE_FRAMES} frames", frames.len()));
    }
    let frame = 1.0 / 25.0;
    let forced = FORCED_AT - KEYFRAME_LEAD - 1e-6;
    let kept = frames
        .iter()
        .any(|&(t, key)| key && t >= forced && t < FORCED_AT + frame);
    if kept {
        Verdict::Usable
    } else {
        Verdict::Refused("the forced keyframe is ignored".into())
    }
}

/// A one-line reason for a failed probe: the first message of ffmpeg's error
/// output (the root cause), without the `[component @ address]` prefix.
pub fn verdict_text(e: &TranscodeError) -> String {
    match e {
        TranscodeError::TimedOut { seconds, .. } => format!("timed out after {seconds} s"),
        TranscodeError::Process { status, detail, .. } if detail.trim().is_empty() => {
            format!("ffmpeg exited with {status}")
        }
        TranscodeError::Process { detail, .. } => first_message(detail),
        other => first_message(&other.to_string()),
    }
}

/// The first `" | "`-separated message of `text`, without a leading
/// `[component @ address] `, cut to a length that fits one line.
fn first_message(text: &str) -> String {
    const LIMIT: usize = 120;
    let first = text.split(" | ").next().unwrap_or(text).trim();
    let message = match first.strip_prefix('[') {
        Some(rest) => rest.split_once("] ").map_or(first, |(_, m)| m),
        None => first,
    };
    if message.chars().count() > LIMIT {
        let cut: String = message.chars().take(LIMIT).collect();
        format!("{cut}...")
    } else {
        message.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(keys: &[f64]) -> Vec<(f64, bool)> {
        (0..25)
            .map(|i| {
                let t = f64::from(i) * 0.04;
                (t, keys.iter().any(|k| (k - t).abs() < 1e-9))
            })
            .collect()
    }

    #[test]
    fn a_keyframe_at_the_forced_time_is_usable() {
        assert_eq!(judge_frames(&frames(&[0.52])), Verdict::Usable);
        assert_eq!(judge_frames(&frames(&[0.0, 0.52])), Verdict::Usable);
    }

    #[test]
    fn a_missing_forced_keyframe_is_refused() {
        assert_eq!(
            judge_frames(&frames(&[0.0])),
            Verdict::Refused("the forced keyframe is ignored".into())
        );
        assert_eq!(
            judge_frames(&frames(&[0.36])),
            Verdict::Refused("the forced keyframe is ignored".into())
        );
    }

    #[test]
    fn too_few_frames_are_refused_with_the_count() {
        assert_eq!(
            judge_frames(&frames(&[0.52])[..10]),
            Verdict::Refused("wrote 10 of 25 frames".into())
        );
    }

    #[test]
    fn frame_lines_parse_in_either_field_order() {
        let text = "0.000000,1\n0.040000,0\nN/A,1\n0.520000,1\n";
        assert_eq!(
            parse_frames(text),
            vec![(0.0, true), (0.04, false), (0.52, true)]
        );
        assert_eq!(parse_frames("1,0.520000\n"), vec![(0.52, true)]);
    }

    #[test]
    fn first_message_drops_the_component_prefix_and_later_lines() {
        let detail = "[av1_nvenc @ 0x1f] No capable devices found | [vost#0:0] Error";
        assert_eq!(first_message(detail), "No capable devices found");
        assert_eq!(first_message("plain message"), "plain message");
        let long = "x".repeat(200);
        assert_eq!(first_message(&long).chars().count(), 123);
    }

    #[test]
    fn a_timeout_is_named_in_the_reason() {
        let e = TranscodeError::TimedOut {
            tool: "ffmpeg".into(),
            seconds: 10,
        };
        assert_eq!(verdict_text(&e), "timed out after 10 s");
    }
}
