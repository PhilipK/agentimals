//! Local socket protocol between `agentimals hook` / `agentimals status` and the daemon: a unix socket
//! on Linux and macOS, a named pipe on Windows. One JSON line per request.

use crate::agents::{self, HookMsg};
use crate::clock::now_ms;
use crate::session::{Agent, Origin};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Request {
    Hook(Box<HookMsg>),
    Status,
    /// Expand or collapse the panel (for a global shortcut).
    Toggle,
    /// Focus the session that most needs the user.
    Jump,
    /// What to read aloud when the turn of `session` ends, in place of its answer: the answer
    /// written to be heard, from `agentimals say`.
    Say {
        session: String,
        text: String,
    },
    /// Play the first answer read aloud and not heard yet, or stop the one playing (for a global
    /// shortcut).
    Listen,
    /// Toggle auto hide mode (for a global shortcut).
    AutoHide,
    /// Mute or unmute all sounds (for a global shortcut).
    Mute,
    /// Plan usage from `agentimals statusline`.
    Limits {
        #[serde(default)]
        session: String,
        #[serde(flatten)]
        update: crate::limits::Update,
    },
    /// Context window use of a session, in percent, from `agentimals statusline`.
    Context {
        session: String,
        used: u8,
    },
    /// Read config.json and the runtime auto hide and mute choices again (from the settings window).
    Reload,
    /// A message for a session, from the message box the daemon opened for it with `key`. The
    /// daemon keeps it for the session's Stop hook and replies with a `SendReply`.
    Send {
        session: String,
        text: String,
        key: String,
    },
    /// From a finished turn's background Stop hook (`agentimals wait`): wait for a spoken reply to
    /// `session`. The daemon answers with the reply as a JSON string, or null when there is none.
    Wait {
        session: String,
    },
    /// Start talking to a session, or stop and send what was said (for a global shortcut).
    Talk,
    /// A walkie talkie button on a game controller went down or up.
    Pad {
        button: crate::gamepad::Pad,
        down: bool,
    },
    /// A tap on a Bluetooth headset that is for an agent.
    Headset {
        tap: crate::headset::Tap,
    },
    /// Stop the daemon.
    Quit,
}

/// Per user directory for the socket and the state file. Never one that other users can write to,
/// such as /tmp: they could put a socket of their own there and be handed every prompt.
pub fn runtime_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        let home = crate::config::home();
        let dir = pick_runtime_dir(
            std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
            PathBuf::from(format!("/run/user/{}", unsafe { libc::geteuid() })),
            &home,
        );
        if dir == home.join(CACHE) {
            let _ = crate::private::create_dir(&dir);
        }
        dir
    }
    // launchd agents and terminals can see different TMPDIRs, so use a fixed path.
    #[cfg(target_os = "macos")]
    {
        let dir = crate::config::home().join("Library/Caches/agentimals");
        let _ = crate::private::create_dir(&dir);
        dir
    }
    #[cfg(windows)]
    {
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(|d| PathBuf::from(d).join("agentimals"))
            .unwrap_or_else(std::env::temp_dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }
}

#[cfg(target_os = "linux")]
const CACHE: &str = ".cache/agentimals";

/// `env` is `$XDG_RUNTIME_DIR`. Shells without it (su, cron) still find the daemon in `run_user`,
/// where it normally is. Without either it is a folder of our own in the home folder.
#[cfg(target_os = "linux")]
fn pick_runtime_dir(env: Option<PathBuf>, run_user: PathBuf, home: &std::path::Path) -> PathBuf {
    let private = env.into_iter().chain([run_user.clone()]).find(|d| crate::private::is_dir(d));
    match private {
        Some(dir) => dir,
        None if home.is_absolute() => home.join(CACHE),
        // Nowhere to go: only root can make this one.
        None => run_user,
    }
}

/// Longest hook payload read.
const PAYLOAD_MAX: u64 = 128 * 1024 * 1024;

/// Longest list kept of a hook payload, and of one's task list, which is counted.
const LIST_MAX: usize = 8;
const TODOS_MAX: usize = 200;

