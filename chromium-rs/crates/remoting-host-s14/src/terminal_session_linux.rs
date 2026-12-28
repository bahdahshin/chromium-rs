// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/terminal_session_linux.cc`: a terminal session on
//! Linux. The session runs `tmx2` (tmux) in a pseudo-terminal, and the tmux
//! server keeps the session when the host detaches.
//!
//! The operating system calls are the methods of [`TerminalOs`], which the
//! caller supplies. This crate uses only `std`, which has no pseudo-terminals,
//! no `fork()` and no `ioctl()`. The logic around the calls is the port.
//!
//! Differences from the C++:
//! - The C++ has a sequence for each session, and a thread pool for the blocking
//!   calls. Here all sessions post their blocking work to the one
//!   [`TaskQueue`] that is passed in, so the work runs on the thread of the
//!   queue. The order of the work of each session is the same.
//! - `TerminalProcessMonitorLinux` polls on that queue too.
//! - The `process_info_callback` is always set, since the manager always sets
//!   one. A monitor is always started for a shell PID.
//! - The C++ `Write()` passes the raw file descriptor to the task. Here the
//!   task holds a reference to the descriptor, so the descriptor is closed after
//!   the writes that were posted before the close.
//! - The window size is 16 bits, as in `struct winsize`, so the width and the
//!   height are truncated to 16 bits, as the C++ assignment does.
//! - Log output is left out, and so are the sequence checks.
//! - Errors name this C++ file as their location.

use std::any::Any;
use std::cell::RefCell;
use std::io;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::rc::Rc;

use chromium_base::strings::{string_to_int, trim_ascii_whitespace};
use chromium_base::task::TaskQueue;
use remoting_base_s1::loggable::Location;
use remoting_host_s10::terminal_session::{
    ExitCallback, OutputCallback, ProcessInfoCallback, StartCallback, TerminalSession,
    TerminalSessionPlatform,
};
use remoting_host_s6::terminal_error::{Reason, TerminalError};
use remoting_host_s8::terminal_process_monitor_linux::{
    ProcessInfoCallback as MonitorCallback, TerminalProcessMonitorLinux,
};

/// `base::Process`: a child process that was started. The logic does not look
/// into it. The operating system stops it with [`TerminalOs::terminate_process`]
/// or [`TerminalOs::ensure_process_terminated`].
pub trait ChildProcess {}

/// `base::LaunchOptions::PreExecDelegate`: code that runs in the child after
/// `fork()`, and before `exec()`. Only calls that are safe in that state may be
/// made.
pub trait PreExecDelegate {
    /// `RunAsyncSafe()`.
    fn run_async_safe(&self);
}

/// `base::LaunchOptions`, for the options that this port uses.
#[derive(Default)]
pub struct LaunchOptions<'a> {
    /// `current_directory`: the directory of the child, if it is not the same.
    pub current_directory: Option<String>,
    /// `allow_new_privs`.
    pub allow_new_privs: bool,
    /// `fds_to_remap`: each descriptor is given to the child as the number.
    pub fds_to_remap: Vec<(BorrowedFd<'a>, i32)>,
    /// `environment`: variables that are set in the child.
    pub environment: Vec<(String, String)>,
    /// `pre_exec_delegate`.
    pub pre_exec_delegate: Option<&'a dyn PreExecDelegate>,
}

/// The operating system calls that a terminal session makes.
///
/// Errors of the calls that return `Result<_, i32>` are `errno` values, except
/// for `ptsname`, which returns the error code of `ptsname_r`. An
/// implementation retries calls that fail with `EINTR`, as `HANDLE_EINTR` does.
pub trait TerminalOs {
    /// `base::PathExists`.
    fn path_exists(&self, path: &str) -> bool;

    /// `PathService::Get(base::DIR_HOME)`. `None` if there is no home directory.
    fn home_dir(&self) -> Option<String>;

    /// `base::LaunchProcess`. `None` if the process could not be started.
    fn launch_process(
        &self,
        args: &[String],
        options: &LaunchOptions<'_>,
    ) -> Option<Box<dyn ChildProcess>>;

    /// `base::GetAppOutput`: the standard output of the command, or `None` if it
    /// failed.
    fn get_app_output(&self, args: &[String]) -> Option<Vec<u8>>;

    /// `base::EnsureProcessTerminated`: waits for the process to end, in the
    /// background.
    fn ensure_process_terminated(&self, process: Box<dyn ChildProcess>);

