//! Encoder options that were wrong before the encoder table existed, and the
//! options of the encoders added with it (VAAPI device and upload filter).

use dvd_transcode::ffmpeg_command::{
    AudioOutput, SegmentEncode, segment_encode_args, video_codec_args,
};
use dvd_transcode::{Deinterlace, VideoCodec, VideoSettings};

fn video(codec: VideoCodec, ten_bit: bool) -> VideoSettings {
    VideoSettings {
        codec,
        quality: 24,
        preset: codec.default_preset().to_owned(),
        ten_bit,
        deinterlace: Deinterlace::Off,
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
fn amf_encoders_force_their_keyframes() {
    for codec in [VideoCodec::Av1Amf, VideoCodec::HevcAmf, VideoCodec::H264Amf] {
        for ten_bit in [false, true] {
            let args = video_codec_args(&video(codec, ten_bit));
            assert_eq!(after(&args, "-forced_idr"), Some("1"), "{}", codec.name());
        }
    }
}

#[test]
fn quick_sync_eight_bit_is_nv12_and_ten_bit_is_p010() {
    for codec in [VideoCodec::Av1Qsv, VideoCodec::HevcQsv, VideoCodec::H264Qsv] {
        let eight = video_codec_args(&video(codec, false));
        assert_eq!(after(&eight, "-pix_fmt"), Some("nv12"), "{}", codec.name());
    }
    for codec in [VideoCodec::Av1Qsv, VideoCodec::HevcQsv] {
        let ten = video_codec_args(&video(codec, true));
        assert_eq!(after(&ten, "-pix_fmt"), Some("p010le"), "{}", codec.name());
    }
}

#[test]
fn every_hardware_encoder_falls_back_to_svt_av1() {
    for codec in VideoCodec::ALL.into_iter().filter(|c| c.is_hardware()) {
        assert_eq!(
            codec.software_fallback(),
            VideoCodec::SvtAv1,
            "{}",
            codec.name()
        );
    }
}

#[test]
fn vaapi_uploads_frames_after_the_chain_and_names_its_device() {
    let v = video(VideoCodec::HevcVaapi, false);
    let args = video_codec_args(&v);
    assert_eq!(after(&args, "-c:v"), Some("hevc_vaapi"));
    assert_eq!(
        after(&args, "-pix_fmt"),
        None,
        "the upload filter sets the format"
    );
    let audio: &[AudioOutput] = &[];
    let encode = segment_encode_args(&SegmentEncode {
        input: "segments/s.vob",
        video_file: "enc/s.video.mkv.part",
        filter: "setdar=16/9",
        keyframes: &[0.3],
        frames_per_second: 25.0,
        video: &v,
        audio,
    });
    let device = encode.iter().position(|a| a == "-vaapi_device");
    let input = encode.iter().position(|a| a == "-i");
    assert!(device < input, "the device precedes the input");
    assert_eq!(after(&encode, "-vaapi_device"), Some("/dev/dri/renderD128"));
    assert_eq!(
        after(&encode, "-vf"),
        Some("setdar=16/9,format=nv12,hwupload")
    );
    let ten = video(VideoCodec::HevcVaapi, true);
    let encode = segment_encode_args(&SegmentEncode {
        input: "segments/s.vob",
        video_file: "enc/s.video.mkv.part",
        filter: "setdar=16/9",
        keyframes: &[],
        frames_per_second: 25.0,
        video: &ten,
        audio,
    });
    assert_eq!(
        after(&encode, "-vf"),
        Some("setdar=16/9,format=p010,hwupload")
    );
}

#[test]
fn encoders_without_a_ten_bit_output_have_no_ten_bit_pixel_format() {
    for codec in [
        VideoCodec::H264Nvenc,
        VideoCodec::H264Videotoolbox,
        VideoCodec::H264Mf,
    ] {
        assert!(!codec.spec().supports(true), "{}", codec.name());
    }
    assert!(VideoCodec::Ffv1.spec().supports(true));
}

#[test]
fn ffv1_keeps_every_frame_a_keyframe() {
    let args = video_codec_args(&video(VideoCodec::Ffv1, false));
    assert_eq!(after(&args, "-g"), Some("1"));
    assert_eq!(after(&args, "-pix_fmt"), Some("yuv420p"));
}
