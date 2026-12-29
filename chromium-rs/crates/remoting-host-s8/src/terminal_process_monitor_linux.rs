// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/terminal_process_monitor_linux.h` and `.cc`.
//!
//! The monitor polls `/proc` every 200 ms, and reports whether the shell has a
//! child process, and the name of the process that runs. Its sequence of work
//! is a `TaskQueue` of `chromium-base`, which is single-threaded. The C++
//! posts the `/proc` reads to a thread pool, and the reply comes back to the
//! sequence. Here the reads run as a task on the queue, and the result is
//! handled by the next task, so the order and the replies are the same, but
//! the reads do not run on another thread.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::strings::string_to_int;
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::TimeDelta;

/// `base::ProcessId`.
pub type ProcessId = i32;

/// How often the shell process is polled.
const POLLING_INTERVAL: TimeDelta = TimeDelta::from_millis(200);

/// The whitespace of `base::kWhitespaceASCII`, which splits the children list.
const WHITESPACE_ASCII: &[u8] = b" \t\n\x0B\x0C\r";

/// `TerminalProcessMonitorLinux::ProcessCheckResult`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProcessCheckResult {
    /// True if the shell has a child process.
    pub is_active: bool,
    /// The name of the shell, or of the child that runs, if it could be read.
    pub process_name: Option<String>,
}

/// `TerminalProcessMonitorLinux::ProcessInfoCallback`: receives whether the
/// process is active, and its name.
pub type ProcessInfoCallback = Box<dyn FnMut(bool, Option<&str>)>;

/// The state of a monitor. The weak references of the queued tasks are
/// invalidated by a new generation, as `weak_factory_.InvalidateWeakPtrs()`.
struct MonitorState {
    shell_pid: ProcessId,
    polling_task_runner: TaskQueue,
    callback: RefCell<Option<ProcessInfoCallback>>,
    last_reported_result: RefCell<Option<ProcessCheckResult>>,
    is_check_pending: Cell<bool>,
    timer: Cell<Option<TaskId>>,
    generation: Cell<u64>,
}

/// `TerminalProcessMonitorLinux`: watches the child processes of a shell.
pub struct TerminalProcessMonitorLinux {
    state: Rc<MonitorState>,
}

impl TerminalProcessMonitorLinux {
    /// Creates a monitor for `shell_pid`, which reports to `callback`. `None`
    /// means there is no callback, and the monitor does nothing.
    pub fn new(
        shell_pid: ProcessId,
        callback: Option<ProcessInfoCallback>,
        polling_task_runner: TaskQueue,
    ) -> Self {
        Self {
            state: Rc::new(MonitorState {
                shell_pid,
                polling_task_runner,
                callback: RefCell::new(callback),
                last_reported_result: RefCell::new(None),
                is_check_pending: Cell::new(false),
                timer: Cell::new(None),
                generation: Cell::new(0),
            }),
        }
    }

    /// Starts periodic polling of the shell process state. An immediate check
    /// is posted to report the initial state as soon as possible.
    pub fn start_polling(&mut self) {
        if self.state.callback.borrow().is_none() {
            return;
        }
        self.state.last_reported_result.borrow_mut().take();
        self.state.start_timer();
        self.state.poll_process();
    }

    /// Stops periodic polling and cancels any pending callbacks.
    pub fn stop_polling(&mut self) {
        self.state.stop_polling();
    }
}

impl Drop for TerminalProcessMonitorLinux {
    fn drop(&mut self) {
        self.stop_polling();
    }
}

impl MonitorState {
    fn start_timer(self: &Rc<Self>) {
        self.stop_timer();
        let next = self.schedule_tick();
        self.timer.set(Some(next));
    }

    fn stop_timer(&self) {
        if let Some(id) = self.timer.take() {
            self.polling_task_runner.cancel(id);
        }
    }

    /// Posts the next tick of the repeating timer. A tick polls the process.
    fn schedule_tick(self: &Rc<Self>) -> TaskId {
        let weak: Weak<Self> = Rc::downgrade(self);
        let generation = self.generation.get();
        self.polling_task_runner
            .post_delayed(POLLING_INTERVAL, move || {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                if state.generation.get() != generation {
                    return;
                }
                let next = state.schedule_tick();
                state.timer.set(Some(next));
                state.poll_process();
            })
    }

