//! Parsers of tool output and file formats: ffmpeg `-progress` blocks,
//! ffprobe packet lines, ffmpeg version/encoder/format lists, Matroska
//! track entries and stored zip archives.

use dvd_spu::StoredZipWriter;
use dvd_transcode::ffmpeg_locator::{
    parse_codec_list, parse_format_list, parse_version, version_supported,
};
use dvd_transcode::ifo_archive::read_stored_zip;
use dvd_transcode::matroska_tracks::parse_tracks;
use dvd_transcode::progress_parser::ProgressParser;
use dvd_transcode::timestamp_probe::{extent, keyframes, parse_packets, round_ms};

#[test]
fn progress_blocks_close_on_progress_lines() {
    let mut p = ProgressParser::new();
    let lines = [
        "frame=120",
        "fps=59.94",
        "out_time_us=4300000",
        "speed=2.5x",
        "total_size=N/A",
        "progress=continue",
        "frame=240",
        "out_time_ms=8300000",
        "speed= 3.0x",
        "progress=end",
    ];
    let blocks: Vec<_> = lines.iter().filter_map(|l| p.feed(l)).collect();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].frame, Some(120));
    assert_eq!(blocks[0].out_time, Some(4.3));
    assert_eq!(blocks[0].speed, Some(2.5));
    assert_eq!(blocks[0].total_size, None);
    assert!(!blocks[0].end);
    // A block does not inherit values of the previous one.
    assert_eq!(blocks[1].fps, None);
    assert_eq!(blocks[1].out_time, Some(8.3));
    assert_eq!(blocks[1].speed, Some(3.0));
    assert!(blocks[1].end);
}

#[test]
fn packets_give_keyframes_and_extent() {
    let text = "pts_time=0.300000|duration_time=0.033000|flags=K__\n\
                pts_time=0.400000|duration_time=0.033000|flags=___\n\
                pts_time=N/A|duration_time=0.033000|flags=___\n\
                pts_time=0.333000|duration_time=0.033000|flags=K_D\n";
    let packets = parse_packets(text);
    assert_eq!(packets.len(), 3);
    assert_eq!(keyframes(&packets), vec![0.3, 0.333]);
    let e = extent(&packets).expect("packets");
    assert_eq!(e.start, 0.3);
    assert_eq!(round_ms(e.end), 0.433);
    assert!(extent(&[]).is_none());
}

#[test]
fn ffmpeg_versions_are_checked() {
    let banner = "ffmpeg version 2024-10-10-git-0f5592cfc7-full_build-www.gyan.dev Copyright\nmore";
    let v = parse_version(banner).expect("version");
    assert_eq!(v, "2024-10-10-git-0f5592cfc7-full_build-www.gyan.dev");
    assert!(version_supported(&v));
    assert!(version_supported("7.1"));
    assert!(version_supported("n6.0"));
    assert!(!version_supported("5.1.2"));
    assert!(!version_supported("2021-01-01-git"));
    assert!(!version_supported("unknown"));
}

#[test]
fn encoder_and_format_lists_are_parsed() {
    let encoders = "Encoders:\n V..... = Video\n ------\n V....D libsvtav1  SVT-AV1\n V....D hevc_nvenc NVIDIA\n A....D ac3   ATSC A/52A\n";
    let set = parse_codec_list(encoders);
    assert!(set.contains("libsvtav1") && set.contains("hevc_nvenc") && set.contains("ac3"));
    assert!(!set.contains("="));
    let formats = "File formats:\n D. = Demuxing\n --\n D  concat  Virtual concatenation\n DE matroska,webm  Matroska / WebM\n  E ffmetadata  FFmpeg metadata\n";
    let set = parse_format_list(formats);
    for name in ["concat", "matroska", "webm", "ffmetadata"] {
        assert!(set.contains(name), "{name}");
    }
}

/// An EBML element: id bytes, one-byte size, body.
fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.push(0x80 | u8::try_from(body.len()).expect("short body"));
    v.extend_from_slice(body);
    v
}

#[test]
fn matroska_track_entries_are_read() {
    let video = [
        element(&[0xD7], &[1]),
        element(&[0x83], &[1]),
        element(&[0x86], b"V_MPEGH/ISO/HEVC"),
    ]
    .concat();
    let subs = [
        element(&[0x73, 0xC5], &[0x12, 0x34]), // TrackUID, ignored
        element(&[0xD7], &[7]),
        element(&[0x83], &[17]),
        element(&[0x86], b"S_VOBSUB"),
    ]
    .concat();
    let body = [element(&[0xAE], &video), element(&[0xAE], &subs)].concat();
    let tracks = parse_tracks(&body).expect("well formed");
    assert_eq!(tracks.len(), 2);
    assert_eq!((tracks[0].number, tracks[0].kind), (1, 1));
    assert_eq!(tracks[0].codec, "V_MPEGH/ISO/HEVC");
    assert_eq!((tracks[1].number, tracks[1].kind), (7, 17));
    // Sizes may use the full eight bytes (ffmpeg writes some that way).
    let mut long = vec![0xAE, 0x01, 0, 0, 0, 0, 0, 0, 3];
    long.extend(element(&[0xD7], &[4]));
    assert_eq!(parse_tracks(&long).expect("eight-byte size")[0].number, 4);
    // A child running past its parent is malformed.
    assert!(parse_tracks(&[0xAE, 0x85, 0xD7]).is_none());
}

#[test]
fn stored_zip_round_trips() {
    let mut zip = StoredZipWriter::new(Vec::new());
    zip.add("VIDEO_TS.IFO", b"DVDVIDEO-VMG").expect("add");
    zip.add("VTS_01_0.IFO", &[0u8; 3000]).expect("add");
    let bytes = zip.finish().expect("finish");
    let files = read_stored_zip(&bytes).expect("readable");
    assert_eq!(files.len(), 2);
    assert_eq!(files["VIDEO_TS.IFO"], b"DVDVIDEO-VMG");
    assert_eq!(files["VTS_01_0.IFO"].len(), 3000);
    assert!(read_stored_zip(b"not a zip").is_none());
}
