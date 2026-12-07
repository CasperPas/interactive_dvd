//! Matroska probing (tags, attachments, track order) and stored zips, on
//! files built byte by byte.

mod common;

use std::path::PathBuf;

use common::{button, button_set, playable_manifest};
use dvd_core::manifest::{Manifest, VideoInfo};
use dvd_player::container::{
    Detection, FORMAT_TAG, StoredZip, detect, probe_matroska, read_attachment,
};

/// EBML element: id bytes, 8-byte size, data.
fn el(id: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    out.push(0x01);
    out.extend_from_slice(&(data.len() as u64).to_be_bytes()[1..]);
    out.extend_from_slice(data);
    out
}

fn uint(id: &[u8], v: u64) -> Vec<u8> {
    el(id, &v.to_be_bytes())
}

fn simple_tag(name: &str, value: &str) -> Vec<u8> {
    el(
        &[0x67, 0xC8],
        &[
            el(&[0x45, 0xA3], name.as_bytes()),
            el(&[0x44, 0x87], value.as_bytes()),
        ]
        .concat(),
    )
}

/// A file with a CRC-32 in its SeekHead, Tracks (numbers 2 then 1), one
/// cluster, then Tags (one global, one track-bound) and Attachments, which
/// only the SeekHead points to.
fn sample_mkv(format: &str, manifest: &[u8]) -> Vec<u8> {
    sample_mkv_with(format, manifest, &[])
}

/// [`sample_mkv`] with more attachments after the manifest.
fn sample_mkv_with(format: &str, manifest: &[u8], extra_files: &[(&str, &[u8])]) -> Vec<u8> {
    let header = el(&[0x1A, 0x45, 0xDF, 0xA3], &el(&[0x42, 0x82], b"matroska"));
    let tracks = el(
        &[0x16, 0x54, 0xAE, 0x6B],
        &[
            el(&[0xAE], &uint(&[0xD7], 2)),
            el(&[0xAE], &uint(&[0xD7], 1)),
        ]
        .concat(),
    );
    let cluster = el(&[0x1F, 0x43, 0xB6, 0x75], &uint(&[0xE7], 0));
    let global = el(
        &[0x73, 0x73],
        &[el(&[0x63, 0xC0], &[]), simple_tag(FORMAT_TAG, format)].concat(),
    );
    let bound = el(
        &[0x73, 0x73],
        &[
            el(&[0x63, 0xC0], &uint(&[0x63, 0xC5], 7)),
            simple_tag("TITLE", "track"),
        ]
        .concat(),
    );
    let tags = el(&[0x12, 0x54, 0xC3, 0x67], &[global, bound].concat());
    let file = |name: &str, data: &[u8]| {
        el(
            &[0x61, 0xA7],
            &[
                el(&[0x46, 0x6E], name.as_bytes()),
                el(&[0x46, 0x60], b"application/json"),
                el(&[0x46, 0x5C], data),
            ]
            .concat(),
        )
    };
    let files: Vec<u8> = [("manifest.json", manifest)]
        .iter()
        .chain(extra_files)
        .flat_map(|(name, data)| file(name, data))
        .collect();
    let attachments = el(&[0x19, 0x41, 0xA4, 0x69], &files);
    // SeekHead size is fixed (two Seek entries + CRC), so offsets are known.
    let seek = |id: &[u8], pos: u64| {
        el(
            &[0x4D, 0xBB],
            &[el(&[0x53, 0xAB], id), uint(&[0x53, 0xAC], pos)].concat(),
        )
    };
    let probe_len = el(
        &[0x11, 0x4D, 0x9B, 0x74],
        &[el(&[0xBF], &[0; 4]), seek(&[0; 4], 0), seek(&[0; 4], 0)].concat(),
    )
    .len() as u64;
    let tags_at = probe_len + (tracks.len() + cluster.len()) as u64;
    let att_at = tags_at + tags.len() as u64;
    let seek_head = el(
        &[0x11, 0x4D, 0x9B, 0x74],
        &[
            el(&[0xBF], &[1, 2, 3, 4]),
            seek(&[0x12, 0x54, 0xC3, 0x67], tags_at),
            seek(&[0x19, 0x41, 0xA4, 0x69], att_at),
        ]
        .concat(),
    );
    let body = [seek_head, tracks, cluster, tags, attachments].concat();
    [header, el(&[0x18, 0x53, 0x80, 0x67], &body)].concat()
}

fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dvd-player-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write");
    path
}

#[test]
fn probe_finds_global_tags_attachments_and_track_order() {
    let path = temp_file("probe.mkv", &sample_mkv("1.1", b"{}"));
    let info = probe_matroska(&path).expect("reads").expect("matroska");
    assert_eq!(info.tag(FORMAT_TAG), Some("1.1"));
    assert_eq!(info.tag("TITLE"), None, "track-bound tags are not global");
    assert_eq!(info.track_numbers, [2, 1]);
    let att = info.attachment("manifest.json").expect("attachment");
    assert_eq!(read_attachment(&path, att, 1024).expect("data"), b"{}");
    assert!(read_attachment(&path, att, 1).is_err(), "size cap");
}

#[test]
fn detection_falls_back_with_a_notice() {
    let newer = temp_file("newer.mkv", &sample_mkv("2.0", b"{}"));
    let (d, _) = detect(&newer);
    assert!(
        matches!(d, Detection::Fallback { ref notice } if notice.contains("newer")),
        "{d:?}"
    );
    let broken = temp_file("broken.mkv", &sample_mkv("1.1", b"not json"));
    assert!(matches!(detect(&broken).0, Detection::Fallback { .. }));
    let text = temp_file("plain.txt", b"hello, not a video");
    assert!(matches!(detect(&text).0, Detection::Plain));
}

