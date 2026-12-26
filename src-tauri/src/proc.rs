//! Process spawning helpers.
//!
//! On Windows, every console subsystem executable (`ffmpeg.exe`, `ffprobe.exe`,
//! installers) flashes a brief black terminal window when spawned from a GUI
//! process unless `CREATE_NO_WINDOW` (`0x0800_0000`) is set. All subprocesses
//! in DropShrink go through this helper so no console window ever appears.

use std::ffi::OsStr;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Build a `tokio::process::Command` that never flashes a console window on
/// Windows.
pub fn tokio_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

/// Build a `std::process::Command` that never flashes a console window on
/// Windows.
#[allow(dead_code)]
pub fn std_command(program: impl AsRef<OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
