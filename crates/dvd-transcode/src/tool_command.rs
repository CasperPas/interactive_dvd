//! The one place a child process is created. On Windows the child gets no
//! console window: a GUI program has no console of its own, so every console
//! child would otherwise open a window of its own.
//!
//! A child started here does not receive the console's Ctrl-C either, so every
//! run must be stopped through the cancel path (`ffmpeg_process`).

use std::ffi::OsStr;
use std::process::Command;

/// `CREATE_NO_WINDOW` from the Windows process creation flags.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A command for the external tool `program`, started without a console window.
pub fn tool_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_program_and_adds_no_arguments() {
        let command = tool_command("ffprobe");
        assert_eq!(command.get_program(), "ffprobe");
        assert_eq!(command.get_args().count(), 0);
    }
}
