//! Every Claude Code and Copilot CLI session as an animal in a screen corner.
//!
//! A hook payload comes in over `ipc`; `agents` makes an event of it, `session` knows what that means,
//! `overlay` decides what to show and `art` draws it, as who `cast` says it is, in the window that
//! `platform` provides. `cast` knows of no sessions, `session` of no hook payloads, and `art` of no
//! layout: a new agent goes into `agents`, a new look into `art`, and neither should need the others.

pub mod agents;
pub mod art;
mod autohide;
pub mod cast;
mod clock;
pub mod config;
mod ear;
mod focus;
pub mod gamepad;
pub mod headset;
pub mod install;
pub mod ipc;
mod launch;
pub mod limits;
mod migrate;
pub mod overlay;
mod platform;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod player;
mod private;
mod proc;
pub mod render;
mod repo;
pub mod session;
mod shell;
mod sound;
mod speech;
pub mod statusline;
mod store;
mod text;
pub mod transcript;
pub mod walkie;
pub mod windows;

/// Open the settings window (`agentimals settings`).
pub fn run_settings() -> Result<(), String> {
    migrate::run();
    windows::settings::run()
}

/// The message box for a session, started by the daemon when its speech bubble is clicked. It
/// can only send with the key the daemon hands it on stdin.
pub fn run_message(session: &str) -> Result<(), String> {
    if !config::try_load()?.messages {
        return Err(
            "messages are off: turn on \"Message bubble\" in the settings, or set \"messages\": true in config.json"
                .into(),
        );
    }
    windows::message::run(session)
}

/// Run the overlay.
pub fn run_daemon() -> Result<(), String> {
    migrate::run();
    gamepad::start();
    headset::start();
    platform::run()
}
