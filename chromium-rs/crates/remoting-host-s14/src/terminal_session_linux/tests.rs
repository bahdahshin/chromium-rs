// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `terminal_session_linux.cc`. The C++ has no unit test for this file,
//! so the expected values were derived from the C++ code. The operating system
//! is a fake, which records the calls and returns the values that the test sets.

use super::*;
use std::cell::Cell;
use std::collections::VecDeque;
use std::fs::File;

/// A child process of the fake.
struct FakeProcess;

impl ChildProcess for FakeProcess {}

/// The fake operating system.
#[derive(Default)]
struct FakeOs {
    /// Whether tmx2 exists.
    tmx2_exists: Cell<bool>,
    /// The output of a command, by a word of its arguments.
    app_outputs: RefCell<Vec<(String, Vec<u8>)>>,
    launches: RefCell<Vec<Vec<String>>>,
    launch_fails: Cell<bool>,
    remapped_fds: RefCell<Vec<i32>>,
    environment: RefCell<Vec<(String, String)>>,
    session_leader_calls: Cell<u32>,
    processes_ensured: Cell<u32>,
    processes_terminated: Cell<u32>,
    pty_open_error: Cell<Option<i32>>,
    reads: RefCell<VecDeque<io::Result<Vec<u8>>>>,
    writes: RefCell<Vec<Vec<u8>>>,
    window_sizes: RefCell<Vec<(u16, u16)>>,
    watch: RefCell<Option<Rc<dyn Fn()>>>,
}

impl FakeOs {
    fn with_tmx2() -> Rc<Self> {
        let os = Self::default();
        os.tmx2_exists.set(true);
        Rc::new(os)
    }

    fn set_app_output(&self, word: &str, output: &[u8]) {
        let mut outputs = self.app_outputs.borrow_mut();
        outputs.retain(|(existing, _)| existing != word);
        outputs.push((word.to_string(), output.to_vec()));
    }

    fn push_read(&self, data: &[u8]) {
        self.reads.borrow_mut().push_back(Ok(data.to_vec()));
    }

    fn push_end_of_stream(&self) {
        self.reads.borrow_mut().push_back(Ok(Vec::new()));
    }

    /// Calls the readable callback of the watch, as the event loop does.
    fn fire_readable(&self) {
        let callback = self.watch.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    }
}

fn dev_null() -> OwnedFd {
    match File::open("/dev/null") {
        Ok(file) => OwnedFd::from(file),
        Err(error) => panic!("cannot open /dev/null: {error}"),
    }
}

impl TerminalOs for FakeOs {
    fn path_exists(&self, path: &str) -> bool {
        self.tmx2_exists.get() && path == TMX2_PATH
    }

    fn home_dir(&self) -> Option<String> {
        Some("/home/test".to_string())
    }

    fn launch_process(
        &self,
        args: &[String],
        options: &LaunchOptions<'_>,
    ) -> Option<Box<dyn ChildProcess>> {
        self.launches.borrow_mut().push(args.to_vec());
        self.remapped_fds
            .borrow_mut()
            .extend(options.fds_to_remap.iter().map(|(_, target)| *target));
        self.environment
            .borrow_mut()
            .extend(options.environment.iter().cloned());
        // The child runs the delegate after fork(), before exec().
        if let Some(delegate) = options.pre_exec_delegate {
            delegate.run_async_safe();
        }
        if self.launch_fails.get() {
            return None;
        }
        Some(Box::new(FakeProcess))
    }

    fn get_app_output(&self, args: &[String]) -> Option<Vec<u8>> {
        let outputs = self.app_outputs.borrow();
        outputs
            .iter()
            .find(|(word, _)| args.iter().any(|arg| arg == word))
            .map(|(_, output)| output.clone())
    }

    fn ensure_process_terminated(&self, _process: Box<dyn ChildProcess>) {
        self.processes_ensured.set(self.processes_ensured.get() + 1);
    }

    fn terminate_process(&self, _process: Box<dyn ChildProcess>) {
        self.processes_terminated
            .set(self.processes_terminated.get() + 1);
    }

    fn posix_openpt(&self) -> Result<OwnedFd, i32> {
        match self.pty_open_error.get() {
            Some(errno) => Err(errno),
            None => Ok(dev_null()),
        }
    }

