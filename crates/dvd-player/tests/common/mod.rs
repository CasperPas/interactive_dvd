//! Small manifest pieces for the player tests.
#![allow(dead_code)]

use dvd_core::manifest::*;
use dvd_core::vm::VmCommand;

/// A button with rectangle `[x0, y0, x1, y1]` (inclusive) and images.
pub fn button(id: u8, rect: [u16; 4]) -> Button {
    Button {
        id,
        rect,
        auto_action: false,
        nav: ButtonNav {
            up: id,
            down: id,
            left: id,
            right: id,
        },
        select: Some(format!("b{id}s.png")),
        action: Some(format!("b{id}a.png")),
        cmd: VmCommand::from_hex("0000000000000000").expect("nop"),
    }
}

pub fn button_set(cell_ref: &str, base: Option<&str>, buttons: Vec<Button>) -> ButtonSet {
    ButtonSet {
        cell_ref: cell_ref.to_owned(),
        from: 0.0,
        to: 1.0,
        base: base.map(str::to_owned),
        forced_select: 0,
        forced_action: 0,
        buttons,
    }
}

/// A PGC of `domain` whose cells are the given (cell_ref, block mode, block type).
pub fn pgc_with_cells(domain: &str, cells: &[(&str, BlockMode, BlockType)]) -> Pgc {
    Pgc {
        number: 1,
        domain: domain.to_owned(),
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
        programs: (1..=cells.len() as u8).collect(),
        pre: Vec::new(),
        post: Vec::new(),
        cell_cmds: Vec::new(),
        cells: cells
            .iter()
            .map(|&(r, block_mode, block_type)| Cell {
                cell_ref: r.to_owned(),
                still_time: 0,
                cmd: 0,
                block_mode,
                block_type,
            })
            .collect(),
    }
}

/// A complete, valid manifest: first play jumps to title 1, one cell of one
/// second. Video is track 1; no other tracks, no overlay images.
pub fn playable_manifest() -> Manifest {
    let mut m = manifest_with_timeline(&[("vts1t/v1c1", 0.0, 1.0)]);
    m.timeline_unit = TimelineUnit::Seconds;
    m.video = Some(VideoInfo {
        track: 1,
        storage: [720, 480],
        dar: "16:9".to_owned(),
        standard: "NTSC".to_owned(),
    });
    let mut first_play = pgc_with_cells("fp", &[]);
    first_play.pre = vec![VmCommand::from_hex("3002000000010000").expect("JumpTT 1")];
    m.pgcs.insert(FIRST_PLAY_KEY.to_owned(), first_play);
    m.first_play_pgc = Some(FIRST_PLAY_KEY.to_owned());
    let cell = ("vts1t/v1c1", BlockMode::Normal, BlockType::None);
    m.pgcs
        .insert(title_pgc_key(1, 1), pgc_with_cells("vts1t", &[cell]));
    m.domains.insert("vts1t".to_owned(), DomainInfo::default());
    m.titles.push(Title {
        ttn: 1,
        vts: 1,
        vts_ttn: 1,
        angles: 1,
        ptt: vec![PartOfTitle {
            pgc: title_pgc_key(1, 1),
            pg: 1,
        }],
        skipped: false,
    });
    m
}

/// A manifest whose timeline holds `ranges` (cell_ref, start, end).
pub fn manifest_with_timeline(ranges: &[(&str, f64, f64)]) -> Manifest {
    let mut m = Manifest::empty();
    for &(r, start, end) in ranges {
        m.timeline
            .insert(r.to_owned(), TimelineRange { start, end });
    }
    m
}
