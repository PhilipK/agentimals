use agentimals::{install, ipc};

const USAGE: &str = "agentimals: tiny always on top overlay for Claude Code and Copilot CLI sessions

usage:
  agentimals            run the overlay (same as `agentimals daemon`)
  agentimals hook       forward a Claude Code or Copilot CLI hook event on stdin to the overlay
  agentimals statusline forward usage limits from the status line, then run the wrapped one
  agentimals status     print the sessions the overlay knows about
  agentimals toggle     expand or collapse the panel (bind to a global shortcut)
  agentimals jump       focus the terminal of the session that most needs you
  agentimals listen     stop the answer playing, else play the next one, else the last again (read_aloud)
  agentimals say TEXT   from inside a Claude Code turn: read TEXT (or stdin) aloud for it, not the answer
  agentimals talk       play the answer not heard yet, else start a spoken reply, or send it (walkie)
  agentimals wait       as a background Stop hook: wait for a spoken reply to the turn that ended
  agentimals autohide   toggle auto hide: show only when a session needs you
  agentimals mute       mute or unmute all sounds
  agentimals settings   open the settings window (also the cog in the panel)
  agentimals quit       stop the overlay
  agentimals install    add hooks to ~/.claude/settings.json (and ~/.copilot/hooks) and start the overlay at login
  agentimals uninstall  remove both again
  agentimals --version  print the version (also -V)";

/// `agentimals say`: what the running Claude Code turn wants read aloud, from the arguments or stdin.
fn say() -> Result<(), String> {
    let session = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or("say: run it from a Claude Code session (CLAUDE_CODE_SESSION_ID is not set)")?;
    let args: Vec<String> = std::env::args().skip(2).collect();
    let text = if args.is_empty() || args == ["-"] {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| e.to_string())?;
        text
    } else {
        args.join(" ")
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("say: nothing to say".into());
    }
    ipc::send(&ipc::Request::Say { session, text }).map(drop)
}

fn main() {
    let arg = std::env::args().nth(1).unwrap_or_else(|| "daemon".into());
    let result = match arg.as_str() {
        "hook" => {
            ipc::run_hook();
            Ok(())
        }
        "statusline" => {
            agentimals::statusline::run();
            Ok(())
        }
        "daemon" => agentimals::run_daemon(),
        "status" => ipc::run_status(),
        "toggle" => ipc::send(&ipc::Request::Toggle).map(drop),
        "jump" => {
            ipc::allow_foreground();
            ipc::send(&ipc::Request::Jump).map(drop)
        }
        "listen" => ipc::send(&ipc::Request::Listen).map(drop),
        "say" => say(),
        "talk" => ipc::send(&ipc::Request::Talk).map(drop),
        "wait" => {
            agentimals::walkie::run_wait();
            Ok(())
        }
        "autohide" => ipc::send(&ipc::Request::AutoHide).map(drop),
        "mute" => ipc::send(&ipc::Request::Mute).map(drop),
        "settings" => agentimals::run_settings(),
        // The message box, when the daemon runs as `agentimals daemon`; not for use by hand.
        "message" => match std::env::args().nth(2) {
            Some(session) => agentimals::run_message(&session),
            None => Err("the message box opens from the bubble in the panel".into()),
        },
        "quit" => ipc::send(&ipc::Request::Quit).map(drop),
        "install" => install::install(),
        "uninstall" => install::uninstall(),
        "--version" | "-V" => {
            println!("agentimals {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => {
            println!("{USAGE}");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("agentimals: {e}");
        std::process::exit(1);
    }
}
