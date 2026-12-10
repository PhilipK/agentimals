//! The windows the overlay opens, each a process of its own.

use crate::focus;
use crate::ipc;
use std::process::Child;

#[derive(Default)]
pub(super) struct Children {
    /// The settings window started from the cog, so a second click does not open another.
    settings: Option<Child>,
    /// The message window, while open.
    message: Option<Child>,
}

fn open(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

impl Children {
    /// Start the settings window, or raise the one started last if it is still open.
    pub(super) fn open_settings(&mut self) {
        if let Some(child) = self.settings.as_mut()
            && open(child)
        {
            // Still open, maybe behind other windows: bring it forward.
            focus::raise_process(child.id());
            return;
        }
        match spawn_self(&["settings"], None) {
            Ok(child) => {
                focus::raise_process(child.id());
                self.settings = Some(child);
            }
            Err(e) => eprintln!("agentimals: could not open settings: {e}"),
        }
    }

    /// Open the message window for a session with its `key`, closing one still open for another.
    pub(super) fn open_message(&mut self, id: &str, key: &str) {
        if let Some(mut child) = self.message.take()
            && open(&mut child)
        {
            let _ = child.kill();
            let _ = child.wait();
        }
        // The click came to us, so we may hand the foreground on: the box must get the keys.
        ipc::allow_foreground();
        match spawn_self(&["message", id], Some(key)) {
            Ok(child) => self.message = Some(child),
            Err(e) => eprintln!("agentimals: could not open the message window: {e}"),
        }
    }

    /// Let go of windows that were closed.
    pub(super) fn reap(&mut self) {
        for child in [&mut self.settings, &mut self.message] {
            if child.as_mut().is_some_and(|c| !open(c)) {
                *child = None;
            }
        }
    }
}

/// Run this binary again with `args`, as a window of its own (settings, message). `input` goes
/// to its stdin, which no other process can read.
fn spawn_self(args: &[&str], input: Option<&str>) -> std::io::Result<Child> {
    use std::process::Stdio;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.args(args).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::null());
    crate::proc::no_console(&mut cmd);
    let mut child = cmd.spawn()?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        use std::io::Write;
        stdin.write_all(format!("{input}\n").as_bytes())?;
    }
    Ok(child)
}
