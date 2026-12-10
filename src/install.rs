//! Wire agentimals into Claude Code (settings.json hooks) and Copilot CLI (a hooks file), and start
//! the overlay at login:
//! a systemd user service on Linux, a LaunchAgent on macOS, a Run registry value on Windows.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Notification",
    "Stop",
    "StopFailure",
    "SubagentStart",
    "SubagentStop",
    "PreCompact",
    "PostCompact",
    "PermissionDenied",
    "TaskCreated",
    "TaskCompleted",
];

/// How long Claude Code lets the walkie talkie hook (`agentimals wait`) wait for a spoken reply, in
/// seconds: a day, as the daemon lets it go after `walkie_wait_mins`. Left out, Claude Code stops a
/// background hook after 10 minutes. It runs in the background, so the turn is not held up.
const WAIT_SECS: u64 = 24 * 60 * 60;

/// The background Stop hook that waits for a spoken reply and wakes Claude with it (exit code 2).
fn wait_hook(exe: &Path) -> Value {
    json!({"hooks": [{"type": "command", "command": command(exe, "wait"), "asyncRewake": true, "timeout": WAIT_SECS}]})
}

/// Copilot CLI events, under their Claude style aliases so the payloads come in Claude's shape.
/// PermissionRequest is left out: Copilot fires it before checking whether the tool needs a
/// prompt at all; the permission_prompt Notification marks real prompts. Subagent events are
/// left out as Copilot documents no alias for the start event.
const COPILOT_EVENTS: &[&str] = &[
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Notification",
    "Stop",
    "ErrorOccurred",
];