    fn stop_polling(&self) {
        self.stop_timer();
        self.is_check_pending.set(false);
        self.generation.set(self.generation.get() + 1);
    }

    fn poll_process(self: &Rc<Self>) {
        if self.is_check_pending.get() {
            return;
        }
        self.is_check_pending.set(true);

        let shell_pid = self.shell_pid;
        let weak: Weak<Self> = Rc::downgrade(self);
        let generation = self.generation.get();
        self.polling_task_runner.post(move || {
            // The reads run first, as the work does in C++. The reply is then
            // delivered only if the monitor has not been stopped since.
            let result = get_process_state(shell_pid);
            let Some(state) = weak.upgrade() else {
                return;
            };
            if state.generation.get() == generation {
                state.on_process_checked(result);
            }
        });
    }

    fn on_process_checked(&self, result: ProcessCheckResult) {
        self.is_check_pending.set(false);

        // Report the process info if this is the first report, if the process
        // activity has changed, or if the title has changed.
        let changed = self.last_reported_result.borrow().as_ref() != Some(&result);
        if changed {
            if let Some(callback) = self.callback.borrow_mut().as_mut() {
                callback(result.is_active, result.process_name.as_deref());
            }
            *self.last_reported_result.borrow_mut() = Some(result);
        }
    }
}

/// `SanitizeProcessName()`: trims the name, and returns `None` if it is empty,
/// or is not UTF-8 without non-characters. ASCII control characters become
/// `?`.
fn sanitize_process_name(raw_process_name: &[u8]) -> Option<String> {
    // base::TRIM_ALL on the ASCII whitespace of base::kWhitespaceASCII.
    let is_whitespace = |b: &u8| WHITESPACE_ASCII.contains(b);
    let start = raw_process_name.iter().position(|b| !is_whitespace(b))?;
    let end = raw_process_name
        .iter()
        .rposition(|b| !is_whitespace(b))?
        .checked_add(1)?;
    let trimmed = raw_process_name.get(start..end)?;
    if !chromium_base::strings::is_string_utf8(trimmed) {
        return None;
    }
    let sanitized: Vec<u8> = trimmed
        .iter()
        .map(|&b| if b <= 0x1f || b == 0x7f { b'?' } else { b })
        .collect();
    String::from_utf8(sanitized).ok()
}

/// `GetProcessName()`: the name in `/proc/<pid>/comm`.
fn get_process_name(pid: ProcessId) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    let comm_path = format!("/proc/{pid}/comm");
    let comm_content = std::fs::read(comm_path).ok()?;
    sanitize_process_name(&comm_content)
}

