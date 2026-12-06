//! JSON form of commands (raw beside decoded, reload from raw) and the
//! disassembly text.

mod decode_helpers;

use decode_helpers::raw;
use dvd_core::vm::*;

#[test]
fn json_keeps_raw_beside_decoded_and_reloads_from_raw() {
    let cmd = VmCommand::from_hex("3002000000010000").unwrap();
    let json = serde_json::to_value(cmd).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "raw": "3002000000010000", "op": "jump", "cond": null,
                            "jump": { "kind": "jump_tt", "ttn": 1 } })
    );
    let back: VmCommand = serde_json::from_value(json).unwrap();
    assert_eq!(back, cmd);
    let unknown = VmCommand::from_hex("e000000000000000").unwrap();
    assert_eq!(
        serde_json::to_value(unknown).unwrap(),
        serde_json::json!({ "raw": "e000000000000000", "op": "unknown" })
    );
    let cond = serde_json::to_value(decode(raw("00910003ff000005"))).unwrap();
    assert_eq!(
        cond["cond"],
        serde_json::json!({ "cmp": "and", "lhs": {"gprm": 3}, "rhs": {"imm": 65280} })
    );
}

#[test]
fn disassembly_is_readable() {
    let text = |hex| decode(raw(hex)).to_string();
    assert_eq!(text("00910003ff000005"), "if (g[3] & 65280) Goto 5");
    assert_eq!(text("7100000520000000"), "g[5] = 8192");
    assert_eq!(
        text("3006000101830000"),
        "JumpSS VTSM (vts 1, title 1, menu 3)"
    );
    assert_eq!(
        text("71a4020100050007"),
        "if (g[2] == 7) { g[1] = 5; LinkPGCN 7 }"
    );
    assert_eq!(text("2001000000000401"), "LinkTopC (button 1)");
}
