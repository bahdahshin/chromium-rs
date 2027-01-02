// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `sandbox/linux/services/init_process_reaper.{h,cc}`.
//!
//! `CreateInitProcessReaper` forks. The parent then becomes the init process of
//! the sandbox: it reaps its children until its one natural child has exited,
//! and exits with the same status. The child continues as the sandboxed
//! process. Forking, signal handlers, socket pairs and `waitid` are not in safe
//! Rust, so they are the [`ReaperOs`] trait. The logic of the two sides is
//! here.
//!
//! The C++ parent never returns: it calls `_exit`. Here the parent gets
//! [`ReaperOutcome::Init`] with the status that it would exit with, and the
//! caller exits with it.

use std::io;

/// The information of a child that `waitid` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitedChild {
    /// `si_pid`: the process that changed state.
    pub pid: i32,
    /// True when `si_code` is `CLD_EXITED`, which is a normal exit.
    pub exited_normally: bool,
    /// `si_status`: the exit status.
    pub status: i32,
}

/// The system calls of the reaper.
pub trait ReaperOs {
    /// `socketpair(AF_UNIX, SOCK_STREAM, 0, sync_fds)`: the two ends of a pair
    /// of connected sockets.
    fn socketpair(&mut self) -> io::Result<(i32, i32)>;

    /// `close(fd)`. Returns `false` when the close failed.
    fn close(&mut self, fd: i32) -> bool;

    /// `shutdown(fd, SHUT_RD)`. Returns `false` when it failed.
    fn shutdown_read(&mut self, fd: i32) -> bool;

    /// `shutdown(fd, SHUT_WR)`. Returns `false` when it failed.
    fn shutdown_write(&mut self, fd: i32) -> bool;

    /// `fork()`: `Ok(0)` in the child, and `Ok(pid)` in the parent.
    fn fork(&mut self) -> io::Result<i32>;

    /// `sigaction(SIGCHLD, ...)` with the given handler. Returns `false` when
    /// it failed.
    fn set_sigchld_handler(&mut self, handler: fn(i32)) -> bool;

    /// `send(fd, "C", 1, MSG_NOSIGNAL)`: the number of bytes sent.
    fn send_continue(&mut self, fd: i32) -> io::Result<usize>;

    /// `read(fd, buf, 1)`: the number of bytes read, which is 0 at the end of
    /// the stream.
    fn read_one_byte(&mut self, fd: i32) -> io::Result<usize>;

    /// `waitid(P_ALL, 0, &info, WEXITED)`: the next child that has exited.
    fn wait_any_child(&mut self) -> io::Result<WaitedChild>;
}

/// The result of `CreateInitProcessReaper`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaperOutcome {
    /// The reaper could not be created (the socket pair or the fork failed).
    /// The C++ returns `false`.
    Failed,
    /// The child: the reaper is set up and the child goes on. The value is the
    /// result that the C++ returns (`true` when the parent said to continue).
    Child(bool),
    /// The parent, which is the init process now. It exits with this status,
    /// after it has reaped its child.
    Init(i32),
}

/// `DoNothingSignalHandler`: the handler of `SIGCHLD`. It does nothing, but it
/// makes `waitid` return, unlike `SIG_IGN`.
pub fn do_nothing_signal_handler(_signal: i32) {}

/// A `DPCHECK` of the C++ code: a debug-only check that a close or a shutdown
/// worked. The call itself is always made, before the check.
fn dpcheck(ok: bool, call: &str) {
    debug_assert!(ok, "DPCHECK failed: {call}");
}