/// What the daemon reads of a tool's output: the ids of the subagent or task it made.
fn trim_response(v: &Value) -> Option<Value> {
    let mut out = serde_json::Map::new();
    if let Some(id) = v.get("agentId") {
        out.insert("agentId".into(), id.clone());
    }
    if let Some(Value::Object(task)) = v.get("task") {
        let kept = task.iter().filter(|(k, _)| ["id", "subject"].contains(&k.as_str()));
        out.insert("task".into(), Value::Object(kept.map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

/// Shrink a hook payload: drop tool output, cap long strings. Keeps socket traffic tiny.
fn trim(v: &mut Value, depth: usize) {
    match v {
        Value::String(s) if s.len() > 400 => {
            let mut cut = 400;
            while !s.is_char_boundary(cut) {
                cut -= 1;
            }
            s.truncate(cut);
        }
        Value::Object(m) => {
            if let Some(kept) = m.remove("tool_response").as_ref().and_then(trim_response) {
                m.insert("tool_response".into(), kept);
            }
            for (key, x) in m.iter_mut() {
                if let Value::Array(a) = x {
                    a.truncate(if key == "todos" { TODOS_MAX } else { LIST_MAX });
                }
                if depth > 3 {
                    *x = Value::Null;
                } else {
                    trim(x, depth + 1);
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                if let Value::Array(inner) = x {
                    inner.truncate(LIST_MAX);
                }
                trim(x, depth + 1);
            }
        }
        _ => {}
    }
}

fn origin() -> Origin {
    let chain = crate::proc::ancestors(24);
    // The nearest agent CLI in the chain owns this session.
    let agent = chain.iter().find_map(|(p, n)| agents::by_process(n).map(|a| (*p, a)));
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    Origin {
        kitty_window_id: env("KITTY_WINDOW_ID"),
        kitty_listen_on: env("KITTY_LISTEN_ON"),
        ancestors: chain.into_iter().map(|(p, _)| p).collect(),
        agent_pid: agent.map(|(p, _)| p),
        agent: agent.map(|(_, a)| a).unwrap_or_default(),
        console_window: console_window(),
        iterm_session_id: env("ITERM_SESSION_ID"),
        tmux: env("TMUX"),
        tmux_pane: env("TMUX_PANE"),
    }
}

#[cfg(windows)]
fn console_window() -> Option<u64> {
    let h = unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() };
    (!h.is_null()).then_some(h as usize as u64)
}

#[cfg(not(windows))]
fn console_window() -> Option<u64> {
    None
}

/// Let the daemon take the foreground: on Windows only a process that just got input may.
pub fn allow_foreground() {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(
            windows_sys::Win32::UI::WindowsAndMessaging::ASFW_ANY,
        );
    }
}

/// `agentimals hook`: forward the hook JSON on stdin to the daemon. Never fails loudly:
/// a missing daemon must not disturb the agent.
pub fn run_hook() {
    let Some(mut payload) = read_payload(std::io::stdin()) else { return };
    trim(&mut payload, 0);
    let origin = origin();
    if origin.agent == Agent::Copilot
        && let Some(home) = crate::install::copilot_home()
    {
        agents::add_copilot_transcript(&mut payload, &home);
    }
    // At the end of a Claude Code turn, messages the user queued for this session go in as the
    // reason not to stop yet: Claude reads them and carries on. A spoken reply to a working session
    // waits there too.
    let takes_messages = ends_turn(&payload)
        && origin.agent == Agent::Claude
        && crate::config::try_load().is_ok_and(|c| c.messages || c.walkie);
    let Ok(conn) = send(&Request::Hook(Box::new(HookMsg { origin, payload, ts: now_ms(), takes_messages }))) else {
        return;
    };
    if takes_messages && let Some(out) = read_messages(conn).and_then(|msgs| stop_reply(&msgs)) {
        println!("{out}");
    }
}

/// A hook payload. What tools return can be large, such as a PDF Claude reads.
pub(crate) fn read_payload(from: impl Read) -> Option<Value> {
    let mut input = String::new();
    let _ = from.take(PAYLOAD_MAX).read_to_string(&mut input);
    serde_json::from_str(&input).ok()
}

/// Whether a hook event is the end of a session's own turn, not of a subagent's.
pub fn ends_turn(payload: &Value) -> bool {
    payload.get("hook_event_name").and_then(Value::as_str) == Some("Stop") && payload.get("agent_id").is_none()
}

/// The messages the daemon answers a Stop hook with, waiting at most two seconds so a stuck
/// daemon never holds up the agent.
fn read_messages(conn: Conn) -> Option<Vec<String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let got = BufReader::new(conn).read_line(&mut line).ok().and_then(|_| serde_json::from_str(&line).ok());
        let _ = tx.send(got);
    });
    rx.recv_timeout(std::time::Duration::from_secs(2)).ok().flatten()
}

