//! Structure tab: the new first-play target, the result of the manifest
//! check on the chosen options, and the tree of titles, menus, PGCs,
//! cells and angles with a skip box per title and PGC. Sections and rows
//! start collapsed, so large discs draw only what is opened.

use eframe::egui;
use eframe::egui::collapsing_header::CollapsingState;

use super::{error_text, warning_text};
use crate::app_state::{AppState, UiAction};
use crate::structure_tree::SkipTarget;

pub fn show(ui: &mut egui::Ui, state: &mut AppState, actions: &mut Vec<UiAction>) {
    let Some(disc) = state.loaded() else {
        ui.weak("Open a disc to see its structure.");
        return;
    };
    let choices = disc.first_play.clone();
    let tree = disc.tree.clone();
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("First play goes to");
        let current = choices
            .iter()
            .find(|(_, t)| *t == state.structure.first_play)
            .map_or("Disc default", |(l, _)| l.as_str());
        egui::ComboBox::from_id_salt("first-play")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (label, target) in choices.iter() {
                    if ui
                        .selectable_value(&mut state.structure.first_play, *target, label)
                        .changed()
                    {
                        changed = true;
                    }
                }
            });
    });
    show_check(ui, state);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Expand all").clicked() {
            state.structure_open = Some(true);
        }
        if ui.button("Collapse all").clicked() {
            state.structure_open = Some(false);
        }
    });
    let open = state.structure_open.take();
    for section in tree.iter() {
        egui::CollapsingHeader::new(format!("{} ({})", section.label, section.rows.len()))
            .id_salt(&section.label)
            .default_open(false)
            .open(open)
            .show(ui, |ui| {
                for row in &section.rows {
                    let id = ui.make_persistent_id(("structure-row", &row.label));
                    let header = |ui: &mut egui::Ui| {
                        if let Some(target) = &row.skip {
                            let mut skip = is_skipped(state, target);
                            if ui.checkbox(&mut skip, "skip").changed() {
                                set_skipped(state, target, skip);
                                changed = true;
                            }
                        }
                        ui.label(&row.label);
                    };
                    if row.details.is_empty() {
                        ui.horizontal(header);
                    } else {
                        CollapsingState::load_with_default_open(ui.ctx(), id, false)
                            .show_header(ui, header)
                            .body(|ui| {
                                for d in &row.details {
                                    ui.weak(d);
                                }
                            });
                    }
                }
            });
    }
    if changed {
        actions.push(UiAction::StructureChanged);
    }
}

/// The manifest check of the current options.
fn show_check(ui: &mut egui::Ui, state: &AppState) {
    match &state.structure_check {
        None => {}
        Some(Err(e)) => error_text(ui, &format!("These options cannot be applied: {e}")),
        Some(Ok(check)) if check.problems.is_empty() => {
            ui.colored_label(
                egui::Color32::from_rgb(80, 170, 90),
                format!(
                    "Manifest check passed ({} PGC(s) removed). The finished manifest is checked again after encoding.",
                    check.removed_pgcs.len()
                ),
            );
        }
        Some(Ok(check)) => {
            warning_text(
                ui,
                "The manifest check found problems; the pack checks again after encoding and stops if they remain:",
            );
            for p in &check.problems {
                warning_text(ui, &format!("• {p}"));
            }
        }
    }
}

fn is_skipped(state: &AppState, target: &SkipTarget) -> bool {
    match target {
        SkipTarget::Title(t) => state.structure.skip_titles.contains(t),
        SkipTarget::Pgc(k) => state.structure.skip_pgcs.contains(k),
    }
}

fn set_skipped(state: &mut AppState, target: &SkipTarget, skip: bool) {
    match target {
        SkipTarget::Title(t) => toggle(&mut state.structure.skip_titles, *t, skip),
        SkipTarget::Pgc(k) => toggle(&mut state.structure.skip_pgcs, k.clone(), skip),
    }
}

fn toggle<T: PartialEq>(list: &mut Vec<T>, value: T, present: bool) {
    list.retain(|v| *v != value);
    if present {
        list.push(value);
    }
}