fn detect_manifest(name: &str, m: &Manifest, extra_files: &[(&str, &[u8])]) -> Detection {
    let json = serde_json::to_vec(m).expect("json");
    let bytes = sample_mkv_with(&m.format_version, &json, extra_files);
    detect(&temp_file(name, &bytes)).0
}

#[test]
fn a_valid_manifest_of_any_minor_version_loads() {
    for version in ["1.1", "1.2"] {
        let mut m = playable_manifest();
        m.format_version = version.to_owned();
        let d = detect_manifest(&format!("valid-{version}.mkv"), &m, &[]);
        assert!(
            matches!(d, Detection::Interactive(ref b) if b.format_version == version),
            "{d:?}"
        );
    }
}

#[test]
fn an_invalid_manifest_plays_without_menus() {
    let broken: [fn(&mut Manifest); 5] = [
        // A cell without a time range.
        |m| m.timeline.clear(),
        // A track the file does not have.
        |m| m.video.as_mut().expect("video").track = 9,
        |m| m.video = None::<VideoInfo>,
        // A button number the highlight register cannot hold.
        |m| m.button_sets[0].forced_select = 64,
        // First play goes nowhere.
        |m| m.pgcs.get_mut("fp").expect("first play").pre.clear(),
    ];
    for (n, change) in broken.into_iter().enumerate() {
        let mut m = playable_manifest();
        let mut set = button_set("vts1t/v1c1", None, vec![button(1, [0, 0, 9, 9])]);
        (set.buttons[0].select, set.buttons[0].action) = (None, None);
        m.button_sets.push(set);
        change(&mut m);
        let d = detect_manifest(&format!("invalid-{n}.mkv"), &m, &[]);
        assert!(
            matches!(d, Detection::Fallback { ref notice } if notice.contains("damaged")),
            "case {n}: {d:?}"
        );
    }
}

#[test]
fn an_overlay_image_missing_from_the_archive_is_an_invalid_manifest() {
    let mut m = playable_manifest();
    m.button_sets
        .push(button_set("vts1t/v1c1", Some("base.png"), Vec::new()));
    let archive = zip(&[("other.png", b"image", 0)]);
    let d = detect_manifest("no-overlay.mkv", &m, &[("overlays.zip", &archive)]);
    assert!(
        matches!(d, Detection::Fallback { ref notice } if notice.contains("damaged")),
        "{d:?}"
    );
}

#[test]
fn files_cut_off_inside_the_ebml_header_play_plainly() {
    let whole = sample_mkv("1.1", b"{}");
    // The EBML header element is 12 + 18 bytes long; cut inside it.
    for len in [4, 13, 20, 29] {
        let cut = temp_file(&format!("cut{len}.mkv"), &whole[..len]);
        assert!(probe_matroska(&cut).expect("reads").is_none(), "{len}");
        assert!(matches!(detect(&cut).0, Detection::Plain), "{len}");
    }
    // Past the header the file is Matroska, so damage there gets the notice.
    let damaged = temp_file("damaged.mkv", &whole[..40]);
    assert!(matches!(detect(&damaged).0, Detection::Fallback { .. }));
}

/// A zip with stored entries (and one deflated, which is ignored).
fn zip(entries: &[(&str, &[u8], u16)]) -> Vec<u8> {
    let crc = |d: &[u8]| {
        let mut c = !0u32;
        for &b in d {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    };
    let (mut out, mut central) = (Vec::new(), Vec::new());
    for &(name, data, method) in entries {
        let offset = out.len() as u32;
        let common = |v: &mut Vec<u8>| {
            v.extend_from_slice(&[20, 0, 0, 0]);
            v.extend_from_slice(&method.to_le_bytes());
            v.extend_from_slice(&[0; 4]);
            v.extend_from_slice(&crc(data).to_le_bytes());
            v.extend_from_slice(&(data.len() as u32).to_le_bytes());
            v.extend_from_slice(&(data.len() as u32).to_le_bytes());
            v.extend_from_slice(&(name.len() as u16).to_le_bytes());
            v.extend_from_slice(&[0, 0]);
        };
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        common(&mut out);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0]);
        common(&mut central);
        // Comment length, disk, internal and external attributes.
        central.extend_from_slice(&[0; 10]);
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let (cd_at, cd_len, n) = (out.len() as u32, central.len() as u32, entries.len() as u16);
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_at.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

#[test]
fn stored_zip_reads_entries_by_exact_name_and_checks_crc() {
    let data = zip(&[
        ("a.png", b"first", 0),
        ("dir/b.png", b"second", 0),
        ("c.png", b"deflated", 8),
    ]);
    let z = StoredZip::open(data.clone()).expect("opens");
    assert_eq!(z.read("a.png").expect("a"), b"first");
    assert_eq!(z.read("dir/b.png").expect("b"), b"second");
    assert!(z.read("b.png").is_err(), "names are exact");
    assert!(z.read("c.png").is_err(), "compressed entries are not used");
    let mut corrupt = data;
    let at = corrupt
        .windows(5)
        .position(|w| w == b"first")
        .expect("payload");
    corrupt[at] = b'F';
    assert!(
        StoredZip::open(corrupt)
            .expect("opens")
            .read("a.png")
            .is_err()
    );
    assert!(StoredZip::open(b"no zip here".to_vec()).is_err());
}