/// The spoken reply the daemon answers a waiting hook with, however long that takes; none when
/// it lets the hook go without one, or goes away.
pub fn wait_reply(conn: Conn) -> Option<String> {
    #[cfg(unix)]
    conn.set_read_timeout(None).ok()?;
    let mut line = String::new();
    BufReader::new(conn).read_line(&mut line).ok()?;
    serde_json::from_str::<Option<String>>(&line).ok().flatten()
}

/// The Stop hook output that keeps Claude going with the user's queued messages, if any.
pub fn stop_reply(msgs: &[String]) -> Option<String> {
    let reason = match msgs {
        [] => return None,
        [one] => format!("The user sent you a message while you worked: {one}"),
        many => {
            let list: Vec<String> = many.iter().map(|m| format!("- {m}")).collect();
            format!("The user sent you messages while you worked:\n{}", list.join("\n"))
        }
    };
    Some(serde_json::json!({ "decision": "block", "reason": reason }).to_string())
}

/// Send a request to the daemon, returning the connected stream for a reply.
pub fn send(req: &Request) -> Result<Conn, String> {
    let stream = imp::connect().map_err(|e| format!("daemon not running: {e}"))?;
    send_on(stream, req)
}

/// Stop a running agentdot daemon. Returns false when there is none.
pub fn quit_agentdot() -> bool {
    imp::connect_agentdot().is_ok_and(|stream| send_on(stream, &Request::Quit).is_ok())
}

fn send_on(mut stream: Conn, req: &Request) -> Result<Conn, String> {
    let mut line = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    line.push(b'\n');
    stream.write_all(&line).map_err(|e| e.to_string())?;
    Ok(stream)
}

/// `agentimals status`: print the daemon's session table.
pub fn run_status() -> Result<(), String> {
    let stream = send(&Request::Status)?;
    let mut out = String::new();
    BufReader::new(stream).read_line(&mut out).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&out).map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?);
    Ok(())
}

/// Write a short reply now, and tell whether the other end took it: one that went away does not.
pub fn answer(mut conn: Conn, mut bytes: Vec<u8>) -> bool {
    bytes.push(b'\n');
    let ok = conn.write_all(&bytes).is_ok();
    imp::flush(&conn);
    ok
}

/// Write a reply off the UI thread, so a slow client never stalls drawing.
pub fn reply(mut conn: Conn, mut bytes: Vec<u8>) {
    bytes.push(b'\n');
    std::thread::spawn(move || {
        let _ = conn.write_all(&bytes);
        imp::flush(&conn);
    });
}

pub type Deliver = Arc<dyn Fn(Request, Conn) + Send + Sync>;

/// Bind the socket (refusing to run twice), then hand every request to `deliver` from
/// background threads.
pub fn serve(deliver: Deliver) -> Result<(), String> {
    let listener = imp::listen()?;
    std::thread::spawn(move || {
        imp::accept_loop(listener, move |conn| {
            let deliver = deliver.clone();
            std::thread::spawn(move || {
                let Ok(line) = imp::read_request(&conn) else { return };
                if let Ok(req) = serde_json::from_slice::<Request>(&line) {
                    deliver(req, conn);
                }
            });
        })
    });
    Ok(())
}