/// `~/.copilot` (or `$COPILOT_HOME`), when Copilot CLI has been used on this machine.
pub(crate) fn copilot_home() -> Option<PathBuf> {
    let dir = std::env::var_os("COPILOT_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::config::home().join(".copilot"));
    dir.is_dir().then_some(dir)
}

fn copilot_hooks_path(home: &Path) -> PathBuf {
    home.join("hooks").join("agentimals.json")
}

/// Copilot CLI hooks file. Copilot runs `bash` on Linux and macOS and `powershell` on Windows. It
/// denies every tool call whose PreToolUse hook fails, so the commands succeed whatever happens,
/// also when the binary is gone.
fn copilot_hooks(exe: &Path) -> Value {
    let path = exe.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let quoted = format!("'{}'", path.replace('\'', "'\\''"));
    let bash = format!("{} hook || true", if cfg!(windows) { quoted.replace('\\', "/") } else { quoted });
    let powershell = format!("try {{ & '{}' hook }} catch {{}}; exit 0", path.replace('\'', "''"));
    let entry = json!([{"type": "command", "bash": bash, "powershell": powershell, "timeoutSec": 5}]);
    let hooks: serde_json::Map<String, Value> = COPILOT_EVENTS.iter().map(|e| (e.to_string(), entry.clone())).collect();
    json!({"version": 1, "hooks": hooks})
}

fn create_parent(path: &Path) -> Result<(), String> {
    match path.parent() {
        Some(dir) => std::fs::create_dir_all(dir).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

fn install_copilot(exe: &Path) -> Result<(), String> {
    let Some(home) = copilot_home() else { return Ok(()) };
    let path = copilot_hooks_path(&home);
    create_parent(&path)?;
    let text = serde_json::to_string_pretty(&copilot_hooks(exe)).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("Copilot CLI hooks written to {}", path.display());
    Ok(())
}

fn uninstall_copilot() {
    if let Some(home) = copilot_home() {
        let _ = std::fs::remove_file(copilot_hooks_path(&home));
    }
}

fn settings_path() -> PathBuf {
    settings_in(std::env::var_os("CLAUDE_CONFIG_DIR"), &crate::config::home())
}

/// `env` is `$CLAUDE_CONFIG_DIR`.
fn settings_in(env: Option<std::ffi::OsString>, home: &Path) -> PathBuf {
    env.filter(|v| !v.is_empty()).map_or_else(|| home.join(".claude"), PathBuf::from).join("settings.json")
}

/// An `agentimals <sub>` command line. Claude Code on Windows runs hooks through Git Bash, which eats
/// backslashes, so use forward slashes there; quote paths the shell would read something into.
fn command(exe: &Path, sub: &str) -> String {
    let mut path = exe.to_string_lossy().into_owned();
    if cfg!(windows) {
        path = path.trim_start_matches(r"\\?\").replace('\\', "/");
    }
    if !path.chars().all(|c| c.is_alphanumeric() || "/:._-+@%,=".contains(c)) {
        let mut quoted = String::new();
        for c in path.chars() {
            if matches!(c, '"' | '$' | '`' | '\\') {
                quoted.push('\\');
            }
            quoted.push(c);
        }
        path = format!("\"{quoted}\"");
    }
    format!("{path} {sub}")
}

/// Whether a command line is `agentimals <sub>` and nothing more, or agentdot as it used to be
/// called. The binary's own name counts, not folders on the way to it.
fn runs_us(v: &Value, sub: &str) -> bool {
    let Some(line) = v["command"].as_str() else { return false };
    if std::env::current_exe().is_ok_and(|exe| line == command(&exe, sub)) {
        return true;
    }
    let Some(exe) = line.strip_suffix(sub).and_then(|l| l.strip_suffix(' ')) else { return false };
    // As `command` writes it: quoted unless the path is plain.
    let exe = match exe.strip_prefix('"').and_then(|e| e.strip_suffix('"')) {
        Some(quoted) if !quoted.contains('"') => quoted,
        None if !exe.contains(char::is_whitespace) => exe,
        _ => return false,
    };
    let name = exe.rsplit(['/', '\\']).next().unwrap_or(exe);
    ["agentimals", "agentdot"].iter().any(|us| crate::proc::is_named(name, us))
}

fn is_ours_statusline(v: &Value) -> bool {
    runs_us(v, "statusline")
}

/// Put `agentimals statusline` in front of the user's status line (it only receives the usage
/// limits), keeping the original to run after it. Other fields like `padding` stay.
fn wrap_statusline(settings: &mut Value, ours: &str) -> Result<(), String> {
    let obj = settings.as_object_mut().ok_or("settings.json is not an object")?;
    let saved = crate::statusline::wrapped_path();
    let current = obj.get("statusLine").cloned();
    let mut line = match current {
        Some(v) if is_ours_statusline(&v) => v,
        Some(v) if v.get("command").is_some() => {
            create_parent(&saved)?;
            std::fs::write(&saved, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            println!("status line wrapped, original kept in {}", saved.display());
            v
        }
        _ => {
            let _ = std::fs::remove_file(&saved);
            json!({"type": "command"})
        }
    };
    line["command"] = json!(ours);
    obj.insert("statusLine".into(), line);
    Ok(())
}

/// Give the user's status line back, or drop ours if there was none. Returns whether it was ours;
/// the kept original may go once the settings are written.
fn unwrap_statusline(settings: &mut Value) -> bool {
    let Some(obj) = settings.as_object_mut() else { return false };
    if !obj.get("statusLine").is_some_and(is_ours_statusline) {
        return false;
    }
    let saved = crate::statusline::wrapped_path();
    match std::fs::read_to_string(&saved).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        Some(orig) => obj.insert("statusLine".into(), orig),
        None => obj.remove("statusLine"),
    };
    true
}

/// Remove our hooks from settings, returning the edited document. Other hooks stay, also those
/// that share an entry with one of ours.
fn strip(mut settings: Value) -> Value {
    if let Some(events) = settings.get_mut("hooks").and_then(Value::as_object_mut) {
        for entries in events.values_mut().filter_map(Value::as_array_mut) {
            entries.retain_mut(|entry| {
                let Some(hooks) = entry.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
                let before = hooks.len();
                hooks.retain(|h| !runs_us(h, "hook") && !runs_us(h, "wait"));
                hooks.len() == before || !hooks.is_empty()
            });
        }
        events.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    }
    settings
}

/// Whether Claude Code runs `agentimals wait` when a turn ends, as the walkie talkie needs. Installs
/// from before it came along do not.
pub fn walkie_hooked() -> bool {
    read_settings(&settings_path()).is_ok_and(|s| waits(&s))
}

fn waits(settings: &Value) -> bool {
    let hooks = |entry: &Value| entry["hooks"].as_array().is_some_and(|hs| hs.iter().any(|h| runs_us(h, "wait")));
    settings["hooks"]["Stop"].as_array().is_some_and(|entries| entries.iter().any(hooks))
}

/// The settings, empty when there are none yet. Any other trouble reading them is an error: taken
/// for empty, they would be overwritten, permission rules and all.
fn read_settings(path: &Path) -> Result<Value, String> {
    let fail = |e: String| format!("{}: {e}", path.display());
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| fail(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(fail(e.to_string())),
    }
}

/// Take our hooks and status line out of the settings at `path`.
fn uninstall_claude(path: &Path) -> Result<(), String> {
    // Copilot CLI may be all there is.
    if !path.exists() {
        return Ok(());
    }
    let mut settings = strip(read_settings(path)?);
    let unwrapped = unwrap_statusline(&mut settings);
    write_settings(path, &settings)?;
    if unwrapped {
        let _ = std::fs::remove_file(crate::statusline::wrapped_path());
    }
    Ok(())
}

/// Replace the settings in one step, so nobody finds half a file. The first backup is kept: it
/// has the settings as they were before agentimals.
fn write_settings(path: &Path, v: &Value) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    let target = crate::private::behind_links(path);
    create_parent(&target).map_err(|e| format!("{}: {e}", path.display()))?;
    let old = std::fs::metadata(&target).ok();
    let backup = path.with_extension("json.agentimals-backup");
    if old.is_some() && std::fs::symlink_metadata(&backup).is_err() {
        std::fs::copy(&target, &backup).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n";
    let tmp = target.with_extension(format!("json.agentimals-{}", std::process::id()));
    let replaced = crate::private::create(&tmp, text.as_bytes())
        .and_then(|()| old.map_or(Ok(()), |m| std::fs::set_permissions(&tmp, m.permissions())))
        .and_then(|()| std::fs::rename(&tmp, &target));
    if replaced.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    replaced.map_err(fail)
}

/// Stop agentdot and its autostart and take over its files. Its hooks and status line are ours
/// to replace, see `runs_us`.
fn replace_agentdot() {
    autostart::remove_agentdot();
    if crate::ipc::quit_agentdot() {
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    if let Some(home) = copilot_home() {
        let _ = std::fs::remove_file(home.join("hooks").join("agentdot.json"));
    }
    crate::migrate::run();
}

pub fn install() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let statusline = command(&exe, "statusline");
    let command = command(&exe, "hook");
    // First, so that settings we cannot read stop us before anything has changed.
    let mut settings = strip(read_settings(&settings_path())?);
    replace_agentdot();
    wrap_statusline(&mut settings, &statusline)?;
    let hooks =
        settings.as_object_mut().ok_or("settings.json is not an object")?.entry("hooks").or_insert_with(|| json!({}));
    for event in EVENTS {
        let list = hooks.as_object_mut().ok_or("hooks is not an object")?.entry(*event).or_insert_with(|| json!([]));
        list.as_array_mut()
            .ok_or("hook list is not an array")?
            .push(json!({"hooks": [{"type": "command", "command": command, "timeout": 5}]}));
    }
    if let Some(stop) = hooks.get_mut("Stop").and_then(Value::as_array_mut) {
        stop.push(wait_hook(&exe));
    }
    write_settings(&settings_path(), &settings)?;
    println!("hooks added to {}", settings_path().display());
    install_copilot(&exe)?;
    autostart::install(&exe)
}

pub fn uninstall() -> Result<(), String> {
    uninstall_claude(&settings_path())?;
    uninstall_copilot();
    autostart::uninstall();
    println!("agentimals hooks and autostart removed");
    Ok(())
}

#[cfg(target_os = "linux")]
mod autostart {
    use super::create_parent;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn unit_path(unit: &str) -> PathBuf {
        crate::config::home().join(".config/systemd/user").join(unit)
    }

    /// The program as a word of a unit file, which takes no path with quotes or backslashes in it.
    pub fn exec_word(exe: &Path) -> String {
        format!("\"{}\"", exe.display().to_string().replace('%', "%%"))
    }

    pub fn install(exe: &Path) -> Result<(), String> {
        let unit = format!(
            "[Unit]
Description=agentimals: Claude Code session overlay
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart={} daemon
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
",
            exec_word(exe)
        );
        let path = unit_path("agentimals.service");
        create_parent(&path)?;
        std::fs::write(&path, unit).map_err(|e| e.to_string())?;
        let ok = Command::new("systemctl").args(["--user", "daemon-reload"]).status().is_ok_and(|s| s.success())
            && Command::new("systemctl")
                .args(["--user", "enable", "--now", "agentimals.service"])
                .status()
                .is_ok_and(|s| s.success());
        if !ok {
            return Err("systemctl enable failed".into());
        }
        let _ = Command::new("systemctl").args(["--user", "restart", "agentimals.service"]).status();
        println!("service enabled: {}", path.display());
        Ok(())
    }

    pub fn uninstall() {
        remove("agentimals.service");
    }

    pub fn remove_agentdot() {
        if unit_path("agentdot.service").exists() {
            remove("agentdot.service");
        }
    }

    fn remove(unit: &str) {
        let _ = Command::new("systemctl").args(["--user", "disable", "--now", unit]).status();
        let _ = std::fs::remove_file(unit_path(unit));
        let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
    }
}

#[cfg(target_os = "macos")]
mod autostart {
    use super::create_parent;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const LABEL: &str = "net.local.agentimals";

    fn plist_path(label: &str) -> PathBuf {
        crate::config::home().join(format!("Library/LaunchAgents/{label}.plist"))
    }

    fn domain() -> String {
        format!("gui/{}", unsafe { libc::getuid() })
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    }

    pub fn install(exe: &Path) -> Result<(), String> {
        let log = crate::ipc::runtime_dir().join("agentimals.log");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array><string>{exe}</string><string>daemon</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#,
            exe = escape(&exe.to_string_lossy()),
            log = escape(&log.to_string_lossy()),
        );
        let path = plist_path(LABEL);
        create_parent(&path)?;
        std::fs::write(&path, plist).map_err(|e| e.to_string())?;
        // Replace a loaded older copy.
        let _ = Command::new("launchctl").args(["bootout", &format!("{}/{LABEL}", domain())]).output();
        let ok =
            Command::new("launchctl").args(["bootstrap", &domain()]).arg(&path).status().is_ok_and(|s| s.success());
        if !ok {
            return Err("launchctl bootstrap failed".into());
        }
        println!("launch agent loaded: {}", path.display());
        Ok(())
    }

    pub fn uninstall() {
        remove(LABEL);
    }

    pub fn remove_agentdot() {
        remove("net.local.agentdot");
    }

    fn remove(label: &str) {
        let _ = Command::new("launchctl").args(["bootout", &format!("{}/{label}", domain())]).output();
        let _ = std::fs::remove_file(plist_path(label));
    }
}

#[cfg(windows)]
mod autostart {
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// `agentimalsd.exe` next to `agentimals.exe`: same daemon, but no console window.
    fn daemon_exe(exe: &Path) -> Result<PathBuf, String> {
        let d = exe.with_file_name("agentimalsd.exe");
        if d.exists() { Ok(d) } else { Err(format!("{} not found; copy it next to agentimals.exe", d.display())) }
    }

    fn stop_running() {
        if crate::ipc::send(&crate::ipc::Request::Quit).is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }

    pub fn install(exe: &Path) -> Result<(), String> {
        let daemon = daemon_exe(exe)?;
        let value = wide(&format!("\"{}\"", daemon.display()));
        let err = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide("agentimals").as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                (value.len() * 2) as u32,
            )
        };
        if err != 0 {
            return Err(format!("registry write failed: error {err}"));
        }
        stop_running();
        std::process::Command::new(&daemon)
            .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("start {}: {e}", daemon.display()))?;
        println!("starts at login (HKCU\\{RUN}\\agentimals) and is running now");
        Ok(())
    }

    pub fn uninstall() {
        remove("agentimals");
        stop_running();
    }

    pub fn remove_agentdot() {
        remove("agentdot");
    }

    fn remove(value: &str) {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(value).as_ptr()) };
    }
}