/// `GetProcessState()`: whether the shell has a child, and the name of the
/// last child that is listed, or else of the shell.
fn get_process_state(shell_pid: ProcessId) -> ProcessCheckResult {
    if shell_pid <= 0 {
        return ProcessCheckResult::default();
    }

    let shell_name = get_process_name(shell_pid);
    let children_path = format!("/proc/{shell_pid}/task/{shell_pid}/children");
    let Ok(children_content) = std::fs::read(children_path) else {
        return ProcessCheckResult {
            is_active: false,
            process_name: shell_name,
        };
    };

    // If long-running processes are launched in the background, multiple child
    // PIDs may be present. The list is read in reverse, so the most recently
    // spawned child is inspected first.
    let child_pids = children_content
        .split(|b| WHITESPACE_ASCII.contains(b))
        .filter(|token| !token.is_empty());
    for child_pid_bytes in child_pids.rev() {
        let child_pid: Option<ProcessId> = std::str::from_utf8(child_pid_bytes)
            .ok()
            .and_then(string_to_int::<ProcessId>);
        let Some(child_pid) = child_pid.filter(|&pid| pid > 0) else {
            continue;
        };
        return ProcessCheckResult {
            is_active: true,
            process_name: get_process_name(child_pid),
        };
    }

    ProcessCheckResult {
        is_active: false,
        process_name: shell_name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::Duration;

    type Reports = Rc<RefCell<Vec<(bool, Option<String>)>>>;

    /// A callback that records every report.
    fn recording_callback(reports: &Reports) -> Option<ProcessInfoCallback> {
        let reports = reports.clone();
        Some(Box::new(move |is_active, name: Option<&str>| {
            reports
                .borrow_mut()
                .push((is_active, name.map(str::to_owned)));
        }))
    }

    fn new_reports() -> Reports {
        Rc::new(RefCell::new(Vec::new()))
    }

    fn monitor(
        shell_pid: ProcessId,
        reports: &Reports,
        queue: &TaskQueue,
    ) -> TerminalProcessMonitorLinux {
        TerminalProcessMonitorLinux::new(shell_pid, recording_callback(reports), queue.clone())
    }

    #[test]
    fn reports_initial_state_on_start_with_invalid_pid() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(0, &reports, &queue);

        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_millis(250));
        monitor.stop_polling();

        assert_eq!(*reports.borrow(), vec![(false, None)]);
    }

    #[test]
    fn reports_current_process_state() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(
            i32::try_from(std::process::id()).unwrap_or(0),
            &reports,
            &queue,
        );

        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_millis(250));
        monitor.stop_polling();

        let reports = reports.borrow();
        assert_eq!(reports.len(), 1);
        assert!(reports.first().is_some_and(|(_, name)| name.is_some()));
    }

    #[test]
    fn deduplicates_unchanged_polling_results() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(0, &reports, &queue);

        // Despite 10 polling intervals (2 seconds), the callback must be
        // invoked only once.
        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_secs(2));
        monitor.stop_polling();

        assert_eq!(reports.borrow().len(), 1);
    }

    #[test]
    fn stops_polling_on_stop() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(0, &reports, &queue);

        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_millis(250));
        monitor.stop_polling();

        // Fast forward by 5 more seconds: no additional callbacks may fire.
        queue.fast_forward_by(TimeDelta::from_secs(5));
        assert_eq!(reports.borrow().len(), 1);
        assert_eq!(queue.pending_count(), 0);
    }

    #[test]
    fn destruction_while_polling_does_not_crash() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(0, &reports, &queue);

        monitor.start_polling();
        // Destroy the monitor before the background task completes.
        drop(monitor);

        // Fast forward to run the queued tasks: no callback may run.
        queue.fast_forward_by(TimeDelta::from_secs(1));
        assert!(reports.borrow().is_empty());
    }

    #[test]
    fn restart_monitor_resends_initial_state() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut monitor = monitor(0, &reports, &queue);

        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_millis(250));
        monitor.stop_polling();
        assert_eq!(reports.borrow().len(), 1);

        // The second start receives the initial report again.
        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_millis(250));
        monitor.stop_polling();
        assert_eq!(reports.borrow().len(), 2);
    }

    #[test]
    fn safe_with_null_callback() {
        let queue = TaskQueue::default();
        let mut monitor = TerminalProcessMonitorLinux::new(0, None, queue.clone());

        monitor.start_polling();
        queue.fast_forward_by(TimeDelta::from_secs(1));
        monitor.stop_polling();
        assert_eq!(queue.pending_count(), 0);
    }

    /// Starts a shell that runs `script`, with its stdin piped. The shell runs
    /// `sleep` processes that stay alive until they are killed.
    fn spawn_shell(script: &str) -> Child {
        Command::new("sh")
            .arg("-c")
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("sh is needed for these tests")
    }

    /// The children of the main thread of `pid`.
    fn children_of(pid: u32) -> Vec<i32> {
        let path = format!("/proc/{pid}/task/{pid}/children");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .split_whitespace()
            .filter_map(|token| token.parse().ok())
            .collect()
    }

    /// Runs the queue in steps of 250 ms, with a short real wait between them,
    /// until `done` holds or the attempts run out. Returns whether it held.
    fn poll_until(
        queue: &TaskQueue,
        reports: &Reports,
        done: impl Fn(&[(bool, Option<String>)]) -> bool,
    ) -> bool {
        for _ in 0..200 {
            queue.fast_forward_by(TimeDelta::from_millis(250));
            if done(&reports.borrow()) {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// Waits until `shell` has exactly `count` children, which all run `sleep`.
    /// Between fork and exec a child still has the name of the shell, and a
    /// poll in that moment would report one change more.
    fn wait_for_sleeps(shell: &Child, count: usize) {
        for _ in 0..1000 {
            let children = children_of(shell.id());
            if children.len() == count
                && children
                    .iter()
                    .all(|&pid| get_process_name(pid).as_deref() == Some("sleep"))
            {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("the shell does not have {count} running children");
    }

    fn kill_pid(pid: i32) {
        let _ = Command::new("kill").arg(pid.to_string()).status();
    }

    /// Writes one line to the shell, so that it starts the next `sleep`.
    fn write_line(shell: &mut Child) {
        use std::io::Write;
        if let Some(stdin) = shell.stdin.as_mut() {
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
        }
    }

    #[test]
    fn reports_child_process_launch_and_exit() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut shell = spawn_shell("read line; sleep 100 & wait");
        let shell_pid = i32::try_from(shell.id()).unwrap_or(0);
        let mut monitor = monitor(shell_pid, &reports, &queue);

        monitor.start_polling();
        assert!(poll_until(&queue, &reports, |r| !r.is_empty()));
        assert_eq!(reports.borrow().first().map(|r| r.0), Some(false));

        write_line(&mut shell);
        wait_for_sleeps(&shell, 1);
        assert!(poll_until(&queue, &reports, |r| r.len() >= 2));
        assert_eq!(reports.borrow().get(1).map(|r| r.0), Some(true));

        for child in children_of(shell.id()) {
            kill_pid(child);
        }
        wait_for_sleeps(&shell, 0);
        assert!(poll_until(&queue, &reports, |r| r.len() >= 3));
        monitor.stop_polling();
        let _ = shell.wait();

        let reports = reports.borrow();
        assert_eq!(reports.len(), 3);
        assert_eq!(reports.get(2).map(|r| r.0), Some(false));
    }

    #[test]
    fn reports_multiple_children_launch_and_exit() {
        let queue = TaskQueue::default();
        let reports = new_reports();
        let mut shell = spawn_shell("read a; sleep 100 & read b; sleep 100 & wait");
        let shell_pid = i32::try_from(shell.id()).unwrap_or(0);
        let mut monitor = monitor(shell_pid, &reports, &queue);

        monitor.start_polling();
        assert!(poll_until(&queue, &reports, |r| !r.is_empty()));

        write_line(&mut shell);
        wait_for_sleeps(&shell, 1);
        assert!(poll_until(&queue, &reports, |r| r.len() >= 2));

        write_line(&mut shell);
        wait_for_sleeps(&shell, 2);
        queue.fast_forward_by(TimeDelta::from_millis(250));
        assert!(poll_until(&queue, &reports, |_| children_of(shell.id())
            .len()
            >= 2));

        // Stop the second child first: the first one is still running, so the
        // state remains active, and nothing new is reported.
        let children = children_of(shell.id());
        if let Some(&last) = children.last() {
            kill_pid(last);
        }
        wait_for_sleeps(&shell, 1);
        queue.fast_forward_by(TimeDelta::from_millis(250));
        let count_before_last_exit = reports.borrow().len();

        for child in children_of(shell.id()) {
            kill_pid(child);
        }
        wait_for_sleeps(&shell, 0);
        assert!(poll_until(&queue, &reports, |r| r.len() > count_before_last_exit));
        monitor.stop_polling();
        let _ = shell.wait();

        let reports = reports.borrow();
        assert_eq!(reports.len(), 3);
        assert_eq!(reports.first().map(|r| r.0), Some(false));
        assert_eq!(reports.get(1).map(|r| r.0), Some(true));
        assert_eq!(reports.last().map(|r| r.0), Some(false));
    }

    #[test]
    fn sanitize_process_name_trims_and_replaces_controls() {
        assert_eq!(sanitize_process_name(b"  bash\n"), Some("bash".to_owned()));
        assert_eq!(
            sanitize_process_name(b"a\x01b\x7f"),
            Some("a?b?".to_owned())
        );
        assert_eq!(sanitize_process_name(b" \x0B\x0C "), None);
        assert_eq!(sanitize_process_name(b""), None);
        assert_eq!(sanitize_process_name(&[0xff, b'a']), None);
        // A non-character, U+FFFE, is not accepted.
        assert_eq!(sanitize_process_name("a\u{FFFE}".as_bytes()), None);
        assert_eq!(
            sanitize_process_name("\u{00E9}t\u{00E9}".as_bytes()),
            Some("\u{00E9}t\u{00E9}".to_owned())
        );
    }
}