/// How long a client has to send its request, and how long that may be.
const REQUEST_TIME: std::time::Duration = std::time::Duration::from_secs(2);
const REQUEST_MAX: usize = 4 * 1024 * 1024;

/// A request line from `read`, which waits a limited time itself. An error when the whole line takes
/// too long or never ends.
fn read_line(
    mut read: impl FnMut(&mut [u8]) -> std::io::Result<usize>,
    time: std::time::Duration,
    max: usize,
) -> std::io::Result<Vec<u8>> {
    let start = std::time::Instant::now();
    let mut line = Vec::new();
    let mut buf = [0; 8192];
    while line.len() <= max && start.elapsed() < time {
        let n = read(&mut buf)?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        if let Some(end) = buf[..n].iter().position(|&b| b == b'\n') {
            line.extend_from_slice(&buf[..end]);
            return Ok(line);
        }
        line.extend_from_slice(&buf[..n]);
    }
    Err(std::io::ErrorKind::TimedOut.into())
}

#[cfg(unix)]
pub type Conn = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub type Conn = std::fs::File;

#[cfg(unix)]
mod imp {
    use super::Conn;
    use std::io::{ErrorKind, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    fn socket_path() -> PathBuf {
        super::runtime_dir().join("agentimals.sock")
    }

    pub fn connect() -> std::io::Result<Conn> {
        open(&socket_path())
    }

    pub fn connect_agentdot() -> std::io::Result<Conn> {
        open(&crate::migrate::old_runtime_dir().join("agentdot.sock"))
    }

    /// The user at the other end, according to the kernel.
    #[cfg(target_os = "linux")]
    pub fn peer_uid(conn: &Conn) -> std::io::Result<u32> {
        let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        let r = unsafe {
            libc::getsockopt(conn.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut cred).cast(), &mut len)
        };
        if r == 0 { Ok(cred.uid) } else { Err(std::io::Error::last_os_error()) }
    }

    #[cfg(target_os = "macos")]
    pub fn peer_uid(conn: &Conn) -> std::io::Result<u32> {
        let (mut uid, mut gid) = (0, 0);
        let r = unsafe { libc::getpeereid(conn.as_raw_fd(), &mut uid, &mut gid) };
        if r == 0 { Ok(uid) } else { Err(std::io::Error::last_os_error()) }
    }

    pub fn same_user(uid: u32) -> bool {
        uid == unsafe { libc::geteuid() }
    }

    /// Whether the other end is this user. Anyone else gets nothing, and is not listened to.
    pub fn is_ours(conn: &Conn) -> bool {
        peer_uid(conn).is_ok_and(same_user)
    }

    fn open(path: &Path) -> std::io::Result<Conn> {
        let s = UnixStream::connect(path)?;
        if !is_ours(&s) {
            return Err(std::io::Error::new(ErrorKind::PermissionDenied, "the socket is another user's"));
        }
        s.set_read_timeout(Some(Duration::from_secs(2))).ok();
        s.set_write_timeout(Some(Duration::from_millis(500))).ok();
        Ok(s)
    }

    pub fn read_request(conn: &Conn) -> std::io::Result<Vec<u8>> {
        super::read_line(|buf| (&*conn).read(buf), super::REQUEST_TIME, super::REQUEST_MAX)
    }

    pub fn flush(_: &Conn) {}

    pub fn listen() -> Result<UnixListener, String> {
        let path = socket_path();
        if UnixStream::connect(&path).is_ok() {
            return Err("agentimals is already running".into());
        }
        let _ = std::fs::remove_file(&path);
        UnixListener::bind(&path).map_err(|e| format!("bind {}: {e}", path.display()))
    }

