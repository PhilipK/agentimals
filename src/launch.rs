//! Start a new coding agent in a terminal, for a spoken reply that has no session to go to.

use std::process::{Command, Stdio};

/// Where and how to start one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    /// The folder it works in.
    pub dir: String,
    /// Its first prompt.
    pub prompt: String,
    /// A kitty to open it in as a tab, by its remote control address (`KITTY_LISTEN_ON`).
    pub kitty: Option<String>,
    /// macOS: open it as a tab of iTerm2, where the last session ran.
    pub iterm: bool,
}

/// What a new agent is first told, of what the user said.
pub fn prompt(said: &str) -> String {
    format!(
        "The user asked for a new session by voice, away from the terminal (speech to text, so a word may be off): {said}"
    )
}

/// Start `claude` with the prompt, through `command` when it is given (`{dir}` and `{prompt}` in
/// it filled in), else as a tab of the iTerm2 or kitty known, else in a new kitty window, else on
/// macOS in iTerm2.
pub fn start(launch: &Launch, command: &[String]) -> Result<(), String> {
    if let Some((bin, args)) = command.split_first() {
        let fill = |a: &String| a.replace("{dir}", &launch.dir).replace("{prompt}", &launch.prompt);
        let mut cmd = Command::new(fill(bin));
        cmd.args(args.iter().map(fill)).current_dir(&launch.dir);
        return detach(cmd).map_err(|e| format!("could not run {bin}: {e}"));
    }
    in_terminal(launch)
}

#[cfg(unix)]
fn in_terminal(launch: &Launch) -> Result<(), String> {
    let mac = cfg!(target_os = "macos");
    if launch.iterm && mac && in_iterm(launch).is_ok() {
        return Ok(());
    }
    in_kitty(launch).or_else(|e| if mac { in_iterm(launch).map_err(|_| e) } else { Err(e) })
}

/// Opens a tab in iTerm2's front window (a window when it has none) and types the line in, so it
/// runs in the user's shell with its `PATH`. The values go in as arguments, never into the script.
#[cfg(unix)]
const ITERM_LAUNCH: &str = r#"on run argv
	set todo to item 1 of argv
	tell application id "com.googlecode.iterm2"
		if (count of windows) is 0 then
			set w to (create window with default profile)
		else
			set w to current window
			tell w to create tab with default profile
		end if
		tell current session of w to write text todo
	end tell
end run"#;

#[cfg(unix)]
fn in_iterm(launch: &Launch) -> Result<(), String> {
    let out = Command::new("osascript")
        .args(["-e", ITERM_LAUNCH, &shell_line(launch)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("could not run osascript: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("iTerm2 did not open a tab: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// `cd <dir> && claude <prompt>`, quoted for the shell. The prompt's straight apostrophes become
/// curly ones, so it needs no escapes that shells (fish) read differently.
#[cfg(unix)]
fn shell_line(launch: &Launch) -> String {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    format!("cd {} && claude {}", quote(&launch.dir), quote(&launch.prompt.replace('\'', "\u{2019}")))
}

#[cfg(unix)]
fn in_kitty(launch: &Launch) -> Result<(), String> {
    let bins = crate::focus::bins("kitty");
    if let Some(to) = &launch.kitty {
        let dir = launch.dir.as_str();
        let args = ["@", "--to", to, "launch", "--type=tab", "--cwd", dir, "claude", &launch.prompt];
        if bins.iter().any(|bin| {
            Command::new(bin)
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        }) {
            return Ok(());
        }
    }
    let mut last = None;
    for bin in &bins {
        let mut cmd = Command::new(bin);
        cmd.args(["--detach", "--directory", &launch.dir, "claude", &launch.prompt]);
        match detach(cmd) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
    }
    Err(format!("could not run kitty (or set new_agent_command): {}", last.map_or_else(String::new, |e| e.to_string())))
}

#[cfg(not(unix))]
fn in_terminal(_: &Launch) -> Result<(), String> {
    Err("set new_agent_command to start a new agent".into())
}

/// Run `cmd` on its own, and reap it in the background when it is done.
fn detach(mut cmd: Command) -> std::io::Result<()> {
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NEW_CONSOLE: a terminal program gets a window of its own.
        cmd.creation_flags(0x0000_0010);
    }
    let mut child = cmd.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_says_it_was_spoken_and_never_starts_as_a_flag() {
        let p = prompt("-fix the tests");
        assert!(p.ends_with(": -fix the tests"));
        assert!(p.contains("voice"));
        assert!(!p.starts_with('-'));
    }

    #[cfg(unix)]
    #[test]
    fn the_shell_line_quotes_the_folder_and_prompt() {
        let launch = Launch { dir: "/src/it's".into(), prompt: "don't $(rm) it".into(), kitty: None, iterm: true };
        assert_eq!(shell_line(&launch), "cd '/src/it'\\''s' && claude 'don\u{2019}t $(rm) it'");
    }
}
