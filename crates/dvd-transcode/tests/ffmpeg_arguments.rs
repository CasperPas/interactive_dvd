//! Argument vectors of the ffmpeg runs: segment encode, codec settings,
//! concat join, silence and the final mux.

use dvd_transcode::ffmpeg_command::{
    AudioOutput, SegmentEncode, concat_args, segment_encode_args, video_codec_args,
};
use dvd_transcode::matroska_mux::{Attachment, MuxPlan, MuxTrack, TrackKind, mux_args};
use dvd_transcode::silence_padding::{SilenceFormat, silence_args};
use dvd_transcode::{AudioCodec, Deinterlace, VideoCodec, VideoSettings};

fn video(codec: VideoCodec, ten_bit: bool) -> VideoSettings {
    VideoSettings {
        codec,
        quality: 24,
        preset: codec.default_preset().to_owned(),
        ten_bit,
        deinterlace: Deinterlace::Bwdif,
        upscale: false,
        advanced: Default::default(),
    }
}

/// Value following `flag`.
fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).map(String::as_str)
}

#[test]
fn segment_encode_keeps_source_clock_and_forces_cell_keyframes() {
    let v = video(VideoCodec::SvtAv1, true);
    let audio = [AudioOutput {
        stream_id: 0x80,
        codec: AudioCodec::Copy,
        bitrate_kbps: 192,
        file: "enc/s.ac3-0.mka.part".into(),
    }];
    let args = segment_encode_args(&SegmentEncode {
        input: "segments/s.vob",
        video_file: "enc/s.video.mkv.part",
        filter: "setdar=16/9",
        keyframes: &[0.3, 5.005],
        frames_per_second: 25.0,
        video: &v,
        audio: &audio,
    });
    assert!(args.contains(&"-copyts".to_owned()));
    assert_eq!(after(&args, "-i"), Some("segments/s.vob"));
    assert_eq!(after(&args, "-force_key_frames"), Some("0.299000,5.004000"));
    assert_eq!(after(&args, "-vf"), Some("setdar=16/9"));
    assert_eq!(after(&args, "-fps_mode"), Some("passthrough"));
    assert!(args.contains(&"0:i:0x80".to_owned()));
    assert!(args.contains(&"enc/s.ac3-0.mka.part".to_owned()));
    // Video output comes before the audio outputs.
    let v_out = args.iter().position(|a| a == "enc/s.video.mkv.part");
    let a_out = args.iter().position(|a| a == "enc/s.ac3-0.mka.part");
    assert!(v_out < a_out);
}

#[test]
fn codec_settings_map_to_encoder_options() {
    let svt = video_codec_args(&video(VideoCodec::SvtAv1, true));
    assert_eq!(after(&svt, "-c:v"), Some("libsvtav1"));
    assert_eq!(after(&svt, "-crf"), Some("24"));
    assert_eq!(after(&svt, "-pix_fmt"), Some("yuv420p10le"));
    let x265 = video_codec_args(&video(VideoCodec::X265, false));
    assert_eq!(after(&x265, "-forced-idr"), Some("1"));
    assert_eq!(after(&x265, "-pix_fmt"), Some("yuv420p"));
    let nvenc = video_codec_args(&video(VideoCodec::HevcNvenc, true));
    assert_eq!(after(&nvenc, "-cq"), Some("24"));
    assert_eq!(after(&nvenc, "-preset"), Some("p5"));
    assert_eq!(after(&nvenc, "-pix_fmt"), Some("p010le"));
    let amf = video_codec_args(&video(VideoCodec::HevcAmf, false));
    assert_eq!(after(&amf, "-qp_p"), Some("24"));
}

#[test]
fn concat_and_silence_runs() {
    let c = concat_args("mux/video.ffconcat", "mux/video.mkv");
    assert_eq!(after(&c, "-f"), Some("concat"));
    assert_eq!(after(&c, "-c"), Some("copy"));
    assert_eq!(c.last().map(String::as_str), Some("mux/video.mkv"));
    let format = SilenceFormat {
        encoder: "ac3".into(),
        sample_rate: 48_000,
        channel_layout: "5.1(side)".into(),
        sample_fmt: None,
    };
    let s = silence_args(&format, 12.5, Some(64), "mux/a.silence.mka");
    assert_eq!(after(&s, "-i"), Some("anullsrc=r=48000:cl=5.1(side)"));
    assert_eq!(after(&s, "-t"), Some("12.500"));
    assert_eq!(after(&s, "-b:a"), Some("64k"));
}

fn plan() -> MuxPlan {
    MuxPlan {
        video: "mux/video.mkv".into(),
        tracks: vec![
            MuxTrack {
                kind: TrackKind::Audio,
                domain: "vts1t".into(),
                stream: 0,
                input: "mux/a-vts1t-ac3-0.mka".into(),
                offset: Some(4.067),
                language: Some("en".into()),
                title: "VTS 1 titles audio 0".into(),
                default: true,
            },
            MuxTrack {
                kind: TrackKind::Subtitle,
                domain: "vts1t".into(),
                stream: 1,
                input: "mux/s-vts1t-sp1.idx".into(),
                offset: None,
                language: None,
                title: "VTS 1 titles subpicture 1".into(),
                default: false,
            },
        ],
        metadata: "mux/metadata.txt".into(),
        attachments: vec![Attachment {
            path: "mux/manifest.json".into(),
            filename: "manifest.json".into(),
            mimetype: "application/json".into(),
        }],
    }
}

#[test]
fn final_mux_places_tracks_and_tags_them() {
    let p = plan();
    let a = mux_args(&p, "out.mkv.part", false);
    let joined = a.join(" ");
    assert!(joined.contains("-itsoffset 4.067 -i mux/a-vts1t-ac3-0.mka"));
    assert!(joined.contains("-f ffmetadata -i mux/metadata.txt"));
    assert!(joined.contains("-map 1:a:0 -map 2:s:0"));
    assert!(joined.contains("-map_metadata 3 -map_chapters 3"));
    assert!(joined.contains("-metadata:s:a:0 DVD_TRACK=vts1t/audio/0"));
    assert!(joined.contains("-metadata:s:s:0 DVD_TRACK=vts1t/subpicture/1"));
    assert!(joined.contains("-metadata:s:a:0 language=en"));
    assert!(joined.contains("-disposition:a:0 default"));
    assert!(joined.contains("-disposition:s:0 0"));
    assert!(joined.contains("-attach mux/manifest.json -metadata:s:t:0 mimetype=application/json -metadata:s:t:0 filename=manifest.json"));
    assert!(!a.contains(&"-t".to_owned()));
    assert!(joined.contains("-f matroska out.mkv.part"));
    assert_eq!(a.last().map(String::as_str), Some("out.mkv.part"));
}

#[test]
fn header_mux_has_same_layout_without_media_or_attachments() {
    let a = mux_args(&plan(), "mux/track-headers.mkv", true);
    let joined = a.join(" ");
    assert!(joined.contains("-t 0.001"));
    assert!(!joined.contains("-attach"));
    assert!(joined.contains("DVD_TRACK=vts1t/subpicture/1"));
}
