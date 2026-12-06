//! One trace line, its JSONL encoding and the normalisation used for diffs.

use std::io::{self, Write};

use serde::{Deserialize, Serialize};

use crate::vm::{Action, Interpreter, Playback};

/// One navigation snapshot. See the [module docs](super) for each field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceLine {
    pub domain: String,
    pub vts: u8,
    pub pgcn: u16,
    pub pgn: u8,
    pub celln: u8,
    pub button: u8,
    pub still: u8,
    pub audio: i16,
    pub subpicture: i16,
    pub angle: u16,
    /// GPRM 0..15, written by this VM only (`--registers`); never diffed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gprm: Option<[u16; 16]>,
}

/// Actions that produce a trace line (the oracle's CELL_CHANGE,
/// STILL_FRAME, HIGHLIGHT and STOP events).
pub fn is_traced(action: &Action) -> bool {
    !matches!(action, Action::SelectStreams(_))
}

impl TraceLine {
    /// Snapshot of `vm` after an event, for one traced action.
    pub fn capture(vm: &Interpreter, with_registers: bool) -> Self {
        let state = vm.state();
        let gprm = with_registers.then(|| state.registers.gprms());
        if state.playback == Playback::Stopped {
            return Self {
                domain: "stop".to_owned(),
                vts: 0,
                pgcn: 0,
                pgn: 0,
                celln: 0,
                button: 0,
                still: 0,
                audio: -1,
                subpicture: -1,
                angle: 0,
                gprm,
            };
        }
        let loc = state.location;
        let streams = vm.stream_selection();
        let subpicture = streams.subpicture.map_or(-1, |s| {
            i16::from(s) | if streams.sub_visible { 0 } else { 0x80 }
        });
        Self {
            domain: loc.domain.trace_name().to_owned(),
            vts: loc.vts,
            pgcn: loc.pgcn,
            pgn: loc.pgn,
            celln: loc.cell,
            button: state.registers.button(),
            still: match state.playback {
                Playback::Still { seconds } => seconds,
                _ => 0,
            },
            audio: streams.audio.map_or(-1, i16::from),
            subpicture,
            angle: state.registers.sprm(crate::vm::registers::sprm::ANGLE),
            gprm,
        }
    }

    /// Writes the line as one JSON object plus `\n`.
    pub fn write_jsonl(&self, out: &mut impl Write) -> io::Result<()> {
        serde_json::to_writer(&mut *out, self)?;
        out.write_all(b"\n")
    }
}

/// Parses JSONL text (from either side) and normalises it for diffing:
/// blank lines are skipped, `gprm` and unknown fields are dropped, and
/// consecutive identical lines are collapsed into one.
pub fn normalise(jsonl: &str) -> Result<Vec<TraceLine>, serde_json::Error> {
    let mut lines: Vec<TraceLine> = Vec::new();
    for text in jsonl.lines().filter(|l| !l.trim().is_empty()) {
        let mut line: TraceLine = serde_json::from_str(text)?;
        line.gprm = None;
        if lines.last() != Some(&line) {
            lines.push(line);
        }
    }
    Ok(lines)
}
