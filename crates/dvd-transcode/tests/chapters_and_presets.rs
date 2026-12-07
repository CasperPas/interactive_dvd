//! Matroska chapters from the title tables, the ffmetadata text, and the
//! presets/settings checks against the encoders an ffmpeg build offers.

use std::collections::BTreeSet;
use std::path::PathBuf;

use dvd_core::manifest::{
    BlockMode, BlockType, Cell, Manifest, PartOfTitle, Pgc, PlaybackMode, TimelineRange, Title,
};
use dvd_transcode::chapters::{Chapter, ffmetadata, title_chapters};
use dvd_transcode::{
    AudioCodec, AudioSettings, FfmpegTools, Preset, TranscodeError, VideoCodec, check_settings,
};

/// A title PGC with `cells` cells and the given program starts.
fn pgc(number: u16, cells: u8, programs: Vec<u8>) -> Pgc {
    Pgc {
        number,
        domain: "vts1t".into(),
        entry: None,
        parental_mask: 0,
        playback_mode: PlaybackMode::Sequential,
        next: None,
        prev: None,
        goup: None,
        still_time: 0,
        uops: 0,
        audio_map: Default::default(),
        subpicture_map: Default::default(),
        palette: Vec::new(),
        programs,
        pre: Vec::new(),
        post: Vec::new(),
        cell_cmds: Vec::new(),
        cells: (1..=cells)
            .map(|c| Cell {
                cell_ref: format!("vts1t/v1c{c}"),
                still_time: 0,
                cmd: 0,
                block_mode: BlockMode::Normal,
                block_type: BlockType::None,
            })
            .collect(),
    }
}

fn title(ttn: u8, pgc: &str, parts: &[u16], skipped: bool) -> Title {
    Title {
        ttn,
        vts: 1,
        vts_ttn: ttn,
        angles: 1,
        ptt: parts
            .iter()
            .map(|&pg| PartOfTitle {
                pgc: pgc.into(),
                pg,
            })
            .collect(),
        skipped,
    }
}

/// Cells 1..4 at 0-10-20-30-40 s; PGC 1 has programs at cells 1 and 3,
/// PGC 2 (an alternative cut) one program at cell 3.
fn manifest() -> Manifest {
    let mut m = Manifest::empty();
    m.pgcs.insert("vts1t/pgc1".into(), pgc(1, 4, vec![1, 3]));
    m.pgcs.insert("vts1t/pgc2".into(), pgc(2, 4, vec![3]));
    for c in 1..=4u8 {
        let start = f64::from(c - 1) * 10.0;
        let range = TimelineRange {
            start,
            end: start + 10.0,
        };
        m.timeline.insert(format!("vts1t/v1c{c}"), range);
    }
    m.titles.push(title(1, "vts1t/pgc1", &[1, 2], false));
    m.titles.push(title(2, "vts1t/pgc2", &[1], false));
    m.titles.push(title(3, "vts1t/pgc1", &[1], true));
    m
}

#[test]
fn chapters_follow_programs_and_merge_equal_starts() {
    let chapters = title_chapters(&manifest());
    let expect = |start_ms, end_ms, title: &str| Chapter {
        start_ms,
        end_ms,
        title: title.into(),
    };
    assert_eq!(
        chapters,
        vec![
            expect(0, 20_000, "Title 1, Chapter 1"),
            // Title 2's only chapter starts where title 1's second does;
            // the skipped title 3 has none.
            expect(20_000, 40_000, "Title 1, Chapter 2 / Title 2, Chapter 1"),
        ]
    );
}

#[test]
fn ffmetadata_carries_tags_and_escaped_chapter_names() {
    let chapters = [Chapter {
        start_ms: 0,
        end_ms: 1500,
        title: "A=B; #1".into(),
    }];
    let text = ffmetadata("DISC\\1", &chapters);
    assert!(text.starts_with(";FFMETADATA1\n"));
    assert!(text.contains("DVD_INTERACTIVE_FORMAT=1.1\n"));
    assert!(text.contains("DVD_SOURCE_TITLE=DISC\\\\1\n"));
    assert!(text.contains("[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1500\ntitle=A\\=B\\; \\#1\n"));
}