    fn grantpt(&self, _pty: BorrowedFd<'_>) -> Result<(), i32> {
        Ok(())
    }

    fn unlockpt(&self, _pty: BorrowedFd<'_>) -> Result<(), i32> {
        Ok(())
    }

    fn ptsname(&self, _pty: BorrowedFd<'_>) -> Result<String, i32> {
        Ok("/dev/pts/0".to_string())
    }

    fn open_subsidiary(&self, _name: &str) -> Result<OwnedFd, i32> {
        Ok(dev_null())
    }

    fn set_utf8_input(&self, _subsidiary: BorrowedFd<'_>) {}

    fn become_session_leader_with_terminal(&self) {
        self.session_leader_calls
            .set(self.session_leader_calls.get() + 1);
    }

    fn write(&self, _fd: BorrowedFd<'_>, data: &[u8]) -> io::Result<usize> {
        self.writes.borrow_mut().push(data.to_vec());
        Ok(data.len())
    }

    fn read(&self, _fd: BorrowedFd<'_>, buffer: &mut [u8]) -> io::Result<usize> {
        let next = self.reads.borrow_mut().pop_front();
        match next {
            // The end of the stream is an empty read.
            None => Ok(0),
            Some(Err(error)) => Err(error),
            Some(Ok(data)) => {
                let count = data.len().min(buffer.len());
                buffer[..count].copy_from_slice(&data[..count]);
                Ok(count)
            }
        }
    }

    fn set_window_size(&self, _fd: BorrowedFd<'_>, columns: u16, rows: u16) -> io::Result<()> {
        self.window_sizes.borrow_mut().push((columns, rows));
        Ok(())
    }

    fn watch_readable(&self, _fd: BorrowedFd<'_>, on_readable: Box<dyn Fn()>) -> Box<dyn Any> {
        *self.watch.borrow_mut() = Some(Rc::from(on_readable));
        Box::new(())
    }
}

/// The error of a result that is expected to fail. The success value need not
/// be printable, unlike with `expect_err`.
fn expect_error<T>(result: Result<T, TerminalError>) -> TerminalError {
    match result {
        Err(error) => error,
        Ok(_) => panic!("expected an error"),
    }
}

/// The outcome of a start callback.
type StartOutcome = Rc<RefCell<Option<Result<(), TerminalError>>>>;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

#[test]
fn scrollback_is_crlf_and_trailing_newlines_are_removed() {
    let os = FakeOs::with_tmx2();
    os.set_app_output("capture-pane", b"a\nb\r\nc\n\n");
    assert_eq!(get_tmux_scrollback(os.as_ref(), 1), b"a\r\nb\r\nc");

    os.set_app_output("capture-pane", b"\n\r\n");
    assert_eq!(get_tmux_scrollback(os.as_ref(), 1), b"");
}

#[test]
fn scrollback_is_empty_without_tmx2_or_output() {
    let os = FakeOs::with_tmx2();
    assert_eq!(get_tmux_scrollback(os.as_ref(), 1), b"");
    let missing = FakeOs::default();
    missing.set_app_output("capture-pane", b"a\n");
    assert_eq!(get_tmux_scrollback(&missing, 1), b"");
}

#[test]
fn pane_shell_pid_is_parsed() {
    let os = FakeOs::with_tmx2();
    os.set_app_output("display-message", b" 1234\n");
    assert_eq!(get_tmux_pane_shell_pid(os.as_ref(), 1), Some(1234));

    os.set_app_output("display-message", b"0\n");
    assert_eq!(get_tmux_pane_shell_pid(os.as_ref(), 1), None);
    os.set_app_output("display-message", b"-5\n");
    assert_eq!(get_tmux_pane_shell_pid(os.as_ref(), 1), None);
    os.set_app_output("display-message", b"abc\n");
    assert_eq!(get_tmux_pane_shell_pid(os.as_ref(), 1), None);
}

#[test]
fn persistent_ids_are_parsed() {
    let os = FakeOs::with_tmx2();
    os.set_app_output(
        "list-sessions",
        b"chrome-remote-desktop-10\nother\n  chrome-remote-desktop-20 \n\n\
          chrome-remote-desktop-x\n",
    );
    assert_eq!(get_persistent_terminal_ids(os.as_ref()), vec![10, 20]);
}

#[test]
fn persistent_ids_are_empty_without_tmx2() {
    let os = FakeOs::default();
    os.set_app_output("list-sessions", b"chrome-remote-desktop-10\n");
    assert!(get_persistent_terminal_ids(&os).is_empty());
}

#[test]
fn kill_tmux_session_kills_and_waits() {
    let os = FakeOs::with_tmx2();
    kill_tmux_session(os.as_ref(), 7);
    assert_eq!(
        *os.launches.borrow(),
        vec![strings(&[
            TMX2_PATH,
            "-L",
            TMUX_SOCKET_NAME,
            "kill-session",
            "-t",
            "chrome-remote-desktop-7",
        ])]
    );
    assert_eq!(os.processes_ensured.get(), 1);
}

#[test]
fn launch_shell_process_builds_the_tmux_command() {
    let os = FakeOs::with_tmx2();
    let result = launch_shell_process(os.as_ref(), 3, dev_null());
    assert!(result.is_ok());

    let launches = os.launches.borrow();
    let command = launches.first().expect("one launch");
    assert_eq!(
        command.get(..6).unwrap_or_default(),
        strings(&[TMX2_PATH, "-u", "-f", "/dev/null", "-L", TMUX_SOCKET_NAME])
    );
    assert_eq!(
        command.get(6..11).unwrap_or_default(),
        strings(&[
            "set-option",
            "-g",
            "default-terminal",
            "xterm-256color",
            ";"
        ])
    );
    let session = command
        .windows(2)
        .any(|pair| pair == strings(&["-s", "chrome-remote-desktop-3"]));
    assert!(session);
    assert!(command.contains(&"CRD_TERMINAL_ID=3".to_string()));
    assert!(command.contains(&"CLI_GRAPHICS=iterm2".to_string()));
    assert_eq!(command.last().map(String::as_str), Some(";"));

    // stdin, stdout and stderr are the subsidiary end.
    assert_eq!(*os.remapped_fds.borrow(), vec![0, 1, 2]);
    assert_eq!(
        *os.environment.borrow(),
        vec![("TERM".to_string(), "xterm-256color".to_string())]
    );
    // The child became a session leader, through the pre-exec delegate.
    assert_eq!(os.session_leader_calls.get(), 1);
}

#[test]
fn launch_shell_process_without_tmx2_is_an_error() {
    let os = FakeOs::default();
    let error = expect_error(launch_shell_process(&os, 1, dev_null()));
    assert_eq!(error.reason, Reason::TmuxMissing);
    assert_eq!(
        error.message,
        "/usr/bin/tmx2 not found. Cannot launch terminal session."
    );
    assert!(os.launches.borrow().is_empty());
}

#[test]
fn launch_shell_process_reports_a_failed_launch() {
    let os = FakeOs::with_tmx2();
    os.launch_fails.set(true);
    let error = expect_error(launch_shell_process(os.as_ref(), 1, dev_null()));
    assert_eq!(error.reason, Reason::LaunchFailed);
    assert_eq!(error.message, "Failed to launch terminal shell process");
}

#[test]
fn start_reports_pty_error_with_the_system_error() {
    let os = FakeOs::with_tmx2();
    os.pty_open_error.set(Some(2));
    let outcome: StartOutcome = Rc::default();
    let sink = outcome.clone();
    let mut session = TerminalSessionLinux::new(
        os.clone(),
        TaskQueue::default(),
        Rc::new(|_: i32, _: &[u8]| {}),
        Rc::new(|_: i32| {}),
        Rc::new(|_: i32, _: bool, _: &[u8]| {}),
        1,
    );
    session.start(Box::new(move |result| *sink.borrow_mut() = Some(result)));
    let result = outcome.borrow_mut().take();
    let error = expect_error(result.expect("start completed"));
    assert_eq!(error.reason, Reason::PtyError);
    assert_eq!(error.system_error_code, Some(2));
    assert_eq!(
        error.message,
        "posix_openpt failed: No such file or directory (2)"
    );
    assert!(os.launches.borrow().is_empty());
}

/// Records the callbacks of a session.
#[derive(Default)]
struct Recorded {
    outputs: Outputs,
    exits: Rc<RefCell<Vec<i32>>>,
}

/// The output of a session, as the terminal ID and the bytes of each call.
type Outputs = Rc<RefCell<Vec<(i32, Vec<u8>)>>>;

fn session_with(os: &Rc<FakeOs>, queue: &TaskQueue, recorded: &Recorded) -> TerminalSessionLinux {
    let outputs = recorded.outputs.clone();
    let exits = recorded.exits.clone();
    let dyn_os: Rc<dyn TerminalOs> = os.clone();
    TerminalSessionLinux::new(
        dyn_os,
        queue.clone(),
        Rc::new(move |id: i32, data: &[u8]| outputs.borrow_mut().push((id, data.to_vec()))),
        Rc::new(move |id: i32| exits.borrow_mut().push(id)),
        Rc::new(|_: i32, _: bool, _: &[u8]| {}),
        3,
    )
}

#[test]
fn session_runs_the_shell_and_relays_its_output() {
    let os = FakeOs::with_tmx2();
    os.set_app_output("capture-pane", b"old\n");
    let queue = TaskQueue::default();
    let recorded = Recorded::default();
    let mut session = session_with(&os, &queue, &recorded);

    let started: StartOutcome = Rc::default();
    let sink = started.clone();
    session.start(Box::new(move |result| *sink.borrow_mut() = Some(result)));
    queue.run_until_idle();

    // The start callback runs once the process is launched, before the scrollback.
    assert_eq!(*started.borrow(), Some(Ok(())));
    assert_eq!(*recorded.outputs.borrow(), vec![(3, b"old".to_vec())]);
    assert_eq!(os.session_leader_calls.get(), 1);

    // Live output is relayed as it is read.
    os.push_read(b"hello");
    os.fire_readable();
    assert_eq!(
        recorded.outputs.borrow().last(),
        Some(&(3, b"hello".to_vec()))
    );

    // The device attribute query is answered by the host, and removed from the
    // output.
    os.push_read(b"x\x1b[c\x1b[>c\x1b[>qy");
    os.fire_readable();
    assert_eq!(recorded.outputs.borrow().last(), Some(&(3, b"xy".to_vec())));
    queue.run_until_idle();
    let writes = os.writes.borrow().clone();
    assert!(writes.contains(&TMUX_DEVICE_ATTRIBUTES_REPLY.to_vec()));

    // Input is written to the PTY, in the order it was given.
    session.write(b"ls\n");
    queue.run_until_idle();
    assert!(os.writes.borrow().contains(&b"ls\n".to_vec()));

    // The size is truncated to 16 bits, as in struct winsize.
    session.resize(65536 + 80, 24);
    assert_eq!(*os.window_sizes.borrow(), vec![(80, 24)]);

    // The end of the stream runs the exit callback once.
    os.push_end_of_stream();
    os.fire_readable();
    assert_eq!(*recorded.exits.borrow(), vec![3]);

    // Terminating kills the tmux session, and stops the shell process.
    session.terminate();
    queue.run_until_idle();
    assert_eq!(os.processes_terminated.get(), 1);
    assert_eq!(os.processes_ensured.get(), 1);

    // Input after terminate is dropped.
    let before = os.writes.borrow().len();
    session.write(b"after");
    queue.run_until_idle();
    assert_eq!(os.writes.borrow().len(), before);
}

#[test]
fn session_reports_a_failed_launch_and_does_not_run_the_callback_twice() {
    let os = FakeOs::with_tmx2();
    os.launch_fails.set(true);
    let queue = TaskQueue::default();
    let recorded = Recorded::default();
    let mut session = session_with(&os, &queue, &recorded);

    let started: Rc<RefCell<Vec<Result<(), TerminalError>>>> = Rc::default();
    let sink = started.clone();
    session.start(Box::new(move |result| sink.borrow_mut().push(result)));
    queue.run_until_idle();

    let outcomes = started.borrow();
    assert_eq!(outcomes.len(), 1);
    assert_eq!(
        outcomes
            .first()
            .and_then(|r| r.as_ref().err())
            .map(|e| e.reason),
        Some(Reason::LaunchFailed)
    );
    assert!(recorded.exits.borrow().is_empty());
}
