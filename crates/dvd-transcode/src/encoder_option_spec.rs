//! The shape of an advanced encoder option: its id, the values it takes and
//! where a set value is written in the ffmpeg command. The per-encoder lists
//! are in [`crate::encoder_option_table`].

/// The values an option takes. An option that is not set is left to the
/// encoder's default, so there is no "default" value here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    /// A whole number in `min..=max`.
    Int { min: i64, max: i64 },
    /// One of the listed values, each with the label shown in the window.
    Choice(&'static [(&'static str, &'static str)]),
}

/// Where a set value goes in the ffmpeg command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// `-flag value`.
    Flag(&'static str),
    /// `key=value` in the dictionary option `-option` (`-svtav1-params`, ...),
    /// joined with the other entries of that option.
    Param {
        option: &'static str,
        key: &'static str,
    },
    /// Average bitrate in kbit/s: replaces the constant-quality arguments.
    Bitrate,
    /// Peak rate in kbit/s (`-maxrate`, with a buffer of twice that). Needs
    /// [`Target::Bitrate`].
    MaxRate,
    /// Longest distance between keyframes in seconds, written as `-g` frames.
    KeyframeSeconds,
}

/// One advanced option of one or more encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionSpec {
    /// Key in [`VideoSettings::advanced`](crate::encode_settings::VideoSettings::advanced)
    /// and on the command line (`--encoder-option ID=VALUE`).
    pub id: &'static str,
    /// Label in the window.
    pub label: &'static str,
    /// One line of help in the window.
    pub help: &'static str,
    pub kind: OptionKind,
    /// Value the window puts in when the option is switched on.
    pub default: &'static str,
    pub target: Target,
}

impl OptionSpec {
    /// Checks one value of this option; the message names the option.
    pub fn check_value(&self, value: &str) -> Result<(), String> {
        match self.kind {
            OptionKind::Int { min, max } => {
                let n: i64 = value
                    .parse()
                    .map_err(|_| format!("{}: {value:?} is not a whole number", self.label))?;
                if (min..=max).contains(&n) {
                    Ok(())
                } else {
                    Err(format!("{}: {n} is outside {min} to {max}", self.label))
                }
            }
            OptionKind::Choice(items) => {
                if items.iter().any(|(v, _)| *v == value) {
                    Ok(())
                } else {
                    let list: Vec<&str> = items.iter().map(|(v, _)| *v).collect();
                    Err(format!(
                        "{}: {value:?} is not one of {}",
                        self.label,
                        list.join(", ")
                    ))
                }
            }
        }
    }

    /// Window label of a choice value (`None` for a value the option does not take).
    pub fn choice_label(&self, value: &str) -> Option<&'static str> {
        match self.kind {
            OptionKind::Choice(items) => items.iter().find(|(v, _)| *v == value).map(|(_, l)| *l),
            OptionKind::Int { .. } => None,
        }
    }
}
