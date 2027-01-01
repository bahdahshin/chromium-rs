// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/process_proxy/process_proxy.h` and `.cc`.
//!
//! The operating system calls (pseudo-terminals, launching a process, the
//! process itself, random ids) are traits, which the caller supplies:
//! [`ProcessSystem`], [`PtyMaster`], [`PtySlave`] and [`ChildProcess`]. All
//! logic around them is here.
//!
//! The C++ posts the output callback to a task runner, and writes on a thread
//! pool. Here the output callback runs as soon as the watcher reads the output,
//! on the thread that polls the proxy, and a write runs on the calling thread
//! before `write` returns. The owner of the proxy decides when to run its own
//! queue of output; see `ProcessProxyRegistry`.

use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use crate::process_output_watcher::{
    OutputSource, ProcessOutputCallback, ProcessOutputType, ProcessOutputWatcher,
};

/// `ProcessProxy::OutputCallback`.
pub type OutputCallback = ProcessOutputCallback;

/// The master end of a pseudo terminal.
pub trait PtyMaster {
    /// Writes all of `data` to the process. `WriteFileDescriptor` in C++.
    fn write_all(&mut self, data: &[u8]) -> io::Result<()>;

    /// `ioctl(TIOCSWINSZ)` with the number of rows and columns.
    fn set_window_size(&mut self, rows: u16, columns: u16) -> io::Result<()>;

    /// `dup(2)`: a second handle to the master that the output watcher reads.
    fn duplicate_for_reading(&self) -> io::Result<Box<dyn OutputSource>>;
}

/// The slave end of a pseudo terminal. It is closed when it is dropped.
pub trait PtySlave {}

/// A process that runs on a pseudo terminal.
pub trait ChildProcess {
    /// `Process::Pid()`.
    fn pid(&self) -> i32;

    /// `Process::Terminate(0, false)`.
    fn terminate(&mut self);

    /// `base::EnsureProcessTerminated`: waits until the process has gone.
    fn ensure_terminated(&mut self);
}

/// The operating system side of `ProcessProxy`.
pub trait ProcessSystem {
    /// Creates a master and a slave end of a pseudo terminal, with the slave
    /// set to UTF-8 input. Returns `None` if either cannot be created.
    fn create_pseudo_terminal(&mut self) -> Option<(Box<dyn PtyMaster>, Box<dyn PtySlave>)>;

    /// Starts `cmdline` with standard input, output and error on `slave`, as
    /// its controlling terminal, with `options`. Returns `None` if it did not
    /// start.
    fn launch_process(
        &mut self,
        cmdline: &chromium_base::command_line::CommandLine,
        slave: &dyn PtySlave,
        options: &LaunchOptions,
    ) -> Option<Box<dyn ChildProcess>>;

    /// Whether the current process runs in developer mode. This is
    /// `base::CommandLine::ForCurrentProcess()->HasSwitch(kSystemInDevMode)`.
    /// The switch name comes from `cros_system_api`, which is not in the
    /// source tree, so the system supplies the answer.
    fn system_in_dev_mode(&self) -> bool;

    /// A random version 4 UUID in lower case, as `base::Uuid::GenerateRandomV4()`.
    fn random_uuid(&mut self) -> String;
}

/// `base::LaunchOptions` of `LaunchProcess`, without the descriptors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchOptions {
    /// Whether the process may gain new privileges. This is true in developer
    /// mode, where `sudo` works in the shell, and false otherwise.
    pub allow_new_privs: bool,
    /// Environment variables: `TERM` and `CROS_USER_ID_HASH`.
    pub environment: Vec<(String, String)>,
}

/// `StopOutputWatcher`. The watcher is owned by the argument, and dropping it
/// stops it.
fn stop_output_watcher(_watcher: Option<ProcessOutputWatcher>) {}

