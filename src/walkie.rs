//! Walkie talkie: answer a finished Claude Code turn by voice, without going to its terminal.
//!
//! When a turn ends, a background Stop hook (`agentimals wait`, installed with `asyncRewake`) asks
//! the daemon for a reply and waits. Claude Code ends the turn as usual meanwhile, so the terminal
//! is free. `agentimals talk` records the user, a speech to text server writes it down, and the
//! daemon hands the text to the waiting hook, which exits with code 2: Claude Code wakes the
//! session up with it. Nothing is ever typed into a window.

use crate::ipc::{self, Request};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// What Claude reads when a spoken reply wakes it.
pub fn wake_text(said: &str) -> String {
    format!("The user answered by voice, away from the terminal (speech to text, so a word may be off): {said}")
}

/// `agentimals wait`, as a Stop hook run in the background: wait for a spoken reply to the turn
/// that ended, and wake Claude with it. Exits quietly when walkie talkie is off, the daemon is not
/// there, or the wait is over without a reply.
pub fn run_wait() {
    let Some(payload) = ipc::read_payload(std::io::stdin()) else { return };
    if !ipc::ends_turn(&payload) || !crate::config::try_load().is_ok_and(|c| c.walkie) {
        return;
    }
    let Some(session) = crate::agents::session_id(&payload).map(str::to_string) else { return };
    let Ok(conn) = ipc::send(&Request::Wait { session }) else { return };
    if let Some(said) = ipc::wait_reply(conn) {
        eprintln!("{}", wake_text(&said));
        std::process::exit(2);
    }
}

/// A recording of the user in progress, into a WAV file.
pub struct Recording {
    child: Child,
    path: PathBuf,
}

/// Start recording the default microphone into `path`. Linux only for now, through PipeWire's
/// `pw-record`, mono at 16 kHz as speech to text wants it.
pub fn record(path: &Path) -> Result<Recording, String> {
    if !cfg!(target_os = "linux") {
        return Err("talking needs Linux (pw-record) for now".into());
    }
    let child = Command::new("pw-record")
        .args(["--rate", "16000", "--channels", "1", "--format", "s16"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not run pw-record: {e}"))?;
    Ok(Recording { child, path: path.to_path_buf() })
}

impl Recording {
    /// A recording of nothing, for a minute.
    #[cfg(all(test, unix))]
    pub(crate) fn stand_in(path: &Path) -> Recording {
        Recording { child: Command::new("sleep").arg("60").spawn().unwrap(), path: path.to_path_buf() }
    }

    /// Stop recording and return the file. An interrupt lets the recorder finish the WAV header.
    pub fn finish(mut self) -> PathBuf {
        #[cfg(unix)]
        unsafe {
            libc::kill(self.child.id() as libc::pid_t, libc::SIGINT);
        }
        #[cfg(not(unix))]
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.path
    }

    /// Stop recording and throw it away.
    pub fn cancel(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Write down what was said in the WAV file at `wav`, through `curl` as for read aloud.
pub fn transcribe(url: &str, model: &str, wav: &Path) -> Result<String, String> {
    let mut cmd = crate::speech::curl(120);
    cmd.arg("--form")
        .arg(format!("file=@{}", wav.display()))
        .args(["--form-string", &format!("model={model}"), "--form-string", "response_format=json"])
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let out = cmd.output().map_err(|e| format!("could not run curl: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("no text from {url} (is the speech to text server running?): {}", why.trim()));
    }
    transcript(&out.stdout).ok_or_else(|| "the speech to text server's answer has no text".into())
}

/// The text of a transcription answer, `{"text": "..."}`, on one line.
fn transcript(body: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    Some(crate::text::message_line(v.get("text")?.as_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcripts_come_on_one_line() {
        assert_eq!(transcript(br#"{"text": " Yes,\n go on. "}"#).as_deref(), Some("Yes, go on."));
        assert_eq!(transcript(br#"{"text": ""}"#).as_deref(), Some(""));
        assert_eq!(transcript(b"<html>"), None);
        assert_eq!(transcript(br#"{"error": "x"}"#), None);
    }

    #[test]
    fn the_wake_text_says_it_was_spoken() {
        let text = wake_text("commit it");
        assert!(text.ends_with(": commit it"));
        assert!(text.contains("voice"));
    }
}