    /// `process.Terminate(0, false)`, then `base::EnsureProcessTerminated`.
    fn terminate_process(&self, process: Box<dyn ChildProcess>);

    /// `posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC)`.
    fn posix_openpt(&self) -> Result<OwnedFd, i32>;

    /// `grantpt`.
    fn grantpt(&self, pty: BorrowedFd<'_>) -> Result<(), i32>;

    /// `unlockpt`.
    fn unlockpt(&self, pty: BorrowedFd<'_>) -> Result<(), i32>;

    /// `ptsname_r`: the name of the subsidiary end of the pseudo-terminal.
    fn ptsname(&self, pty: BorrowedFd<'_>) -> Result<String, i32>;

    /// `open(name, O_RDWR | O_NOCTTY | O_CLOEXEC)`.
    fn open_subsidiary(&self, name: &str) -> Result<OwnedFd, i32>;

    /// Sets `IUTF8` on the subsidiary end, with `tcgetattr` and `tcsetattr`.
    /// Errors are ignored, as in the C++.
    fn set_utf8_input(&self, subsidiary: BorrowedFd<'_>);

    /// `TerminalPreExecDelegate::RunAsyncSafe()`: `setsid()`, then
    /// `ioctl(STDIN_FILENO, TIOCSCTTY, 0)`. Called in the child.
    fn become_session_leader_with_terminal(&self);

    /// `write`. Returns the number of bytes written.
    fn write(&self, fd: BorrowedFd<'_>, data: &[u8]) -> io::Result<usize>;

    /// `read`. Returns the number of bytes read, and 0 at the end of the stream.
    fn read(&self, fd: BorrowedFd<'_>, buffer: &mut [u8]) -> io::Result<usize>;

    /// `ioctl(fd, TIOCSWINSZ, ...)` with the columns and rows, and no pixels.
    fn set_window_size(&self, fd: BorrowedFd<'_>, columns: u16, rows: u16) -> io::Result<()>;

    /// `base::FileDescriptorWatcher::WatchReadable`: calls `on_readable` when `fd`
    /// can be read. The returned value stops the watch when it is dropped.
    fn watch_readable(&self, fd: BorrowedFd<'_>, on_readable: Box<dyn Fn()>) -> Box<dyn Any>;
}

/// The location of an error in `terminal_session_linux.cc`, at `line`.
fn cpp_location(line: u32) -> Location {
    Location::new("remoting/host/terminal_session_linux.cc", line)
}

/// `kTmx2Path`.
const TMX2_PATH: &str = "/usr/bin/tmx2";
/// `kTmuxSessionPrefix`.
const TMUX_SESSION_PREFIX: &str = "chrome-remote-desktop-";
/// `kTmuxSocketName`.
const TMUX_SOCKET_NAME: &str = "chrome-remote-desktop";

/// `kTmuxDeviceAttributesQuery`: the device attribute queries that tmux sends.
const TMUX_DEVICE_ATTRIBUTES_QUERY: &[u8] = b"\x1b[c\x1b[>c\x1b[>q";
/// `kTmuxDeviceAttributesReply`: the answer that the host writes to the PTY.
const TMUX_DEVICE_ATTRIBUTES_REPLY: &[u8] = b"\x1b[?1;2c\x1b[>0;276;0c\x1bP>|xterm.js\x1b\\";

/// The options that are set on the tmux server, as name and value pairs.
const TMUX_OPTIONS: &[(&str, &str)] = &[
    // Set TERM=xterm-256color inside the pane (instead of tmux's default
    // tmux-256color) so standard shell configs (e.g. ~/.bashrc) emit OSC title
    // escape sequences in PS1 as if running directly in xterm.
    ("default-terminal", "xterm-256color"),
    // Disable the alternate screen buffer (smcup/rmcup) for xterm* so output
    // flows into the outer terminal's (xterm.js) native scrollback buffer.
    ("terminal-overrides", "xterm*:smcup@:rmcup@"),
    // Tell tmux the outer terminal (xterm.js) supports OSC 8 hyperlinks and
    // 24-bit true color (RGB). Use an explicit array index so that repeated
    // launches against the same tmux server don't keep appending duplicates.
    ("terminal-features[1000]", "xterm*:hyperlinks:RGB"),
    // Forward pane title changes to the outer terminal via OSC escape sequences
    // so the CRD client can update the tab title.
    ("set-titles", "on"),
    // Use only the inner pane's title (#T) without tmux's default prefix.
    ("set-titles-string", "#T"),
    // Hide the tmux status bar so the persistence session is visually
    // transparent.
    ("status", "off"),
    // Disable tmux mouse capture so the outer terminal handles native text
    // selection and scrolling directly.
    ("mouse", "off"),
    // Disable the prefix key on the outer tmux server so that shortcuts are
    // forwarded to the shell instead of detaching the CRD terminal tab.
    ("prefix", "None"),
    ("prefix2", "None"),
];

/// `GetTmuxSessionName`.
fn tmux_session_name(id: i32) -> String {
    format!("{TMUX_SESSION_PREFIX}{id}")
}

/// `LogAndReturnError`. The `LOG(ERROR)` is left out.
fn log_and_return_error<T>(error: TerminalError) -> Result<T, TerminalError> {
    Err(error)
}

/// `TerminalError::FromSystemError` with `kPtyError`.
fn pty_error(operation: &str, errno: i32) -> TerminalError {
    TerminalError::from_system_error(cpp_location(line!()), Reason::PtyError, operation, errno)
}

/// `FindTmx2Path`: the path of tmx2 if it exists.
fn find_tmx2_path(os: &dyn TerminalOs) -> Option<&'static str> {
    os.path_exists(TMX2_PATH).then_some(TMX2_PATH)
}

/// The arguments of tmx2 for the tmux socket of the host, followed by `rest`.
fn tmx2_args(tmx2: &str, rest: &[&str]) -> Vec<String> {
    let mut args = vec![
        tmx2.to_string(),
        "-L".to_string(),
        TMUX_SOCKET_NAME.to_string(),
    ];
    args.extend(rest.iter().map(|arg| arg.to_string()));
    args
}

/// `KillTmuxSession`: kills the tmux session of `id`, and waits for the command.
fn kill_tmux_session(os: &dyn TerminalOs, id: i32) {
    let Some(tmx2) = find_tmx2_path(os) else {
        return;
    };
    let name = tmux_session_name(id);
    let args = tmx2_args(tmx2, &["kill-session", "-t", &name]);
    if let Some(process) = os.launch_process(&args, &LaunchOptions::default()) {
        os.ensure_process_terminated(process);
    }
}

/// `TerminateProcessInBackground`: stops the process, and waits for it to end.
fn terminate_process_in_background(os: Rc<dyn TerminalOs>, process: Box<dyn ChildProcess>) {
    os.terminate_process(process);
}

/// `GetTmuxPaneShellPid`: the process ID of the shell in the pane, if there is
/// one.
fn get_tmux_pane_shell_pid(os: &dyn TerminalOs, id: i32) -> Option<i32> {
    let tmx2 = find_tmx2_path(os)?;
    let name = tmux_session_name(id);
    let args = tmx2_args(
        tmx2,
        &["display-message", "-p", "-t", &name, "-F", "#{pane_pid}"],
    );
    let output = os.get_app_output(&args)?;
    let text = std::str::from_utf8(&output).ok()?;
    let pid: i32 = string_to_int(trim_ascii_whitespace(text))?;
    (pid > 0).then_some(pid)
}

/// `ReplaceSubstringsAfterOffset` on bytes: replaces each non-overlapping
/// occurrence of `from`, from the left.
fn replace_all(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    if from.is_empty() {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.windows(from.len()).position(|window| window == from) {
        out.extend_from_slice(rest.get(..position).unwrap_or_default());
        out.extend_from_slice(to);
        rest = rest.get(position + from.len()..).unwrap_or_default();
    }
    out.extend_from_slice(rest);
    out
}

/// `GetTmuxScrollback`: the history of the pane, with CRLF line endings.
fn get_tmux_scrollback(os: &dyn TerminalOs, id: i32) -> Vec<u8> {
    let Some(tmx2) = find_tmx2_path(os) else {
        return Vec::new();
    };
    // Capture full pane history with -epJ flags.
    let name = tmux_session_name(id);
    let args = tmx2_args(tmx2, &["capture-pane", "-epJ", "-S", "-", "-t", &name]);
    let Some(mut scrollback) = os.get_app_output(&args) else {
        return Vec::new();
    };
    if scrollback.is_empty() {
        return Vec::new();
    }

    // Trim trailing newlines so the terminal does not scroll an extra line
    // (which would push the top visible line into scrollback and cause a
    // duplicate line when tmux redraws).
    while matches!(scrollback.last(), Some(b'\r' | b'\n')) {
        scrollback.pop();
    }
    if scrollback.is_empty() {
        return Vec::new();
    }

    // Normalize line endings to CRLF. Direct callback output bypasses the PTY's
    // automatic ONLCR translation, causing terminal staircasing. The two steps
    // make the result the same for mixed and already converted line endings.
    let lf = replace_all(&scrollback, b"\r\n", b"\n");
    replace_all(&lf, b"\n", b"\r\n")
}

/// `TerminalPreExecDelegate`: makes the child a session leader, with the PTY as
/// its controlling terminal.
struct TerminalPreExecDelegate<'a> {
    os: &'a dyn TerminalOs,
}

impl PreExecDelegate for TerminalPreExecDelegate<'_> {
    fn run_async_safe(&self) {
        self.os.become_session_leader_with_terminal();
    }
}

/// `LaunchShellProcess`: starts tmux, which runs the login shell in a new pane
/// on the subsidiary end of the PTY.
fn launch_shell_process(
    os: &dyn TerminalOs,
    id: i32,
    subsidiary_fd: OwnedFd,
) -> Result<Box<dyn ChildProcess>, TerminalError> {
    // If tmx2 is not available, then we cannot launch the terminal session.
    let Some(tmx2) = find_tmx2_path(os) else {
        return Err(TerminalError::new(
            cpp_location(line!()),
            Reason::TmuxMissing,
            format!("{TMX2_PATH} not found. Cannot launch terminal session."),
            None,
        ));
    };

    // Unset TMUX and TMUX_PANE before exec'ing the user's login shell so that
    // users can create or attach to nested tmux/tmx2 sessions. Using exec
    // preserves #{pane_pid} as the login shell PID for process monitoring.
    let name = tmux_session_name(id);
    let session_id = format!("CRD_TERMINAL_ID={id}");
    // Force UTF-8 output to the outer terminal (xterm.js), and ignore the user's
    // ~/.tmux.conf. The socket name is the CRD-specific one.
    let mut tmux_cmd = vec![
        tmx2.to_string(),
        "-u".to_string(),
        "-f".to_string(),
        "/dev/null".to_string(),
        "-L".to_string(),
        TMUX_SOCKET_NAME.to_string(),
    ];
    for &(option, value) in TMUX_OPTIONS {
        tmux_cmd.extend(
            ["set-option", "-g", option, value, ";"]
                .iter()
                .map(|arg| arg.to_string()),
        );
    }
    tmux_cmd.extend(
        [
            "unbind-key",
            "-a",
            "-T",
            "root",
            ";",
            "new-session",
            "-A",
            "-s",
            name.as_str(),
            "-e",
            session_id.as_str(),
            "-e",
            "CLI_GRAPHICS=iterm2",
            "-e",
            "COLORTERM=truecolor",
            "unset TMUX TMUX_PANE; exec \"${SHELL:-/bin/bash}\" -l",
            ";",
        ]
        .iter()
        .map(|arg| arg.to_string()),
    );

    let delegate = TerminalPreExecDelegate { os };
    let subsidiary = subsidiary_fd.as_fd();
    let options = LaunchOptions {
        current_directory: os.home_dir(),
        allow_new_privs: true,
        fds_to_remap: vec![(subsidiary, 0), (subsidiary, 1), (subsidiary, 2)],
        environment: vec![("TERM".to_string(), "xterm-256color".to_string())],
        pre_exec_delegate: Some(&delegate),
    };

    os.launch_process(&tmux_cmd, &options).ok_or_else(|| {
        TerminalError::new(
            cpp_location(line!()),
            Reason::LaunchFailed,
            "Failed to launch terminal shell process",
            None,
        )
    })
}

/// `OpenPty`: opens a pseudo-terminal, and returns the manager end and the
/// subsidiary end.
fn open_pty(os: &dyn TerminalOs) -> Result<(OwnedFd, OwnedFd), TerminalError> {
    let pty = match os.posix_openpt() {
        Ok(pty) => pty,
        Err(errno) => return log_and_return_error(pty_error("posix_openpt", errno)),
    };
    if let Err(errno) = os.grantpt(pty.as_fd()) {
        return log_and_return_error(pty_error("grantpt", errno));
    }
    if let Err(errno) = os.unlockpt(pty.as_fd()) {
        return log_and_return_error(pty_error("unlockpt", errno));
    }
    // ptsname_r returns the error code rather than setting errno.
    let name = match os.ptsname(pty.as_fd()) {
        Ok(name) => name,
        Err(code) => return log_and_return_error(pty_error("ptsname_r", code)),
    };
    let subsidiary = match os.open_subsidiary(&name) {
        Ok(subsidiary) => subsidiary,
        Err(errno) => {
            return log_and_return_error(pty_error("open subsidiary PTY", errno));
        }
    };
    os.set_utf8_input(subsidiary.as_fd());
    Ok((pty, subsidiary))
}

/// `WriteToPtyManager`: writes all of `payload` to the manager end. A failed
/// write stops the rest, and is only logged.
fn write_to_pty_manager(os: &dyn TerminalOs, fd: &OwnedFd, payload: &[u8]) {
    let mut remaining = payload;
    while !remaining.is_empty() {
        match os.write(fd.as_fd(), remaining) {
            Ok(written) if written > 0 => match remaining.get(written..) {
                Some(rest) => remaining = rest,
                None => return,
            },
            // PLOG(WARNING): write to PTY manager failed.
            _ => return,
        }
    }
}

/// `GetPersistentTerminalIds`: the IDs of the tmux sessions of the host. This
/// is a blocking call.
fn get_persistent_terminal_ids(os: &dyn TerminalOs) -> Vec<i32> {
    let Some(tmx2) = find_tmx2_path(os) else {
        return Vec::new();
    };
    let args = tmx2_args(tmx2, &["list-sessions", "-F", "#{session_name}"]);
    let Some(output) = os.get_app_output(&args) else {
        return Vec::new();
    };

    // SplitStringPiece(output, "\n", TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY): the
    // lines are trimmed, and the whitespace-only ones are dropped.
    let mut restored_ids = Vec::new();
    for line in output.split(|&byte| byte == b'\n') {
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        let line = trim_ascii_whitespace(line);
        if line.is_empty() {
            continue;
        }
        if let Some(id_str) = line.strip_prefix(TMUX_SESSION_PREFIX) {
            if let Some(id) = string_to_int::<i32>(id_str) {
                restored_ids.push(id);
            }
        }
    }
    restored_ids
}

/// Runs `work` on `queue`, and then `reply` on the same queue, after the work
/// has run. This is `base::ThreadPool::PostTaskAndReplyWithResult` with one
/// sequence. The posted work holds a clone of the queue until it runs.
fn post_task_and_reply<T: 'static>(
    queue: &TaskQueue,
    work: impl FnOnce() -> T + 'static,
    reply: impl FnOnce(T) + 'static,
) {
    let origin = queue.clone();
    queue.post(move || {
        let result = work();
        origin.post(move || reply(result));
    });
}

/// The state of a session that is shared by the callbacks of the session. The
/// callbacks refer to it through a `Weak`, as the C++ refers to the session
/// through a `WeakPtr`.
struct Core {
    os: Rc<dyn TerminalOs>,
    writer: TaskQueue,
    id: i32,
    state: RefCell<CoreState>,
}

/// The mutable part of [`Core`]. It is not borrowed while a callback runs.
struct CoreState {
    /// The manager end of the PTY. Shared with the posted writes.
    pty_fd: Option<Rc<OwnedFd>>,
    process: Option<Box<dyn ChildProcess>>,
    output_watcher: Option<Box<dyn Any>>,
    process_monitor: Option<TerminalProcessMonitorLinux>,
    output_callback: OutputCallback,
    /// Set by `start()` while the shell process is being launched.
    start_callback: Option<StartCallback>,
    /// The C++ moves it, so it runs at most once.
    exit_callback: Option<ExitCallback>,
    process_info_callback: ProcessInfoCallback,
    detached: bool,
    terminated: bool,
    shell_pid: Option<i32>,
    shell_pid_retrieval_started: bool,
    device_attributes_handled: bool,
}

/// Whether the session has been detached or terminated.
fn is_gone(core: &Core) -> bool {
    let state = core.state.borrow();
    state.detached || state.terminated
}

/// `TerminalSessionLinux::Start`.
fn start(core: &Rc<Core>, callback: StartCallback) {
    debug_assert!(core.state.borrow().start_callback.is_none());
    let subsidiary = match open_pty(core.os.as_ref()) {
        Ok((pty, subsidiary)) => {
            core.state.borrow_mut().pty_fd = Some(Rc::new(pty));
            subsidiary
        }
        Err(error) => {
            callback(Err(error));
            return;
        }
    };
    core.state.borrow_mut().start_callback = Some(callback);

    let os = core.os.clone();
    let id = core.id;
    let weak = Rc::downgrade(core);
    let reply_os = core.os.clone();
    let reply_writer = core.writer.clone();
    post_task_and_reply(
        &core.writer,
        move || launch_shell_process(os.as_ref(), id, subsidiary),
        move |result| match weak.upgrade() {
            Some(core) => on_process_launched(&core, result),
            // The session is gone: stop the process that was started, if any.
            None => {
                if let Ok(process) = result {
                    reply_writer.post(move || terminate_process_in_background(reply_os, process));
                }
            }
        },
    );
}

/// `TerminalSessionLinux::OnProcessLaunched`.
///
/// # Panics
///
/// If a process was already launched for the session, as the C++ `CHECK` does.
fn on_process_launched(core: &Rc<Core>, result: Result<Box<dyn ChildProcess>, TerminalError>) {
    // The owner may delete the session in response to the callback, so the
    // callback runs last.
    let callback = core.state.borrow_mut().start_callback.take();
    // If the session was detached or terminated before the process was
    // launched, terminate the process (if any) and return without running the
    // callback.
    if is_gone(core) {
        if let Ok(process) = result {
            core.writer.post({
                let os = core.os.clone();
                move || terminate_process_in_background(os, process)
            });
        }
        return;
    }
    let process = match result {
        Ok(process) => process,
        Err(error) => {
            // LOG(ERROR) is left out.
            cleanup_local_session(core);
            if let Some(callback) = callback {
                callback(Err(error));
            }
            return;
        }
    };
    {
        let mut state = core.state.borrow_mut();
        // process_ is only set by this function, which runs once.
        assert!(state.process.is_none());
        state.process = Some(process);
    }

    // Asynchronously retrieve and forward existing scrollback history before
    // starting to watch live PTY output to avoid stream interleaving. Since this
    // is asynchronous, `callback` is guaranteed to run before any output is
    // delivered.
    let os = core.os.clone();
    let id = core.id;
    let weak = Rc::downgrade(core);
    post_task_and_reply(
        &core.writer,
        move || get_tmux_scrollback(os.as_ref(), id),
        move |scrollback| {
            if let Some(core) = weak.upgrade() {
                on_scrollback_retrieved(&core, scrollback);
            }
        },
    );

    if let Some(callback) = callback {
        callback(Ok(()));
    }
}

/// `TerminalSessionLinux::Write`.
fn write(core: &Rc<Core>, data: &[u8]) {
    let pty = core.state.borrow().pty_fd.clone();
    // LOG(ERROR): write called before successful Start() or after Terminate().
    let Some(pty) = pty else {
        return;
    };
    let os = core.os.clone();
    let payload = data.to_vec();
    core.writer
        .post(move || write_to_pty_manager(os.as_ref(), &pty, &payload));
}

/// `TerminalSessionLinux::Resize`.
fn resize(core: &Rc<Core>, width: u32, height: u32) {
    let pty = core.state.borrow().pty_fd.clone();
    // LOG(WARNING): Resize called with invalid pty_fd_.
    let Some(pty) = pty else {
        return;
    };
    // struct winsize has 16-bit fields, so the values are truncated.
    let columns = width as u16;
    let rows = height as u16;
    // PLOG(ERROR): ioctl(TIOCSWINSZ) failed.
    let _ = core.os.set_window_size(pty.as_fd(), columns, rows);
}

/// `TerminalSessionLinux::Terminate`.
fn terminate(core: &Rc<Core>) {
    {
        let mut state = core.state.borrow_mut();
        if state.terminated {
            return;
        }
        state.terminated = true;
    }
    let os = core.os.clone();
    let id = core.id;
    core.writer.post(move || kill_tmux_session(os.as_ref(), id));
    cleanup_local_session(core);
}

/// `TerminalSessionLinux::CleanupLocalSession`: stops the watch and the monitor,
/// and closes the session in the background.
fn cleanup_local_session(core: &Rc<Core>) {
    let (watcher, monitor, process, pty) = {
        let mut state = core.state.borrow_mut();
        if state.detached {
            return;
        }
        state.detached = true;
        (
            state.output_watcher.take(),
            state.process_monitor.take(),
            state.process.take(),
            state.pty_fd.take(),
        )
    };
    // Dropped outside the borrow, since the monitor may run code when it stops.
    drop(watcher);
    drop(monitor);
    if let Some(process) = process {
        let os = core.os.clone();
        core.writer
            .post(move || terminate_process_in_background(os, process));
    }
    if let Some(pty) = pty {
        // The descriptor is closed after the writes that were posted before.
        core.writer.post(move || drop(pty));
    }
}

/// `TerminalSessionLinux::WatchOutput`.
fn watch_output(core: &Rc<Core>) {
    let pty = core.state.borrow().pty_fd.clone();
    // LOG(ERROR): WatchOutput called with invalid pty_fd_.
    let Some(pty) = pty else {
        return;
    };
    let weak = Rc::downgrade(core);
    let watcher = core.os.watch_readable(
        pty.as_fd(),
        Box::new(move || {
            if let Some(core) = weak.upgrade() {
                on_output_can_read(&core);
            }
        }),
    );
    let previous = core.state.borrow_mut().output_watcher.replace(watcher);
    drop(previous);
}

/// `TerminalSessionLinux::OnOutputCanRead`.
fn on_output_can_read(core: &Rc<Core>) {
    let pty = core.state.borrow().pty_fd.clone();
    let Some(pty) = pty else {
        // LOG(ERROR): OnOutputCanRead called with invalid pty_fd_.
        stop_output_and_exit(core);
        return;
    };

    // If the PTY pipe has more than 4k of data, this will read it in chunks. The
    // watcher will notify again to read the remaining data.
    let mut buffer = [0u8; 4096];
    let read = core.os.read(pty.as_fd(), &mut buffer);
    let count = match read {
        Ok(count) if count > 0 => count,
        // PLOG(ERROR) for an error, and HOST_LOG for the end of the stream.
        _ => {
            stop_output_and_exit(core);
            return;
        }
    };
    let mut output = buffer.get(..count).unwrap_or_default().to_vec();

    // Retrieve the shell PID if it hasn't been retrieved yet. This is done once
    // when output is first received, since that means the tmux pane exists.
    let start_pid_retrieval = {
        let mut state = core.state.borrow_mut();
        let first = !state.shell_pid_retrieval_started;
        state.shell_pid_retrieval_started = true;
        first
    };
    if start_pid_retrieval {
        let os = core.os.clone();
        let id = core.id;
        let weak = Rc::downgrade(core);
        post_task_and_reply(
            &core.writer,
            move || get_tmux_pane_shell_pid(os.as_ref(), id),
            move |pid| {
                if let Some(core) = weak.upgrade() {
                    on_shell_pid_retrieved(&core, pid);
                }
            },
        );
    }

    let handled = core.state.borrow().device_attributes_handled;
    if !handled {
        if let Some(position) = output
            .windows(TMUX_DEVICE_ATTRIBUTES_QUERY.len())
            .position(|window| window == TMUX_DEVICE_ATTRIBUTES_QUERY)
        {
            core.state.borrow_mut().device_attributes_handled = true;
            output.drain(position..position + TMUX_DEVICE_ATTRIBUTES_QUERY.len());
            write(core, TMUX_DEVICE_ATTRIBUTES_REPLY);
        }
    }
    if !output.is_empty() {
        let (callback, id) = {
            let state = core.state.borrow();
            (state.output_callback.clone(), core.id)
        };
        callback(id, &output);
    }
}

/// The end of the output: stops the watch, and runs the exit callback once.
fn stop_output_and_exit(core: &Rc<Core>) {
    let watcher = core.state.borrow_mut().output_watcher.take();
    drop(watcher);
    let exit = core.state.borrow_mut().exit_callback.take();
    if let Some(exit) = exit {
        exit(core.id);
    }
}

/// `TerminalSessionLinux::OnScrollbackRetrieved`.
fn on_scrollback_retrieved(core: &Rc<Core>, scrollback: Vec<u8>) {
    if is_gone(core) {
        // HOST_LOG: called after detach or terminate, ignoring.
        return;
    }
    if !scrollback.is_empty() {
        let (callback, id) = {
            let state = core.state.borrow();
            (state.output_callback.clone(), core.id)
        };
        callback(id, &scrollback);
    }
    // The callback may have detached or terminated the session. The strong
    // reference of `core` keeps the state alive, and the flags say the rest.
    if is_gone(core) {
        return;
    }
    watch_output(core);
}

/// `TerminalSessionLinux::OnShellPidRetrieved`.
fn on_shell_pid_retrieved(core: &Rc<Core>, pid: Option<i32>) {
    if is_gone(core) {
        // HOST_LOG: called after detach or terminate, ignoring.
        return;
    }
    let Some(pid) = pid else {
        // LOG(WARNING): failed to retrieve shell PID for tmux terminal.
        return;
    };
    core.state.borrow_mut().shell_pid = Some(pid);
    // HOST_LOG: retrieved shell PID for terminal session.

    let weak = Rc::downgrade(core);
    let callback: MonitorCallback = Box::new(move |is_active, process_name| {
        if let Some(core) = weak.upgrade() {
            on_process_info_changed(&core, is_active, process_name);
        }
    });
    let mut monitor = TerminalProcessMonitorLinux::new(pid, Some(callback), core.writer.clone());
    monitor.start_polling();
    let previous = core.state.borrow_mut().process_monitor.replace(monitor);
    drop(previous);
}

/// `TerminalSessionLinux::OnProcessInfoChanged`.
fn on_process_info_changed(core: &Rc<Core>, is_active: bool, process_name: Option<&str>) {
    if is_gone(core) {
        // HOST_LOG: called after detach or terminate, ignoring.
        return;
    }
    let callback = core.state.borrow().process_info_callback.clone();
    let name: &[u8] = process_name.map(str::as_bytes).unwrap_or_default();
    callback(core.id, is_active, name);
}

/// `TerminalSessionLinux`: a terminal session on Linux, which runs tmux in a
/// pseudo-terminal.
pub struct TerminalSessionLinux {
    core: Rc<Core>,
}

impl TerminalSessionLinux {
    /// Creates a session with the ID `id`. The blocking work runs on `writer`.
    pub fn new(
        os: Rc<dyn TerminalOs>,
        writer: TaskQueue,
        output_cb: OutputCallback,
        exit_cb: ExitCallback,
        process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Self {
        Self {
            core: Rc::new(Core {
                os,
                writer,
                id,
                state: RefCell::new(CoreState {
                    pty_fd: None,
                    process: None,
                    output_watcher: None,
                    process_monitor: None,
                    output_callback: output_cb,
                    start_callback: None,
                    exit_callback: Some(exit_cb),
                    process_info_callback: process_info_cb,
                    detached: false,
                    terminated: false,
                    shell_pid: None,
                    shell_pid_retrieval_started: false,
                    device_attributes_handled: false,
                }),
            }),
        }
    }
}

impl Drop for TerminalSessionLinux {
    /// `~TerminalSessionLinux()`: `CleanupLocalSession()`.
    fn drop(&mut self) {
        cleanup_local_session(&self.core);
    }
}

impl TerminalSession for TerminalSessionLinux {
    /// # Panics
    ///
    /// If the session was already started, as the C++ `DCHECK` checks in debug
    /// builds.
    fn start(&mut self, callback: StartCallback) {
        start(&self.core, callback);
    }

    fn write(&mut self, data: &[u8]) {
        write(&self.core, data);
    }

    fn resize(&mut self, width: u32, height: u32) {
        resize(&self.core, width, height);
    }

    fn terminate(&mut self) {
        terminate(&self.core);
    }

    fn detach(&mut self) {
        cleanup_local_session(&self.core);
    }
}

/// The platform of Linux: creates the sessions, and lists the persistent ones.
pub struct TerminalSessionLinuxPlatform {
    os: Rc<dyn TerminalOs>,
    writer: TaskQueue,
}

impl TerminalSessionLinuxPlatform {
    /// Creates the platform. The sessions run their blocking work on `writer`.
    pub fn new(os: Rc<dyn TerminalOs>, writer: TaskQueue) -> Self {
        Self { os, writer }
    }
}

impl TerminalSessionPlatform for TerminalSessionLinuxPlatform {
    /// `TerminalSession::IsSupported()`.
    fn is_supported(&self) -> bool {
        true
    }

    /// `TerminalSession::Create()`.
    fn create(
        &self,
        output_cb: OutputCallback,
        exit_cb: ExitCallback,
        process_info_cb: ProcessInfoCallback,
        id: i32,
    ) -> Option<Box<dyn TerminalSession>> {
        Some(Box::new(TerminalSessionLinux::new(
            self.os.clone(),
            self.writer.clone(),
            output_cb,
            exit_cb,
            process_info_cb,
            id,
        )))
    }

    /// `TerminalSession::GetPersistentTerminalIds()`.
    fn get_persistent_terminal_ids(&self) -> Vec<i32> {
        get_persistent_terminal_ids(self.os.as_ref())
    }
}

#[cfg(test)]
mod tests;