/// `CloseFd`. Closing the descriptor is the drop of its handle, which is then
/// empty.
fn close_fd<T: ?Sized>(fd: &mut Option<Box<T>>) {
    *fd = None;
}

/// The callback state that the output watcher uses. It is shared, so the
/// watcher does not own the proxy.
struct OutputCallbackState {
    callback_set: Cell<bool>,
    callback: RefCell<Option<OutputCallback>>,
}

impl OutputCallbackState {
    /// `OnProcessOutput`: passes the output on to the callback, if one is set.
    /// The callback is taken out of its cell while it runs.
    fn on_process_output(&self, output_type: ProcessOutputType, output: Vec<u8>) {
        // The callback is taken out while it runs, so that no borrow is held
        // during the call. It is put back if it is still wanted.
        let taken = self.callback.borrow_mut().take();
        if let Some(mut callback) = taken {
            if self.callback_set.get() {
                callback(output_type, output);
            }
            let mut slot = self.callback.borrow_mut();
            if slot.is_none() && self.callback_set.get() {
                *slot = Some(callback);
            }
        }
    }
}

/// `ProcessOutputWatcher` with its output callback. Its source is a `dup` of the
/// master, so the watcher owns its own handle.
struct WatcherSource(Box<dyn OutputSource>);

impl OutputSource for WatcherSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }

    fn is_readable(&self) -> bool {
        self.0.is_readable()
    }
}

/// `chromeos::ProcessProxy`: a proxy to one process on a pseudo terminal.
pub struct ProcessProxy {
    process_launched: bool,
    /// Callback used to report process output detected by the watcher.
    output_callbacks: Rc<OutputCallbackState>,
    /// Watches the output of the process. Dropping it stops the watch.
    output_watcher: Option<ProcessOutputWatcher>,
    /// `pt_pair_[PT_MASTER_FD]`.
    master: Option<Box<dyn PtyMaster>>,
    /// `process_`.
    process: Option<Box<dyn ChildProcess>>,
}

impl ProcessProxy {
    /// `ProcessProxy()`: no process, no callback, no watcher.
    pub fn new() -> Self {
        Self {
            process_launched: false,
            output_callbacks: Rc::new(OutputCallbackState {
                callback_set: Cell::new(false),
                callback: RefCell::new(None),
            }),
            output_watcher: None,
            master: None,
            process: None,
        }
    }

    /// `Open()`. Starts `cmdline` for the user with hash `user_id_hash`. On
    /// success `id` is `<pid>-<uuid>`. Returns false if a process is already
    /// open, or if the pseudo terminal or the process could not be created.
    pub fn open(
        &mut self,
        system: &mut dyn ProcessSystem,
        cmdline: &chromium_base::command_line::CommandLine,
        user_id_hash: &str,
        id: &mut String,
    ) -> bool {
        if self.process_launched {
            return false;
        }
        self.clear_fd_pair();
        let Some((master, slave)) = system.create_pseudo_terminal() else {
            return false;
        };
        self.master = Some(master);
        let options = LaunchOptions {
            allow_new_privs: system.system_in_dev_mode(),
            environment: vec![
                ("TERM".to_string(), "xterm-256color".to_string()),
                ("CROS_USER_ID_HASH".to_string(), user_id_hash.to_string()),
            ],
        };
        let child = system.launch_process(cmdline, slave.as_ref(), &options);
        // The slave end is closed after the launch, as in C++.
        drop(slave);
        self.process_launched = child.is_some();
        match child {
            Some(child) => {
                // The id is the pid and a random UUID. The pid keeps it unique
                // for the life of this session.
                *id = format!("{}-{}", child.pid(), system.random_uuid());
                self.process = Some(child);
                true
            }
            None => {
                // Both ends of the pair are closed.
                self.close_fd_pair();
                false
            }
        }
    }

