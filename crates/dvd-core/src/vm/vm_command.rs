//! A navigation command as stored in the manifest: raw bytes plus decoded form.
//!
//! JSON form: `{ "raw": "3002000000010000", "op": "jump", ... }` with the
//! decoded fields flattened beside `raw`. On load only `raw` is read and the
//! command is decoded again, so the decoded form can never disagree with the
//! bytes.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::command_ast::{Command, RawBytes};
use super::command_decode::decode;

/// One 8-byte command with its decoded form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmCommand {
    pub raw: [u8; 8],
    pub decoded: Command,
}

impl VmCommand {
    /// Decodes `raw`; never fails (reserved patterns decode to `Unknown`).
    pub fn new(raw: [u8; 8]) -> Self {
        Self {
            raw,
            decoded: decode(raw),
        }
    }

    /// Parses 16 hex digits.
    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != 16 || !hex.is_ascii() {
            return None;
        }
        let mut raw = [0u8; 8];
        for (i, out) in raw.iter_mut().enumerate() {
            *out = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self::new(raw))
    }

    /// Raw bytes as 16 lowercase hex digits.
    pub fn hex(&self) -> String {
        RawBytes(self.raw).to_string()
    }
}

#[derive(Serialize)]
struct Known<'a> {
    raw: RawBytes,
    #[serde(flatten)]
    decoded: &'a Command,
}

#[derive(Serialize)]
struct Unknown {
    raw: RawBytes,
    op: &'static str,
}

impl Serialize for VmCommand {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let raw = RawBytes(self.raw);
        match &self.decoded {
            Command::Unknown { .. } => Unknown { raw, op: "unknown" }.serialize(s),
            decoded => Known { raw, decoded }.serialize(s),
        }
    }
}

#[derive(Deserialize)]
struct RawOnly {
    raw: String,
}

impl<'de> Deserialize<'de> for VmCommand {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let RawOnly { raw } = RawOnly::deserialize(d)?;
        VmCommand::from_hex(&raw)
            .ok_or_else(|| serde::de::Error::custom(format!("bad command hex {raw:?}")))
    }
}
