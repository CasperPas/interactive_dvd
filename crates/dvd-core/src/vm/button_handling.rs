//! Menu buttons: showing a cell's button set (forced select / forced
//! action), selection by number or arrow key, auto-action, activation.

use super::command_exec::run_commands;
use super::events::{Action, Direction};
use super::interpreter::{Flow, Interpreter};
use super::state::Playback;
use super::user_operations::uop;
use crate::manifest::ButtonSet;

impl Interpreter {
    /// On entering a cell: shows the cell's first button set (lowest
    /// `from`), or hides the previous one. The highlighted button is the
    /// forced-select button, else SPRM 8's button, reset to 1 when out of
    /// range. A forced-action button is activated at once.
    pub(super) fn enter_button_set(&mut self) -> Flow {
        let Some(cell_ref) = self.current_cell_ref() else {
            return Flow::Wait;
        };
        let set = (0..self.manifest.button_sets.len())
            .filter(|&i| self.manifest.button_sets[i].cell_ref == cell_ref)
            .min_by(|&a, &b| {
                let sets = &self.manifest.button_sets;
                sets[a].from.total_cmp(&sets[b].from)
            });
        match set {
            Some(index) => self.show_button_set(index),
            None => {
                self.hide_buttons();
                Flow::Wait
            }
        }
    }

    /// Runtime report that the cell time entered set `set`'s range (or,
    /// with `None`, left every range): the set is shown as on cell entry.
    pub(super) fn button_set_changed(&mut self, set: Option<usize>) -> Flow {
        if self.state.playback != Playback::Cell {
            return Flow::Wait;
        }
        let Some(index) = set else {
            self.hide_buttons();
            return Flow::Wait;
        };
        let of_this_cell = self
            .manifest
            .button_sets
            .get(index)
            .is_some_and(|s| Some(&s.cell_ref) == self.current_cell_ref().as_ref());
        if !of_this_cell || self.state.buttons == Some(index) {
            return Flow::Wait;
        }
        self.show_button_set(index)
    }

    /// Shows set `index`: the forced-select button, else SPRM 8's button
    /// (reset to 1 when out of range), then any forced action.
    fn show_button_set(&mut self, index: usize) -> Flow {
        let bs = &self.manifest.button_sets[index];
        let count = bs.buttons.len();
        let mut selected = self.state.registers.button();
        if bs.forced_select != 0 {
            selected = bs.forced_select;
        }
        if selected == 0 || usize::from(selected) > count {
            selected = 1;
        }
        let forced_action = bs.forced_action;
        self.state.buttons = Some(index);
        self.state.registers.set_button(selected);
        self.emit(Action::ShowButtons {
            set: index,
            selected,
        });
        if forced_action != 0 && usize::from(forced_action) <= count {
            self.state.registers.set_button(forced_action);
            self.emit(Action::ShowButtons {
                set: index,
                selected: forced_action,
            });
            return self.run_button_command();
        }
        Flow::Wait
    }

    pub(super) fn hide_buttons(&mut self) {
        if self.state.buttons.take().is_some() {
            self.emit(Action::HideButtons);
        }
    }

    fn current_cell_ref(&self) -> Option<String> {
        let cell = usize::from(self.state.location.cell).checked_sub(1)?;
        Some(self.pgc()?.cells.get(cell)?.cell_ref.clone())
    }

    fn shown_set(&self) -> Option<&ButtonSet> {
        self.manifest.button_sets.get(self.state.buttons?)
    }

    /// Selects button `n`; an auto-action button is activated at once.
    pub(super) fn select_button(&mut self, n: u8) -> Flow {
        if self.prohibited(uop::BUTTON) {
            return Flow::Wait;
        }
        let Some(set) = self.state.buttons else {
            return Flow::Wait;
        };
        let Some(button) = self
            .shown_set()
            .and_then(|s| s.buttons.get(usize::from(n).checked_sub(1)?))
        else {
            return Flow::Wait;
        };
        let auto_action = button.auto_action;
        self.state.registers.set_button(n);
        self.emit(Action::ShowButtons { set, selected: n });
        if auto_action {
            self.run_button_command()
        } else {
            Flow::Wait
        }
    }

    /// Arrow key: follows the selected button's navigation link.
    pub(super) fn move_selection(&mut self, d: Direction) -> Flow {
        let current = usize::from(self.state.registers.button());
        let target = self
            .shown_set()
            .and_then(|s| s.buttons.get(current.checked_sub(1)?))
            .map(|b| match d {
                Direction::Up => b.nav.up,
                Direction::Down => b.nav.down,
                Direction::Left => b.nav.left,
                Direction::Right => b.nav.right,
            });
        match target {
            Some(t) if t != 0 => self.select_button(t),
            _ => Flow::Wait,
        }
    }

    /// Activates the selected button. With no valid button during a still,
    /// activation ends the still (libdvdnav's rule for button-less stills).
    pub(super) fn activate_button(&mut self) -> Flow {
        if self.prohibited(uop::BUTTON) {
            return Flow::Wait;
        }
        let current = usize::from(self.state.registers.button());
        let valid = self
            .shown_set()
            .is_some_and(|s| current >= 1 && current <= s.buttons.len());
        if valid {
            return self.run_button_command();
        }
        match self.state.playback {
            Playback::Still { .. } => Flow::CellPost,
            _ => Flow::Wait,
        }
    }

    /// Runs the selected button's command; without a link nothing moves.
    fn run_button_command(&mut self) -> Flow {
        let current = usize::from(self.state.registers.button());
        let Some(cmd) = self
            .shown_set()
            .and_then(|s| s.buttons.get(current.checked_sub(1)?))
            .map(|b| b.cmd)
        else {
            return Flow::Wait;
        };
        let s = &mut self.state;
        match run_commands(&[cmd], &mut s.registers, &mut s.rng, &mut self.budget) {
            Ok(Some(t)) => self.transfer(t, Flow::Wait),
            Ok(None) => Flow::Wait,
            Err(_) => Flow::Stop,
        }
    }
}