/// `CreateInitProcessReaper`. `post_fork_parent_callback` runs in the parent
/// after the fork, before the child is told to continue. The C++ callback is
/// dropped in the child, which does not run it.
///
/// # Panics
///
/// Panics where the C++ CHECKs: when the `SIGCHLD` handler cannot be set, and
/// when the child cannot be told to continue. In debug builds it also panics
/// where the C++ DPCHECKs a close or a shutdown that fails.
pub fn create_init_process_reaper<O: ReaperOs>(
    os: &mut O,
    post_fork_parent_callback: Option<Box<dyn FnOnce()>>,
) -> ReaperOutcome {
    let sync_fds = match os.socketpair() {
        Ok(fds) => fds,
        // PLOG(ERROR): "Failed to create socketpair".
        Err(_) => return ReaperOutcome::Failed,
    };
    let (sync_fd0, sync_fd1) = sync_fds;

    let child_pid = match os.fork() {
        Ok(pid) => pid,
        Err(_) => {
            // DPCHECK(!close_ret) on each close of the pair, and then false.
            let closed = os.close(sync_fd0);
            dpcheck(closed, "close");
            let closed = os.close(sync_fd1);
            dpcheck(closed, "close");
            return ReaperOutcome::Failed;
        }
    };

    if child_pid != 0 {
        // In the parent, which takes the role of an init process.
        //
        // The disposition of SIGCHLD cannot be SIG_IGN, or wait() returns only
        // when all the children are dead. Init must reap the children as they
        // come.
        assert!(
            os.set_sigchld_handler(do_nothing_signal_handler),
            "CHECK failed: sigaction(SIGCHLD)"
        );

        let closed = os.close(sync_fd0);
        dpcheck(closed, "close");
        let shut = os.shutdown_read(sync_fd1);
        dpcheck(shut, "shutdown");
        if let Some(callback) = post_fork_parent_callback {
            callback();
        }

        // Tell the child to continue.
        let sent = os.send_continue(sync_fd1);
        assert!(
            matches!(sent, Ok(1)),
            "CHECK failed: send of the continue byte"
        );
        let closed = os.close(sync_fd1);
        dpcheck(closed, "close");

        // Wait until the one natural child has been reaped.
        loop {
            let info = match os.wait_any_child() {
                Ok(info) => info,
                // waitid failed: _exit(1).
                Err(_) => return ReaperOutcome::Init(1),
            };
            if info.pid == child_pid {
                // Exit with the status of the child. Exit with 0 when it was
                // killed by a signal.
                let exit_code = if info.exited_normally { info.status } else { 0 };
                return ReaperOutcome::Init(exit_code);
            }
        }
    }

    // In the child. The child waits until the parent has run the callback.
    // The callback is dropped here, without running.
    drop(post_fork_parent_callback);
    let closed = os.close(sync_fd1);
    dpcheck(closed, "close");
    let shut = os.shutdown_write(sync_fd0);
    dpcheck(shut, "shutdown");
    let read = os.read_one_byte(sync_fd0);
    let closed = os.close(sync_fd0);
    dpcheck(closed, "close");
    ReaperOutcome::Child(matches!(read, Ok(1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A fake operating system that records the calls, and gives the answers
    /// that the test sets.
    #[derive(Default)]
    struct FakeOs {
        calls: Vec<String>,
        socketpair_fails: bool,
        fork_fails: bool,
        fork_result: i32,
        close_fails: bool,
        sigchld_ok: bool,
        send_result: usize,
        read_result: usize,
        waited: Vec<WaitedChild>,
        installed_handler: Option<fn(i32)>,
    }

    impl FakeOs {
        fn new() -> Self {
            FakeOs {
                sigchld_ok: true,
                send_result: 1,
                read_result: 1,
                ..FakeOs::default()
            }
        }
    }

    impl ReaperOs for FakeOs {
        fn socketpair(&mut self) -> io::Result<(i32, i32)> {
            self.calls.push("socketpair".into());
            if self.socketpair_fails {
                return Err(io::Error::other("socketpair failed"));
            }
            Ok((10, 11))
        }
        fn close(&mut self, fd: i32) -> bool {
            self.calls.push(format!("close {fd}"));
            !self.close_fails
        }
        fn shutdown_read(&mut self, fd: i32) -> bool {
            self.calls.push(format!("shutdown_read {fd}"));
            true
        }
        fn shutdown_write(&mut self, fd: i32) -> bool {
            self.calls.push(format!("shutdown_write {fd}"));
            true
        }
        fn fork(&mut self) -> io::Result<i32> {
            self.calls.push("fork".into());
            if self.fork_fails {
                return Err(io::Error::other("fork failed"));
            }
            Ok(self.fork_result)
        }
        fn set_sigchld_handler(&mut self, handler: fn(i32)) -> bool {
            self.calls.push("sigchld".into());
            self.installed_handler = Some(handler);
            self.sigchld_ok
        }
        fn send_continue(&mut self, fd: i32) -> io::Result<usize> {
            self.calls.push(format!("send {fd}"));
            Ok(self.send_result)
        }
        fn read_one_byte(&mut self, fd: i32) -> io::Result<usize> {
            self.calls.push(format!("read {fd}"));
            Ok(self.read_result)
        }
        fn wait_any_child(&mut self) -> io::Result<WaitedChild> {
            self.calls.push("wait".into());
            if self.waited.is_empty() {
                return Err(io::Error::other("no child"));
            }
            Ok(self.waited.remove(0))
        }
    }

    #[test]
    fn socketpair_failure_returns_failed() {
        let mut os = FakeOs::new();
        os.socketpair_fails = true;
        assert_eq!(
            create_init_process_reaper(&mut os, None),
            ReaperOutcome::Failed
        );
        assert_eq!(os.calls, vec!["socketpair"]);
    }

    #[test]
    fn fork_failure_closes_both_ends_and_returns_failed() {
        let mut os = FakeOs::new();
        os.fork_fails = true;
        assert_eq!(
            create_init_process_reaper(&mut os, None),
            ReaperOutcome::Failed
        );
        assert_eq!(os.calls, vec!["socketpair", "fork", "close 10", "close 11"]);
    }

    #[test]
    fn child_continues_when_the_parent_sends_the_byte() {
        let mut os = FakeOs::new();
        os.fork_result = 0;
        os.read_result = 1;
        let ran = Rc::new(RefCell::new(false));
        let callback_ran = Rc::clone(&ran);
        let outcome = create_init_process_reaper(
            &mut os,
            Some(Box::new(move || *callback_ran.borrow_mut() = true)),
        );
        assert_eq!(outcome, ReaperOutcome::Child(true));
        // The child does not run the callback of the parent.
        assert!(!*ran.borrow());
        assert_eq!(
            os.calls,
            vec![
                "socketpair",
                "fork",
                "close 11",
                "shutdown_write 10",
                "read 10",
                "close 10"
            ]
        );
    }

    #[test]
    fn child_fails_when_the_stream_ends_without_a_byte() {
        let mut os = FakeOs::new();
        os.fork_result = 0;
        os.read_result = 0;
        assert_eq!(
            create_init_process_reaper(&mut os, None),
            ReaperOutcome::Child(false)
        );
    }

    #[test]
    fn parent_reaps_until_its_child_and_exits_with_its_status() {
        let mut os = FakeOs::new();
        os.fork_result = 77;
        // First another child exits, then the natural child.
        os.waited = vec![
            WaitedChild {
                pid: 5,
                exited_normally: true,
                status: 3,
            },
            WaitedChild {
                pid: 77,
                exited_normally: true,
                status: 9,
            },
        ];
        let ran = Rc::new(RefCell::new(0));
        let callback_ran = Rc::clone(&ran);
        let outcome = create_init_process_reaper(
            &mut os,
            Some(Box::new(move || *callback_ran.borrow_mut() += 1)),
        );
        assert_eq!(outcome, ReaperOutcome::Init(9));
        assert_eq!(*ran.borrow(), 1);
        assert!(os.installed_handler.is_some());
        assert_eq!(
            os.calls,
            vec![
                "socketpair",
                "fork",
                "sigchld",
                "close 10",
                "shutdown_read 11",
                "send 11",
                "close 11",
                "wait",
                "wait"
            ]
        );
    }

    #[test]
    fn parent_exits_with_zero_when_the_child_was_killed() {
        let mut os = FakeOs::new();
        os.fork_result = 77;
        os.waited = vec![WaitedChild {
            pid: 77,
            exited_normally: false,
            status: 11,
        }];
        assert_eq!(
            create_init_process_reaper(&mut os, None),
            ReaperOutcome::Init(0)
        );
    }

    #[test]
    fn parent_exits_with_one_when_waiting_fails() {
        let mut os = FakeOs::new();
        os.fork_result = 77;
        assert_eq!(
            create_init_process_reaper(&mut os, None),
            ReaperOutcome::Init(1)
        );
    }

    #[test]
    #[should_panic(expected = "sigaction")]
    fn parent_panics_when_the_sigchld_handler_cannot_be_set() {
        let mut os = FakeOs::new();
        os.fork_result = 77;
        os.sigchld_ok = false;
        let _ = create_init_process_reaper(&mut os, None);
    }

    /// The DPCHECK on a close is debug-only, so the test runs in debug builds.
    /// The close is still made, and the fake records it before the check.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "DPCHECK failed: close")]
    fn failed_close_in_the_child_is_a_debug_check() {
        let mut os = FakeOs::new();
        os.fork_result = 0;
        os.close_fails = true;
        let _ = create_init_process_reaper(&mut os, None);
    }

    #[test]
    fn do_nothing_handler_does_nothing() {
        do_nothing_signal_handler(17);
    }
}