    pub fn accept_loop(listener: UnixListener, mut each: impl FnMut(Conn)) {
        for stream in listener.incoming().flatten().filter(is_ours) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            each(stream);
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::Conn;
    use std::io::{Error, ErrorKind, Read};
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE, LocalFree,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_KERNEL_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn pipe_name(app: &str) -> String {
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!(r"\\.\pipe\{app}-{user}")
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    fn sid_text(sid: PSID) -> std::io::Result<String> {
        let mut text = std::ptr::null_mut();
        unsafe {
            if ConvertSidToStringSidW(sid, &mut text) == 0 {
                return Err(Error::last_os_error());
            }
            let len = (0..).take_while(|&i| *text.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
            LocalFree(text.cast());
            Ok(out)
        }
    }

    /// The user this process runs as.
    fn our_sid() -> std::io::Result<String> {
        // A TOKEN_USER and the longest SID, with the alignment of the former.
        let mut buf = [0u64; 32];
        let mut len = 0;
        unsafe {
            let mut token = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(Error::last_os_error());
            }
            let size = std::mem::size_of_val(&buf) as u32;
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut len);
            let err = Error::last_os_error();
            CloseHandle(token);
            if ok == 0 {
                return Err(err);
            }
            sid_text((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
        }
    }

    /// The user a pipe belongs to. Nobody can make one that belongs to someone else.
    fn owner(conn: &Conn) -> std::io::Result<String> {
        let mut sid: PSID = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        unsafe {
            let err = GetSecurityInfo(
                conn.as_raw_handle() as HANDLE,
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut sid,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            );
            if err != 0 {
                return Err(Error::from_raw_os_error(err as i32));
            }
            let text = sid_text(sid);
            LocalFree(sd);
            text
        }
    }

    pub fn connect() -> std::io::Result<Conn> {
        connect_to(&pipe_name("agentimals"))
    }

    /// Only to a pipe of this user's: any program can make one by that name first.
    fn connect_to(name: &str) -> std::io::Result<Conn> {
        let conn = open(name)?;
        if owner(&conn)? != our_sid()? {
            return Err(Error::new(ErrorKind::PermissionDenied, "the pipe is another user's"));
        }
        Ok(conn)
    }

    /// It is only ever told to quit, which may be anyone's to hear.
    pub fn connect_agentdot() -> std::io::Result<Conn> {
        open(&pipe_name("agentdot"))
    }

    fn open(name: &str) -> std::io::Result<Conn> {
        let mut tries = 0;
        loop {
            // The server may learn who we are, but not act as us.
            let mut how = std::fs::OpenOptions::new();
            how.read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION);
            match how.open(name) {
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && tries < 5 => {
                    tries += 1;
                    unsafe { WaitNamedPipeW(wide(name).as_ptr(), 200) };
                }
                r => return r,
            }
        }
    }

    /// Pipes have no read timeout, so look before reading: a client that sends nothing must not
    /// hold a thread forever.
    pub fn read_request(conn: &Conn) -> std::io::Result<Vec<u8>> {
        let start = std::time::Instant::now();
        let read = |buf: &mut [u8]| loop {
            let mut waiting = 0;
            let h = conn.as_raw_handle() as HANDLE;
            let peeked = unsafe {
                PeekNamedPipe(h, std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut waiting, std::ptr::null_mut())
            };
            // A client that hung up no longer blocks: take what it left.
            if waiting > 0 || peeked == 0 {
                return (&*conn).read(buf);
            }
            if start.elapsed() >= super::REQUEST_TIME {
                return Err(ErrorKind::TimedOut.into());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        super::read_line(read, super::REQUEST_TIME, super::REQUEST_MAX)
    }

    /// Wait until the client has read the reply; closing earlier can drop it.
    pub fn flush(conn: &Conn) {
        let _ = conn.sync_all();
    }

    pub struct Listener {
        name: Vec<u16>,
        /// Who may use the pipe. Kept for as long as the daemon runs.
        access: PSECURITY_DESCRIPTOR,
        first: Option<HANDLE>,
    }

    // The pending pipe handle and the access list move to the accept thread once.
    unsafe impl Send for Listener {}

    /// Owned by this user, and for nobody else.
    fn only_us() -> std::io::Result<PSECURITY_DESCRIPTOR> {
        let sid = our_sid()?;
        let text = wide(&format!("O:{sid}D:P(A;;GA;;;{sid})"));
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 { Err(Error::last_os_error()) } else { Ok(sd) }
    }

    fn instance(name: &[u16], access: PSECURITY_DESCRIPTOR, first: bool) -> Result<HANDLE, u32> {
        let flags = PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let security = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: access,
            bInheritHandle: 0,
        };
        let h = unsafe {
            CreateNamedPipeW(name.as_ptr(), flags, mode, PIPE_UNLIMITED_INSTANCES, 65536, 65536, 0, &security)
        };
        if h == INVALID_HANDLE_VALUE { Err(unsafe { GetLastError() }) } else { Ok(h) }
    }

    pub fn listen() -> Result<Listener, String> {
        listen_on(&pipe_name("agentimals"))
    }

    fn listen_on(name: &str) -> Result<Listener, String> {
        let access = only_us().map_err(|e| format!("pipe access: {e}"))?;
        let name = wide(name);
        match instance(&name, access, true) {
            Ok(h) => Ok(Listener { name, access, first: Some(h) }),
            Err(ERROR_ACCESS_DENIED) => Err("agentimals is already running".into()),
            Err(e) => Err(format!("create pipe: error {e}")),
        }
    }

    pub fn accept_loop(mut l: Listener, mut each: impl FnMut(Conn)) {
        loop {
            let h = match l.first.take().map(Ok).unwrap_or_else(|| instance(&l.name, l.access, false)) {
                Ok(h) => h,
                Err(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    continue;
                }
            };
            // NO_DATA: the client was here and left again, but what it wrote is still to be read.
            let ok = unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) } != 0
                || matches!(unsafe { GetLastError() }, ERROR_PIPE_CONNECTED | ERROR_NO_DATA);
            if !ok {
                unsafe { CloseHandle(h) };
                continue;
            }
            each(unsafe { std::fs::File::from_raw_handle(h as _) });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::Write;

        fn name(test: &str) -> String {
            format!(r"\\.\pipe\agentimals-{test}-{}", std::process::id())
        }

        type Got = std::sync::mpsc::Receiver<std::io::Result<Vec<u8>>>;

        fn accept(listener: Listener) -> Got {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || accept_loop(listener, |conn| drop(tx.send(read_request(&conn)))));
            rx
        }

        fn next(rx: &Got) -> std::io::Result<Vec<u8>> {
            rx.recv_timeout(std::time::Duration::from_secs(20)).expect("nothing came in")
        }

        #[test]
        fn our_pipe_is_ours_alone() {
            let name = name("ours");
            let _rx = accept(listen_on(&name).unwrap());
            let conn = connect_to(&name).unwrap();
            let us = our_sid().unwrap();
            assert_eq!(owner(&conn).unwrap(), us);
            assert_eq!(allowed(&conn), [us]);
        }

        #[test]
        fn a_request_arrives() {
            let name = name("request");
            let rx = accept(listen_on(&name).unwrap());
            let mut conn = connect_to(&name).unwrap();
            conn.write_all(b"hi\n").unwrap();
            assert_eq!(next(&rx).unwrap(), b"hi");
        }

        #[test]
        fn a_request_arrives_when_its_client_has_left() {
            let name = name("left");
            let listener = listen_on(&name).unwrap();
            connect_to(&name).unwrap().write_all(b"hi\n").unwrap();
            assert_eq!(next(&accept(listener)).unwrap(), b"hi");
        }

        #[test]
        fn a_silent_client_is_dropped() {
            let name = name("silent");
            let rx = accept(listen_on(&name).unwrap());
            let _conn = connect_to(&name).unwrap();
            assert!(next(&rx).is_err());
        }

        /// Everyone on the pipe's access list.
        fn allowed(conn: &Conn) -> Vec<String> {
            use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, GetAce};
            let mut acl: *mut ACL = std::ptr::null_mut();
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            unsafe {
                let err = GetSecurityInfo(
                    conn.as_raw_handle() as HANDLE,
                    SE_KERNEL_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut acl,
                    std::ptr::null_mut(),
                    &mut sd,
                );
                assert_eq!(err, 0);
                // No list at all would let everyone in.
                assert!(!acl.is_null());
                let list = (0..(*acl).AceCount as u32)
                    .map(|i| {
                        let mut ace = std::ptr::null_mut();
                        assert_ne!(GetAce(acl, i, &mut ace), 0);
                        let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                        assert_eq!((*ace).Header.AceType, 0, "ACCESS_ALLOWED_ACE_TYPE");
                        sid_text((&raw mut (*ace).SidStart).cast()).unwrap()
                    })
                    .collect();
                LocalFree(sd);
                list
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Request, stop_reply, trim};
    use crate::limits::{Update, Window};
    use serde_json::{Value, json};

    #[test]
    fn usage_goes_over_the_wire() {
        let sent = Update { five_hour: Some(Window { used: 23.7, resets_at: 5_000 }), seven_day: None };
        let line = serde_json::to_string(&Request::Limits { session: "s1".into(), update: sent }).unwrap();
        // With and without a session, which a status line from before an upgrade leaves out.
        for (line, from) in [
            (line.as_str(), "s1"),
            (r#"{"kind":"limits","five_hour":{"used":23.7,"resets_at":5000},"seven_day":null}"#, ""),
        ] {
            let Ok(Request::Limits { session, update }) = serde_json::from_str(line) else { panic!("{line}") };
            assert_eq!((session.as_str(), update), (from, sent));
        }
    }

    #[test]
    fn trimming_keeps_what_the_daemon_reads() {
        let mut v = json!({
            "tool_name": "Agent",
            "tool_input": {"prompt": "x".repeat(1000), "todos": (0..20).map(|i| json!({"content": i.to_string()})).collect::<Vec<_>>(),
                "edits": vec!["e"; 20]},
            "tool_response": {"agentId": "a1", "content": "y".repeat(1000), "task": {"id": "7", "subject": "Ship it", "more": 1}},
        });
        trim(&mut v, 0);
        // Ids link a tool call to its subagent or task.
        assert_eq!(v["tool_response"], json!({"agentId": "a1", "task": {"id": "7", "subject": "Ship it"}}));
        // A task list is counted, other lists are not.
        assert_eq!(v["tool_input"]["todos"].as_array().map(Vec::len), Some(20));
        assert_eq!(v["tool_input"]["edits"].as_array().map(Vec::len), Some(8));
        assert_eq!(v["tool_input"]["prompt"].as_str().map(str::len), Some(400));
        // Output without anything to read is dropped.
        for response in [json!({"stdout": "z"}), json!("text"), json!([{"type": "text"}])] {
            let mut v = json!({"tool_response": response});
            trim(&mut v, 0);
            assert_eq!(v, json!({}));
        }
    }

    #[test]
    fn tool_output_may_be_large() {
        // A PDF, as Read returns it.
        let p = json!({"hook_event_name": "PostToolUse", "tool_response": {"base64": "x".repeat(40 * 1024 * 1024)}});
        assert!(super::read_payload(p.to_string().as_bytes()).is_some());
    }

    #[test]
    fn queued_messages_keep_claude_going() {
        assert_eq!(stop_reply(&[]), None);
        let one: Value = serde_json::from_str(&stop_reply(&["run the tests".into()]).unwrap()).unwrap();
        assert_eq!(one["decision"], "block");
        assert!(one["reason"].as_str().unwrap().ends_with(": run the tests"));
        let two: Value = serde_json::from_str(&stop_reply(&["a \"quoted\" one".into(), "b".into()]).unwrap()).unwrap();
        assert!(two["reason"].as_str().unwrap().ends_with("\n- a \"quoted\" one\n- b"));
    }
}

/// The daemon's answer to `Request::Send`: whether the message was kept, and what to tell the user.
#[derive(Serialize, Deserialize)]
pub struct SendReply {
    pub sent: bool,
    pub note: String,
}

#[cfg(all(test, target_os = "linux"))]
mod runtime_dir_tests {
    use super::pick_runtime_dir;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    struct Dirs(PathBuf);

    impl Dirs {
        fn new(test: &str) -> Dirs {
            let t = std::env::temp_dir().join(format!("agentimals-run-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&t);
            std::fs::create_dir_all(&t).unwrap();
            Dirs(t)
        }

        fn dir(&self, name: &str, mode: u32) -> PathBuf {
            let d = self.0.join(name);
            std::fs::create_dir(&d).unwrap();
            std::fs::set_permissions(&d, std::fs::Permissions::from_mode(mode)).unwrap();
            d
        }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_environment_names_it() {
        let t = Dirs::new("env");
        let (env, run) = (t.dir("env", 0o700), t.dir("run", 0o700));
        assert_eq!(pick_runtime_dir(Some(env.clone()), run, Path::new("/home/me")), env);
    }

    #[test]
    fn without_the_environment_it_is_where_the_daemon_has_it() {
        let t = Dirs::new("noenv");
        let run = t.dir("run", 0o700);
        assert_eq!(pick_runtime_dir(None, run.clone(), Path::new("/home/me")), run);
    }

    #[test]
    fn folders_others_can_write_to_are_not_used() {
        let t = Dirs::new("shared");
        let (env, run) = (t.dir("env", 0o1777), t.dir("run", 0o770));
        let home = pick_runtime_dir(Some(env), run, Path::new("/home/me"));
        assert_eq!(home, Path::new("/home/me/.cache/agentimals"));
        // Someone else's, root's here, is no better.
        assert_eq!(pick_runtime_dir(Some("/usr".into()), "/usr".into(), Path::new("/home/me")), home);
    }

    #[test]
    fn it_is_never_below_the_working_directory() {
        let t = Dirs::new("relative");
        let gone = t.0.join("gone");
        assert_eq!(pick_runtime_dir(Some(".".into()), gone.clone(), Path::new("")), gone);
    }
}

#[cfg(all(test, unix))]
mod peer_tests {
    use std::os::unix::net::UnixStream;

    #[test]
    fn our_own_processes_are_trusted() {
        let (a, _b) = UnixStream::pair().unwrap();
        assert_eq!(super::imp::peer_uid(&a).unwrap(), unsafe { libc::geteuid() });
        assert!(super::imp::is_ours(&a));
    }

    #[test]
    fn other_users_are_not() {
        assert!(super::imp::same_user(unsafe { libc::geteuid() }));
        assert!(!super::imp::same_user(unsafe { libc::geteuid() } + 1));
    }

    #[test]
    fn a_private_folder_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("agentimals-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        crate::private::create_dir(&dir).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod read_tests {
    use super::read_line;
    use std::time::Duration;

    const TIME: Duration = Duration::from_millis(50);

    /// Hands out `parts` one at a time, then nothing more.
    fn client(parts: &[&str]) -> impl FnMut(&mut [u8]) -> std::io::Result<usize> {
        let mut parts = parts.iter().map(|p| p.as_bytes().to_vec()).collect::<std::collections::VecDeque<_>>();
        move |buf| {
            let part = parts.pop_front().unwrap_or_default();
            buf[..part.len()].copy_from_slice(&part);
            Ok(part.len())
        }
    }

    #[test]
    fn a_request_may_come_in_parts() {
        assert_eq!(read_line(client(&["{\"a\"", ":1}\n"]), TIME, 100).unwrap(), b"{\"a\":1}");
    }

    #[test]
    fn half_a_request_is_none() {
        assert!(read_line(client(&["{\"a\""]), TIME, 100).is_err());
    }

    #[test]
    fn a_request_without_end_is_cut_off() {
        assert!(
            read_line(
                |buf| {
                    buf.fill(b'x');
                    Ok(buf.len())
                },
                Duration::from_secs(60),
                10_000
            )
            .is_err()
        );
    }

    #[test]
    fn a_slow_client_is_dropped() {
        let mut left = 1000;
        let slow = |buf: &mut [u8]| {
            std::thread::sleep(Duration::from_millis(5));
            left -= 1;
            buf[0] = if left > 0 { b'x' } else { b'\n' };
            Ok(1)
        };
        assert!(read_line(slow, TIME, 10_000).is_err());
    }
}
