//! Navigation traces and scenarios: the contract shared with the libdvdnav
//! trace oracle (`tools/oracle/`).
//!
//! # Scenario format (`*.txt`)
//!
//! One step per line; `#` starts a comment; blank lines are ignored.
//!
//! | Step | Meaning (libdvdnav equivalent for the oracle) |
//! |---|---|
//! | `start` | reset, run first play (`dvdnav_open`, then read blocks) |
//! | `wait-cell-end` | if a cell plays: it ends (skip to the cell's end); otherwise nothing |
//! | `wait-still` | if a still is held: it ends (`dvdnav_still_skip`); otherwise nothing |
//! | `wait-buttons` | repeat "cell ends / still ends" until a button set is shown (max 64) |
//! | `wait-title` | repeat "cell ends / still ends" until a title-domain cell plays (max 256) |
//! | `select <n>` | select button `n` (`dvdnav_button_select`) |
//! | `activate` | activate the selected button (`dvdnav_button_activate`) |
//! | `up` `down` `left` `right` | arrow key (`dvdnav_*_button_select`) |
//! | `menu <root\|title\|audio\|subpicture\|angle\|chapter>` | menu key (`dvdnav_menu_call`) |
//! | `resume` | leave the menu and resume the title (`dvdnav_menu_call(DVD_MENU_Escape)` from a menu) |
//! | `next-chapter` `prev-chapter` | `dvdnav_next_pg_search` / `dvdnav_prev_pg_search` |
//! | `angle <n>` `audio <n>` `subpicture <n>` | stream changes (`subpicture` takes the raw SPRM 2 value) |
//! | `nav-timer` | the navigation timer expires (no libdvdnav equivalent) |
//! | `for-each-button` | at most once: the remaining steps run once per button of the set shown here |
//!
//! `for-each-button` produces one run per button `b` (1..=count): a fresh
//! VM replays the steps before it, then `select b`, then the steps after it.
//! Runs are labelled `<scenario>.b<b>`; without it the label is `<scenario>`.
//! A wait that cannot be met (stop, or the step limit) ends the run.
//! User operations prohibited by the PGC's UOP mask are ignored by this VM;
//! the oracle must skip them too.
//!
//! # Trace format (JSONL)
//!
//! One JSON object per line, written after each event for every resulting
//! cell start, still, highlight change (button set shown or hidden, button
//! selected) and stop. All lines of one event carry the state after that
//! event. Fields, in this order:
//!
//! | Field | Value |
//! |---|---|
//! | `domain` | `fp`, `vmgm`, `vtsm`, `vtst`, or `stop` (then every other field is 0, audio/subpicture -1) |
//! | `vts` | title set loaded (0 before any) |
//! | `pgcn` | PGC number in its table (menus: in the language unit; first play: 0) |
//! | `pgn` | program number |
//! | `celln` | cell number (for angle blocks: the angle's own cell) |
//! | `button` | SPRM 8 / 1024 |
//! | `still` | still seconds being held, 255 infinite, 0 when not in a still |
//! | `audio` | physical audio stream, -1 for none (as `dvdnav_get_active_audio_stream`) |
//! | `subpicture` | physical subpicture stream, `| 0x80` when hidden in a title, -1 for none (as `dvdnav_get_active_spu_stream`) |
//! | `angle` | SPRM 3 |
//! | `gprm` | only with `--registers`: GPRM 0..15; not part of the diff |
//!
//! Diffing: [`normalise`] both files (drops `gprm`, collapses consecutive
//! identical lines, so repeated oracle events such as STILL_FRAME per block
//! or VTS_CHANGE followed by CELL_CHANGE compare equal), then compare line
//! by line. For random/shuffle PGCs compare the set of cells, not the order.

mod scenario;
mod scenario_runner;
mod trace_line;

pub use scenario::{Scenario, ScenarioError, ScenarioStep, Step, parse_scenario};
pub use scenario_runner::{TraceRun, run_scenario};
pub use trace_line::{TraceLine, is_traced, normalise};
