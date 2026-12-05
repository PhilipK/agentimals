//! Jump to the terminal that runs a session. First the session's tab gets selected inside its
//! terminal where that is possible (tmux pane, kitty tab via remote control, iTerm2 tab via
//! AppleScript); then the platform raises the window that belongs to the nearest ancestor process
//! (KWin script on Linux, NSRunningApplication on macOS, SetForegroundWindow on Windows).

use crate::session::Origin;

/// Runs in a background thread so the overlay never stalls.
pub fn focus(origin: Origin) {
    std::thread::spawn(move || {
        let target = select_tab(&origin);
        if let Err(e) = imp::activate(&target) {
            eprintln!("agentimals: focus failed: {e}");
        }
    });
}

/// Bring the window of a process we started, such as the settings window, to the front. A fresh
/// process may not have its window yet, so retry for a moment.
pub fn raise_process(pid: u32) {
    std::thread::spawn(move || {
        let origin = Origin { ancestors: vec![pid], ..Origin::default() };
        for _ in 0..10 {
            if imp::activate(&origin).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
}

#[cfg(windows)]
fn select_tab(origin: &Origin) -> Origin {
    origin.clone()
}

/// Select the session's pane or tab inside its terminal. Returns the origin to raise the window
/// for: inside tmux that is the terminal of the attached tmux client, not the session's own
/// process chain, which ends at the tmux server.
#[cfg(unix)]
fn select_tab(origin: &Origin) -> Origin {
    if let Some(client) = tmux::focus(origin) {
        let chain = crate::proc::chain_from(client.pid, 24);
        // The kitty window's own process is the chain member right below kitty. The pane's
        // KITTY_LISTEN_ON comes from whoever started the tmux server, so first try the socket
        // the guide's `listen_on` gives this kitty.
        if let Some(i) = chain.iter().position(|(_, n)| n == "kitty")
            && i > 0
        {
            let derived = std::env::var("XDG_RUNTIME_DIR").ok().map(|d| format!("unix:{d}/kitty-{}", chain[i].0));
            let matcher = format!("pid:{}", chain[i - 1].0);
            for to in derived.iter().chain(&origin.kitty_listen_on) {
                if kitty_focus(to, &matcher) {
                    break;
                }
            }
        }
        if chain.iter().any(|(_, n)| is_iterm(n)) {
            iterm_focus("tty", &client.tty);
        }
        return Origin {
            ancestors: chain.into_iter().map(|(p, _)| p).collect(),
            kitty_window_id: None,
            iterm_session_id: None,
            ..origin.clone()
        };
    }
    if let (Some(to), Some(id)) = (&origin.kitty_listen_on, &origin.kitty_window_id) {
        kitty_focus(to, &format!("id:{id}"));
    }
    if let Some(uuid) = origin.iterm_session_id.as_deref().and_then(iterm_uuid) {
        iterm_focus("id", uuid);
    }
    origin.clone()
}

#[cfg(unix)]
fn quiet(cmd: &mut std::process::Command) -> bool {
    use std::process::Stdio;
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Candidates for a CLI tool. launchd starts the daemon with a bare PATH, so on macOS also try
/// the usual install locations.
#[cfg(unix)]
pub(crate) fn bins(name: &str) -> Vec<String> {
    let mut out = vec![name.to_string()];
    if cfg!(target_os = "macos") {
        out.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(|d| format!("{d}/{name}")));
        if name == "kitty" {
            out.push("/Applications/kitty.app/Contents/MacOS/kitty".into());
        }
    }
    out
}

#[cfg(unix)]
fn kitty_focus(to: &str, matcher: &str) -> bool {
    bins("kitty").into_iter().any(|bin| {
        let mut cmd = std::process::Command::new(bin);
        cmd.args(["@", "--to", to, "focus-window", "--match", matcher]);
        quiet(&mut cmd)
    })
}

#[cfg(unix)]
fn is_iterm(process: &str) -> bool {
    process == "iTerm2" || process == "iTerm"
}

/// The session uuid in `ITERM_SESSION_ID` (`w0t1p0:<uuid>`).
#[cfg(unix)]
fn iterm_uuid(id: &str) -> Option<&str> {
    id.split_once(':').map(|(_, u)| u).filter(|u| !u.is_empty())
}

/// Selects the iTerm2 session whose `unique id` (mode "id") or `tty` (mode "tty") is `want`, along
/// with its tab and window. The values go in as arguments, never into the script text.
#[cfg(unix)]
const ITERM_SELECT: &str = r#"on run argv
	set mode to item 1 of argv
	set want to item 2 of argv
	if application id "com.googlecode.iterm2" is not running then return
	tell application id "com.googlecode.iterm2"
		repeat with w in windows
			repeat with t in tabs of w
				repeat with s in sessions of t
					if mode is "tty" then
						set got to tty of s
					else
						set got to unique id of s
					end if
					if got is want then
						select w
						select t
						select s
						return
					end if
				end repeat
			end repeat
		end repeat
	end tell
end run"#;

#[cfg(unix)]
fn iterm_focus(mode: &str, want: &str) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let mut cmd = std::process::Command::new("osascript");
    cmd.args(["-e", ITERM_SELECT, mode, want]);
    if !quiet(&mut cmd) {
        eprintln!("agentimals: could not select the iTerm2 session");
    }
}

/// tmux: select the session's window and pane, switching a client to it when none shows it.
#[cfg(unix)]
mod tmux {
    use crate::session::Origin;
    use std::process::{Command, Stdio};

    /// A terminal attached to the tmux server.
    #[derive(Debug, PartialEq)]
    pub struct Client {
        pub pid: u32,
        pub tty: String,
    }

    fn run(socket: &str, args: &[&str]) -> Option<String> {
        for bin in super::bins("tmux") {
            let out =
                Command::new(bin).arg("-S").arg(socket).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output();
            match out {
                Ok(o) if o.status.success() => return Some(String::from_utf8_lossy(&o.stdout).into_owned()),
                Ok(_) => return None,
                Err(_) => continue,
            }
        }
        None
    }

    /// The socket path in `TMUX` (`<socket>,<server pid>,<session>`); the path may hold commas.
    pub fn socket(tmux: &str) -> Option<&str> {
        let mut it = tmux.rsplitn(3, ',');
        let (_, _, socket) = (it.next()?, it.next()?, it.next()?);
        (!socket.is_empty()).then_some(socket)
    }

    /// From `list-clients` lines (`pid tty session activity`), the most recently used client on
    /// `session`, else the most recently used one anywhere. True when it shows another session.
    pub fn pick(clients: &str, session: &str) -> Option<(Client, bool)> {
        let parsed: Vec<(u32, &str, &str, u64)> = clients
            .lines()
            .filter_map(|l| {
                let mut f = l.split_whitespace();
                let pid = f.next()?.parse().ok()?;
                let tty = f.next()?;
                let sess = f.next()?;
                let activity = f.next().and_then(|a| a.parse().ok()).unwrap_or(0);
                Some((pid, tty, sess, activity))
            })
            .collect();
        let newest = |on: bool| parsed.iter().filter(|c| !on || c.2 == session).max_by_key(|c| c.3);
        let (c, switch) = match newest(true) {
            Some(c) => (c, false),
            None => (newest(false)?, true),
        };
        Some((Client { pid: c.0, tty: c.1.to_string() }, switch))
    }

    pub fn focus(origin: &Origin) -> Option<Client> {
        let (Some(tmux), Some(pane)) = (&origin.tmux, &origin.tmux_pane) else { return None };
        let socket = socket(tmux)?;
        let session = run(socket, &["display-message", "-p", "-t", pane, "#{session_id}"])?;
        let session = session.trim();
        let clients =
            run(socket, &["list-clients", "-F", "#{client_pid} #{client_tty} #{session_id} #{client_activity}"])?;
        let picked = pick(&clients, session);
        if let Some((c, true)) = &picked {
            run(socket, &["switch-client", "-c", &c.tty, "-t", session]);
        }
        run(socket, &["select-window", "-t", pane]);
        run(socket, &["select-pane", "-t", pane]);
        picked.map(|(c, _)| c)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn socket_from_env() {
            assert_eq!(socket("/tmp/tmux-1000/default,1234,0"), Some("/tmp/tmux-1000/default"));
            assert_eq!(socket("/tmp/a,b/default,1234,0"), Some("/tmp/a,b/default"));
            assert_eq!(socket("garbage"), None);
        }

        #[test]
        fn picks_newest_client_on_session() {
            let list = "100 /dev/pts/1 $0 50\n200 /dev/pts/2 $1 90\n300 /dev/pts/3 $0 70\n";
            assert_eq!(pick(list, "$0"), Some((Client { pid: 300, tty: "/dev/pts/3".into() }, false)));
        }

        #[test]
        fn switches_newest_client_when_none_shows_session() {
            let list = "100 /dev/pts/1 $0 50\n200 /dev/pts/2 $1 90\n";
            assert_eq!(pick(list, "$5"), Some((Client { pid: 200, tty: "/dev/pts/2".into() }, true)));
            assert_eq!(pick("", "$5"), None);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn quick_jumps_do_not_share_a_script() {
        assert_ne!(super::imp::script_name(), super::imp::script_name());
    }

    #[test]
    fn iterm_uuid_from_env() {
        assert_eq!(super::iterm_uuid("w0t1p0:9C0D-AB"), Some("9C0D-AB"));
        assert_eq!(super::iterm_uuid("w0t1p0:"), None);
        assert_eq!(super::iterm_uuid("nocolon"), None);
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use crate::session::Origin;
    use std::process::{Command, Stdio};

    /// What to call the next script: jumps in quick succession each have their own.
    pub fn script_name() -> String {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        format!("agentimals-focus-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub fn activate(origin: &Origin) -> Result<(), String> {
        let pids = &origin.ancestors;
        if pids.is_empty() {
            return Err("no pids".into());
        }
        let list = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        // Prefer the nearest ancestor that owns a window (the terminal), regardless of list order.
        let script = format!(
            r#"const pids = [{list}];
let best = null, rank = 1e9;
for (const w of workspace.windowList()) {{
  if (!w.normalWindow) continue;
  const i = pids.indexOf(w.pid);
  if (i >= 0 && i < rank) {{ best = w; rank = i; }}
}}
if (best) {{
  if (best.minimized) best.minimized = false;
  if (best.desktops && best.desktops.length && !best.onAllDesktops) workspace.currentDesktop = best.desktops[0];
  workspace.activeWindow = best;
}}
"#
        );
        let name = script_name();
        // KWin runs what is in there, so it must not be where others can write.
        let path = crate::ipc::runtime_dir().join(format!("{name}.js"));
        crate::private::replace(&path, script.as_bytes()).map_err(|e| e.to_string())?;
        let done = run(&path.to_string_lossy(), &name);
        let _ = std::fs::remove_file(&path);
        done
    }

    /// Have KWin run the script at `path` as `name`.
    fn run(path: &str, name: &str) -> Result<(), String> {
        let qdbus = |args: &[&str]| {
            Command::new("qdbus6")
                .args(["org.kde.KWin"])
                .args(args)
                .stderr(Stdio::null())
                .output()
                .map_err(|e| e.to_string())
        };
        // A stale script under the same name would block loading.
        let _ = qdbus(&["/Scripting", "org.kde.kwin.Scripting.unloadScript", name]);
        let out = qdbus(&["/Scripting", "org.kde.kwin.Scripting.loadScript", path, name])?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if id.is_empty() || id.starts_with('-') {
            return Err(format!("loadScript returned {id:?}"));
        }
        qdbus(&[&format!("/Scripting/Script{id}"), "org.kde.kwin.Script.run"])?;
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = qdbus(&["/Scripting", "org.kde.kwin.Scripting.unloadScript", name]);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use crate::session::Origin;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;

    /// NSApplicationActivateAllWindows | NSApplicationActivateIgnoringOtherApps.
    const ACTIVATE: usize = 1 | 2;

    const ITERM_BUNDLE_ID: &str = "com.googlecode.iterm2";

    /// Activate the app (terminal, editor) that owns the nearest ancestor process. Picks the
    /// app, not the exact window or tab; `select_tab` covers those where it can.
    pub fn activate(origin: &Origin) -> Result<(), String> {
        autoreleasepool(|_| {
            let app = origin.ancestors.iter().find_map(|&pid| app_by_pid(pid));
            // Only a fallback: an app started from an iTerm2 shell, such as an editor, hands
            // ITERM_SESSION_ID on to the sessions in its own terminal.
            let app = app.or_else(|| origin.iterm_session_id.as_ref().and_then(|_| app_by_bundle_id(ITERM_BUNDLE_ID)));
            let app = app.ok_or("no ancestor is an app")?;
            raise(&app)
        })
    }

    fn app_by_pid(pid: u32) -> Option<Retained<AnyObject>> {
        unsafe { msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid as i32] }
    }

    fn app_by_bundle_id(id: &str) -> Option<Retained<AnyObject>> {
        let id = NSString::from_str(id);
        unsafe {
            let apps: Retained<AnyObject> =
                msg_send![class!(NSRunningApplication), runningApplicationsWithBundleIdentifier: &*id];
            msg_send![&*apps, firstObject]
        }
    }

    fn raise(app: &AnyObject) -> Result<(), String> {
        let ok: bool = unsafe { msg_send![app, activateWithOptions: ACTIVATE] };
        std::thread::sleep(std::time::Duration::from_millis(150));
        let active: bool = unsafe { msg_send![app, isActive] };
        if !active {
            // macOS 14+ may refuse activation from a background app; LaunchServices doesn't.
            let url: Option<Retained<AnyObject>> = unsafe { msg_send![app, bundleURL] };
            let path: Option<Retained<AnyObject>> = url.and_then(|u| unsafe { msg_send![&*u, path] });
            if let Some(path) = path {
                let c: *const std::ffi::c_char = unsafe { msg_send![&*path, UTF8String] };
                let path = unsafe { std::ffi::CStr::from_ptr(c) }.to_string_lossy().into_owned();
                let _ = std::process::Command::new("open").args(["-a", &path]).status();
            }
        }
        if ok || active {
            return Ok(());
        }
        let pid: i32 = unsafe { msg_send![app, processIdentifier] };
        Err(format!("could not activate pid {pid}"))
    }
}

#[cfg(windows)]
mod imp {
    use crate::session::Origin;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GA_ROOTOWNER, GW_OWNER, GetAncestor, GetForegroundWindow, GetWindow,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    struct Search<'a> {
        pids: &'a [u32],
        best: Option<(usize, HWND)>,
    }

    unsafe extern "system" fn each(hwnd: HWND, lp: LPARAM) -> i32 {
        let s = unsafe { &mut *(lp as *mut Search) };
        unsafe {
            if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
                return 1;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if let Some(i) = s.pids.iter().position(|&p| p == pid)
                && s.best.is_none_or(|(r, _)| i < r)
            {
                s.best = Some((i, hwnd));
            }
        }
        1
    }

    /// The window that owns `h`, all the way up; `h` itself when nothing owns it.
    fn root_owner(h: HWND) -> HWND {
        let root = unsafe { GetAncestor(h, GA_ROOTOWNER) };
        if root.is_null() { h } else { root }
    }

    /// Raise the top level window of the nearest ancestor (Windows Terminal, VS Code, ...),
    /// falling back to the console window the hook saw. Picks the window, not the tab.
    pub fn activate(origin: &Origin) -> Result<(), String> {
        let mut s = Search { pids: &origin.ancestors, best: None };
        unsafe { EnumWindows(Some(each), &mut s as *mut Search as LPARAM) };
        let hwnd = s
            .best
            .map(|(_, h)| h)
            // Under Windows Terminal the console window is a hidden pseudo console window owned by
            // the terminal's own window; that one is what comes to the front.
            .or_else(|| origin.console_window.map(|h| root_owner(h as usize as HWND)))
            .ok_or("no window for session")?;
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            // Borrow the foreground thread's input state, which lifts the focus stealing guard.
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            let me = GetCurrentThreadId();
            let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, 1) != 0;
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            if attached {
                AttachThreadInput(me, fg_thread, 0);
            }
        }
        Ok(())
    }
}