#[cfg(all(test, unix))]
mod tests {
    use serde_json::json;
    use std::path::PathBuf;

    #[test]
    fn agentdot_commands_are_ours() {
        let cmd = |c: &str| json!({ "command": c });
        assert!(super::is_ours_statusline(&cmd("/bin/agentdot statusline")));
        assert!(super::is_ours_statusline(&cmd("/bin/agentimals statusline")));
        assert!(!super::is_ours_statusline(&cmd("bash statusline.sh")));
        let settings = json!({"hooks": {
            "Stop": [{"hooks": [cmd("/bin/agentdot hook")]}, {"hooks": [cmd("other hook")]}],
            "SessionEnd": [{"hooks": [cmd("/bin/agentimals hook")]}],
        }});
        assert_eq!(super::strip(settings), json!({"hooks": {"Stop": [{"hooks": [cmd("other hook")]}]}}));
    }

    #[test]
    fn strip_keeps_other_hooks_in_the_same_entry() {
        let cmd = |c: &str| json!({"type": "command", "command": c});
        let settings = json!({"hooks": {"PreToolUse": [
            {"matcher": "Bash", "hooks": [cmd("/bin/agentimals hook"), cmd("/usr/bin/block-rm")]},
        ]}});
        assert_eq!(
            super::strip(settings),
            json!({"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [cmd("/usr/bin/block-rm")]}]}})
        );
    }

    #[test]
    fn strip_takes_the_walkie_hook_too() {
        let exe = std::path::Path::new("/bin/agentimals");
        let settings = json!({"hooks": {"Stop": [
            {"hooks": [{"type": "command", "command": "/bin/agentimals hook"}]},
            super::wait_hook(exe),
            {"hooks": [{"type": "command", "command": "other hook"}]},
        ]}});
        let left = json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other hook"}]}]}});
        assert!(super::waits(&settings));
        let stripped = super::strip(settings);
        assert!(!super::waits(&stripped));
        assert_eq!(stripped, left);
        let hook = &super::wait_hook(exe)["hooks"][0];
        assert_eq!(
            (hook["asyncRewake"].as_bool(), hook["command"].as_str()),
            (Some(true), Some("/bin/agentimals wait"))
        );
    }

    #[test]
    fn strip_leaves_entries_it_does_not_know_alone() {
        let settings = json!({"hooks": {"Stop": ["text", {"matcher": "x"}, {"hooks": []}], "Other": {"a": 1}}});
        assert_eq!(super::strip(settings.clone()), settings);
    }

    #[test]
    fn only_our_own_binary_is_ours() {
        let ours = |c: &str| super::runs_us(&json!({ "command": c }), "hook");
        assert!(ours("/home/me/.local/bin/agentimals hook"));
        assert!(ours("\"/home/a b/agentimals\" hook"));
        assert!(ours("\"C:/Users/a b/.local/bin/agentimals.exe\" hook"));
        assert!(!ours("/src/agentimals/guard.sh --mode hook"));
        assert!(!ours("/src/agentimals/guard hook"));
        assert!(!ours("bash /src/agentimals hook"));
        assert!(!ours("\"/src/my agentimals/guard\" hook"));
        assert!(!ours("/bin/not-agentimals hook"));
        assert!(!ours("/bin/agentimals hook && /bin/agentimals hook"));
    }

    #[test]
    fn settings_are_where_claude_code_keeps_them() {
        let at = |env: Option<&str>| super::settings_in(env.map(Into::into), std::path::Path::new("/home/me"));
        assert_eq!(at(Some("/etc/claude")), PathBuf::from("/etc/claude/settings.json"));
        assert_eq!(at(Some("")), PathBuf::from("/home/me/.claude/settings.json"));
        assert_eq!(at(None), at(Some("")));
    }

    #[test]
    fn commands_run_from_any_path() {
        let dir = std::env::temp_dir().join(format!("agentimals-quote-{}", std::process::id()));
        for name in ["plain", "a b", "it's", "$HOME", "q\"q", "`id`", "a\\b", "x;y&z(1)", "ü"] {
            let exe = dir.join(name).join("agentimals");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, "#!/bin/sh\necho \"ran $1\"\n").unwrap();
            std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            let out = std::process::Command::new("sh").arg("-c").arg(super::command(&exe, "hook")).output().unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), "ran hook\n", "{name}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn units_start_from_any_path() {
        let word = |p: &str| super::autostart::exec_word(std::path::Path::new(p));
        assert_eq!(word("/home/me/.local/bin/agentimals"), "\"/home/me/.local/bin/agentimals\"");
        assert_eq!(word("/a b/100%/agentimals"), "\"/a b/100%%/agentimals\"");
    }

    #[test]
    fn this_binary_is_ours_whatever_its_name() {
        // The test binary is called agentimals-<hash>.
        let exe = std::env::current_exe().unwrap();
        assert!(super::runs_us(&json!({ "command": super::command(&exe, "hook") }), "hook"));
    }

    /// A fresh folder, and settings.json in it.
    fn settings_file(test: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("agentimals-install-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        (dir, path)
    }

    #[test]
    fn missing_settings_start_empty() {
        let (dir, path) = settings_file("missing");
        assert_eq!(super::read_settings(&path), Ok(json!({})));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unreadable_settings_are_an_error_not_empty() {
        let (dir, path) = settings_file("unreadable");
        let utf16: Vec<u8> = "\u{feff}{\"permissions\": {}}".encode_utf16().flat_map(u16::to_le_bytes).collect();
        std::fs::write(&path, utf16).unwrap();
        assert!(super::read_settings(&path).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_get_their_folder() {
        let (dir, _) = settings_file("folder");
        let path = dir.join(".claude/settings.json");
        super::write_settings(&path, &json!({"n": 1})).unwrap();
        assert_eq!(super::read_settings(&path), Ok(json!({"n": 1})));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn uninstall_without_settings_makes_none() {
        let (dir, path) = settings_file("none");
        assert_eq!(super::uninstall_claude(&path), Ok(()));
        assert_eq!(super::uninstall_claude(&dir.join(".claude/settings.json")), Ok(()));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_first_backup_is_kept() {
        let (dir, path) = settings_file("backup");
        std::fs::write(&path, "original").unwrap();
        super::write_settings(&path, &json!({"n": 1})).unwrap();
        super::write_settings(&path, &json!({"n": 2})).unwrap();
        let backup = std::fs::read_to_string(dir.join("settings.json.agentimals-backup")).unwrap();
        assert_eq!(backup, "original");
        assert_eq!(super::read_settings(&path), Ok(json!({"n": 2})));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_are_replaced_whole() {
        use std::os::unix::fs::MetadataExt;
        let (dir, path) = settings_file("whole");
        std::fs::write(&path, "{}").unwrap();
        // A reader, or a crash, must never find half a file: the old one stays until the new is done.
        let open = std::fs::File::open(&path).unwrap();
        super::write_settings(&path, &json!({"n": 1})).unwrap();
        assert_ne!(open.metadata().unwrap().ino(), std::fs::metadata(&path).unwrap().ino());
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "only settings and backup: {names:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn settings_keep_their_mode() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, path) = settings_file("mode");
        std::fs::write(&path, "{}").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        super::write_settings(&path, &json!({})).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn linked_settings_stay_a_link() {
        let (dir, path) = settings_file("link");
        for start in [Some("{}"), None] {
            let real = dir.join("dotfiles.json");
            let _ = std::fs::remove_file(&path);
            let _ = std::fs::remove_file(&real);
            if let Some(text) = start {
                std::fs::write(&real, text).unwrap();
            }
            std::os::unix::fs::symlink("dotfiles.json", &path).unwrap();
            super::write_settings(&path, &json!({"n": 1})).unwrap();
            assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
            assert_eq!(super::read_settings(&real), Ok(json!({"n": 1})));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copilot_hooks_quote_the_path() {
        let v = super::copilot_hooks(std::path::Path::new("/home/a b/it's/agentimals"));
        assert_eq!(v["version"], 1);
        let e = &v["hooks"]["PreToolUse"][0];
        assert_eq!(e["bash"], r"'/home/a b/it'\''s/agentimals' hook || true");
        assert_eq!(e["powershell"], "try { & '/home/a b/it''s/agentimals' hook } catch {}; exit 0");
        assert!(v["hooks"].get("PermissionRequest").is_none());
    }

    #[test]
    #[cfg(unix)]
    fn copilot_goes_on_without_the_binary() {
        // Copilot denies every tool call whose PreToolUse hook fails.
        let v = super::copilot_hooks(std::path::Path::new("/nonexistent/agentimals"));
        let line = v["hooks"]["PreToolUse"][0]["bash"].as_str().unwrap();
        let out = std::process::Command::new("sh").args(["-c", line]).output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
}
