//! Audio, subtitle and angle menus of the controls. For interactive files
//! the entries are the PGC's logical streams and the title's angles, and a
//! choice goes to the VM as the remote's stream keys would; for plain files
//! they are mpv's tracks.

use dvd_core::vm::Event;
use eframe::egui::{Button, Popup, RectAlign, Ui};

use super::control_targets::ControlTargets;
use crate::dvd::DvdStreamOption;
use crate::input::PlayerCommand;
use crate::input::keymap::TrackKind;
use crate::mpv::media_tracks::MediaTrack;
use crate::session::Session;

/// One menu entry.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    pub label: String,
    pub selected: bool,
    pub command: PlayerCommand,
}

/// The menus for the open file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackMenus {
    pub audio: Vec<MenuItem>,
    pub subtitles: Vec<MenuItem>,
    /// Interactive files only; one entry per angle of the title.
    pub angles: Option<Vec<MenuItem>>,
}

impl TrackMenus {
    pub fn for_session(session: &Session) -> Self {
        match session.runtime() {
            Some(rt) => dvd_menus(&rt.stream_menus(), &session.media_tracks),
            None => plain_menus(&session.media_tracks),
        }
    }
}

fn track_label(n: usize, id: Option<i64>, tracks: &[MediaTrack]) -> String {
    match id.and_then(|id| tracks.iter().find(|t| t.id == id)) {
        Some(t) => format!("{n}. {}", t.label()),
        None => format!("{n}. (not in this file)"),
    }
}

fn dvd_menus(m: &crate::dvd::DvdStreamMenus, tracks: &[MediaTrack]) -> TrackMenus {
    let item = |i: usize, o: &DvdStreamOption, selected: bool, command| MenuItem {
        label: track_label(i + 1, o.mpv_id, tracks),
        selected,
        command,
    };
    let audio = m
        .audio
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let selected = m.audio_current == Some(o.logical);
            item(
                i,
                o,
                selected,
                PlayerCommand::Vm(Event::SetAudio(o.logical)),
            )
        })
        .collect();
    let mut subtitles = vec![MenuItem {
        label: "Off".to_owned(),
        selected: !m.subtitles_on,
        command: PlayerCommand::Vm(Event::SetSubpicture(m.subtitle_current & 0x3f)),
    }];
    subtitles.extend(m.subtitles.iter().enumerate().map(|(i, o)| {
        let selected = m.subtitles_on && m.subtitle_current == o.logical;
        item(
            i,
            o,
            selected,
            PlayerCommand::Vm(Event::SetSubpicture(o.logical | 0x40)),
        )
    }));
    let angles = (1..=m.angles)
        .map(|n| MenuItem {
            label: format!("Angle {n}"),
            selected: m.angle == n,
            command: PlayerCommand::Vm(Event::SetAngle(n)),
        })
        .collect();
    TrackMenus {
        audio,
        subtitles,
        angles: Some(angles),
    }
}

fn plain_menus(tracks: &[MediaTrack]) -> TrackMenus {
    let list = |kind: TrackKind| {
        let of_kind: Vec<&MediaTrack> = tracks.iter().filter(|t| t.kind == kind).collect();
        let mut items = vec![MenuItem {
            label: "Off".to_owned(),
            selected: !of_kind.iter().any(|t| t.selected),
            command: PlayerCommand::SelectTrack(kind, None),
        }];
        items.extend(of_kind.iter().enumerate().map(|(i, t)| MenuItem {
            label: format!("{}. {}", i + 1, t.label()),
            selected: t.selected,
            command: PlayerCommand::SelectTrack(kind, Some(t.id)),
        }));
        items
    };
    TrackMenus {
        audio: list(TrackKind::Audio),
        subtitles: list(TrackKind::Sub),
        angles: None,
    }
}

/// A text button opening a menu of `items`; entries are recorded in
/// `targets` as `<name>-item-<n>` (0 is "Off" where present).
pub fn menu_button(
    ui: &mut Ui,
    name: &str,
    label: &str,
    items: &[MenuItem],
    targets: &mut ControlTargets,
    out: &mut Vec<PlayerCommand>,
) {
    let enabled = items.len() > 1 || items.first().is_some_and(|i| i.label != "Off");
    let response = ui.add_enabled(enabled, Button::new(label));
    targets.record(name, &response);
    // Opens above the button, so it does not cover the controls below.
    Popup::menu(&response)
        .align(RectAlign::TOP_END)
        .align_alternatives(&[RectAlign::TOP_START, RectAlign::BOTTOM_END])
        .gap(6.0)
        .show(|ui| {
            ui.set_min_width(200.0);
            let offset = usize::from(items.first().is_some_and(|i| i.label != "Off"));
            for (i, item) in items.iter().enumerate() {
                let r = ui.add(Button::selectable(item.selected, &item.label));
                targets.record(format!("{name}-item-{}", i + offset), &r);
                if r.clicked() {
                    out.push(item.command);
                    ui.close();
                }
            }
        });
}