#[test]
fn ffmetadata_values_cannot_start_new_lines_or_sections() {
    let chapters = [Chapter {
        start_ms: 0,
        end_ms: 1500,
        title: "one\ntwo".into(),
    }];
    let text = ffmetadata("ABC\r[CHAPTER]\0x\u{1b}\t", &chapters);
    assert!(
        text.contains("DVD_SOURCE_TITLE=ABC [CHAPTER] x  \n"),
        "{text:?}"
    );
    assert!(text.contains("title=one two\n"), "{text:?}");
    assert!(!text.contains(['\r', '\0', '\u{1b}', '\t']), "{text:?}");
    // Only the real chapter opens a section.
    assert_eq!(text.matches("\n[CHAPTER]\n").count(), 1);
}

/// Tools whose ffmpeg binary does not exist: software encoders count as
/// usable when listed, hardware ones fail their test encode.
fn tools(encoders: &[&str]) -> FfmpegTools {
    FfmpegTools {
        ffmpeg: PathBuf::from("no-such-ffmpeg-binary"),
        ffprobe: PathBuf::from("no-such-ffprobe-binary"),
        version: "7.1".into(),
        encoders: encoders
            .iter()
            .map(|e| (*e).to_owned())
            .collect::<BTreeSet<_>>(),
        source: dvd_transcode::ToolSource::System,
        probes: Default::default(),
        help_options: Default::default(),
    }
}

#[test]
fn presets_need_their_encoders() {
    let t = tools(&["libsvtav1", "libx265", "hevc_nvenc", "flac", "aac"]);
    assert_eq!(
        Preset::available(&t),
        vec![Preset::ArchivalAv1, Preset::BalancedUpscale]
    );
    let (v, a) = Preset::ArchivalAv1.settings(&t).expect("svt-av1 listed");
    assert_eq!(
        (v.codec, v.quality, v.ten_bit, v.upscale),
        (VideoCodec::SvtAv1, 24, true, false)
    );
    assert_eq!(a, AudioSettings::default());
    assert!(
        Preset::BalancedUpscale
            .settings(&t)
            .expect("x265")
            .0
            .upscale
    );
    assert_eq!(
        "fast-hevc-hardware".parse::<Preset>(),
        Ok(Preset::FastHevcHardware)
    );
    assert!("fastest".parse::<Preset>().is_err());
}

#[test]
fn settings_checks_name_the_problem() {
    let t = tools(&["libsvtav1", "flac"]);
    let (mut v, a) = Preset::ArchivalAv1.settings(&t).expect("svt-av1");
    check_settings(&t, &v, &a).expect("usable");
    v.codec = VideoCodec::HevcNvenc;
    let Err(TranscodeError::Tools(msg)) = check_settings(&t, &v, &a) else {
        panic!("hardware encoder must be refused");
    };
    assert!(
        msg.contains("svt-av1"),
        "names the software fallback: {msg}"
    );
    v.codec = VideoCodec::SvtAv1;
    let lpcm_copy = AudioSettings {
        lpcm: AudioCodec::Copy,
        ..AudioSettings::default()
    };
    assert!(matches!(
        check_settings(&t, &v, &lpcm_copy),
        Err(TranscodeError::Settings(_))
    ));
    let opus = AudioSettings {
        compressed: AudioCodec::Opus,
        ..AudioSettings::default()
    };
    assert!(matches!(
        check_settings(&t, &v, &opus),
        Err(TranscodeError::Tools(_))
    ));
    assert_eq!("hevc_qsv".parse::<VideoCodec>(), Ok(VideoCodec::HevcQsv));
    assert_eq!("svt-av1".parse::<VideoCodec>(), Ok(VideoCodec::SvtAv1));
}