    /// `StartWatchingOutput()`. Output is reported to `callback`, which is
    /// called for each chunk of output, and for the exit. Returns false if
    /// the master cannot be duplicated.
    ///
    /// # Panics
    ///
    /// Panics if the output is already watched (`CHECK` in C++).
    pub fn start_watching_output(&mut self, callback: OutputCallback) -> bool {
        debug_assert!(self.process_launched);
        assert!(self.output_watcher.is_none(), "output is already watched");
        let Some(master) = self.master.as_ref() else {
            return false;
        };
        let Ok(reader) = master.duplicate_for_reading() else {
            return false;
        };
        self.output_callbacks.callback_set.set(true);
        *self.output_callbacks.callback.borrow_mut() = Some(callback);
        let state = Rc::clone(&self.output_callbacks);
        let mut watcher = ProcessOutputWatcher::new(
            Box::new(WatcherSource(reader)),
            Box::new(move |output_type, output| state.on_process_output(output_type, output)),
        );
        watcher.start();
        self.output_watcher = Some(watcher);
        true
    }

    /// Runs the output watcher once: reads, if the master is readable and the
    /// watcher is armed. The output callback runs for what is read. Returns
    /// whether a read happened.
    pub fn poll_output(&mut self) -> bool {
        match self.output_watcher.as_mut() {
            Some(watcher) if watcher.is_watching() && watcher.is_readable() => {
                watcher.on_output_can_read_without_blocking();
                true
            }
            _ => false,
        }
    }

    /// `AckOutput()`: the output that was reported has been handled.
    pub fn ack_output(&mut self) {
        if let Some(watcher) = self.output_watcher.as_mut() {
            watcher.ack_output();
        }
    }

    /// `Write()`. Sends `text` to the process, then calls `callback` with
    /// whether it was written. `callback` gets false if no process is open.
    pub fn write(&mut self, text: &[u8], callback: Box<dyn FnOnce(bool)>) {
        if !self.process_launched {
            return callback(false);
        }
        let written = match self.master.as_mut() {
            Some(master) => master.write_all(text).is_ok(),
            None => false,
        };
        callback(written);
    }

    /// `Close()`. Stops the process and the output watcher, and closes the
    /// pseudo terminal. Nothing is reported after it.
    pub fn close(&mut self) {
        if !self.process_launched {
            return;
        }
        self.process_launched = false;
        self.output_callbacks.callback_set.set(false);
        // Take the callback out before it is dropped, so no borrow is held.
        let callback = self.output_callbacks.callback.borrow_mut().take();
        drop(callback);
        if let Some(mut process) = self.process.take() {
            process.terminate();
            process.ensure_terminated();
        }
        self.stop_watching();
        self.close_fd_pair();
    }

    /// `OnTerminalResize()`. Sets the size of the terminal. Negative sizes
    /// are refused.
    pub fn on_terminal_resize(&mut self, width: i32, height: i32) -> bool {
        if width < 0 || height < 0 {
            return false;
        }
        // The C++ stores the values in `unsigned short` fields.
        let rows = height as u16;
        let columns = width as u16;
        match self.master.as_mut() {
            Some(master) => master.set_window_size(rows, columns).is_ok(),
            None => false,
        }
    }

    /// `StopWatching()`: the watcher is dropped, which stops it.
    fn stop_watching(&mut self) {
        stop_output_watcher(self.output_watcher.take());
    }

    /// `CloseFdPair()`. The master is closed. The slave was closed after the
    /// launch.
    fn close_fd_pair(&mut self) {
        close_fd(&mut self.master);
    }

    /// `ClearFdPair()`: both ends are empty.
    fn clear_fd_pair(&mut self) {
        self.master = None;
    }

    /// The process, for tests. `None` if no process was started.
    pub fn get_process_for_testing(&self) -> Option<&dyn ChildProcess> {
        self.process.as_deref()
    }
}

impl Default for ProcessProxy {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ProcessProxy {
    /// `~ProcessProxy()` closes the process.
    fn drop(&mut self) {
        self.close();
    }
}
