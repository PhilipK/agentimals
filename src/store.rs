//! What the overlay keeps across restarts.

use crate::cast::Book;
use crate::ipc;
use crate::session::State;

pub fn state_path() -> std::path::PathBuf {
    // Not the running overlay's own when testing.
    if cfg!(test) {
        return std::env::temp_dir().join(format!("agentimals-overlay-test-{}.json", std::process::id()));
    }
    ipc::runtime_dir().join("agentimals-state.json")
}

/// Runtime `agentimals autohide` choice, kept next to the state file so it survives restarts.
pub fn autohide_path() -> std::path::PathBuf {
    state_path().with_file_name("agentimals-autohide.json")
}

/// Runtime `agentimals mute` choice, kept next to the state file so it survives restarts.
pub fn mute_path() -> std::path::PathBuf {
    state_path().with_file_name("agentimals-mute.json")
}

/// Answers read aloud and spoken replies being recorded, while the overlay runs.
pub fn speech_dir() -> std::path::PathBuf {
    ipc::runtime_dir().join("agentimals-speech")
}

pub fn save_state(state: &State) {
    if let Ok(json) = serde_json::to_vec(state) {
        let tmp = state_path().with_extension("tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(tmp, state_path());
        }
    }
}

pub fn load_state() -> State {
    let mut st: State =
        std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    st.book = Book::load();
    st.reap();
    st
}
