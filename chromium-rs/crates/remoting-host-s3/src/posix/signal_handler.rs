// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/posix/signal_handler.h` and `.cc`.
//!
//! A POSIX signal handler may only do simple work, so the handler writes the
//! signal number as one byte into a pipe. The event loop reads the pipe and
//! runs the registered handlers. The pipe, `signal()` and the event loop are
//! operating system services, so they are the trait `SignalOs`.

use std::sync::Arc;

/// A function that runs when its signal arrives. It gets the signal number.
pub type SignalHandler = Arc<dyn Fn(i32) + Send + Sync>;

/// The operating system calls that the signal handling needs.
pub trait SignalOs {
    /// Creates a pipe. Returns the read and write file descriptors, or the
    /// error number.
    fn create_pipe(&mut self) -> Result<(i32, i32), i32>;

    /// Starts watching `read_fd`. The event loop then calls
    /// `SignalRegistry::on_file_can_read_without_blocking()` whenever it is
    /// readable.
    fn watch_readable(&mut self, read_fd: i32);

    /// Installs the process signal handler for `signal` that writes
    /// `global_signal_handler()` to `write_fd`. Returns false on error.
    fn install_signal_handler(&mut self, signal: i32, write_fd: i32) -> bool;

    /// Reads one byte from `fd`, retrying when interrupted. Returns `None` if
    /// nothing was read.
    fn read_byte(&mut self, fd: i32) -> Option<u8>;

    /// Writes `byte` to `fd`. The result is ignored, as in the C++.
    fn write_byte(&mut self, fd: i32, byte: u8);
}

/// The byte that the signal handler writes for `signal`. It is the low byte of
/// the signal number, as a C `char` holds it.
pub fn global_signal_handler(os: &mut dyn SignalOs, write_fd: i32, signal: i32) {
    // `char byte = signal;` keeps the low eight bits.
    let byte = signal as u8;
    os.write_byte(write_fd, byte);
}

/// The handlers for the signals of one process. The C++ keeps this in a global
/// created on first use. The caller of the port keeps one `SignalRegistry` for
/// the process.
#[derive(Default)]
pub struct SignalRegistry {
    handlers: Vec<(i32, SignalHandler)>,
    read_fd: i32,
    write_fd: i32,
}

impl SignalRegistry {
    /// Creates a registry with no handlers and no pipe.
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs the registered handlers for the byte that is read from the pipe.
    ///
    /// The C++ `char` is signed on the platforms that Chromium builds for, so
    /// a signal number above 127 is written as a negative byte and never
    /// matches a handler. The port keeps that rule.
    pub fn on_file_can_read_without_blocking(&self, os: &mut dyn SignalOs) {
        let Some(byte) = os.read_byte(self.read_fd) else {
            return;
        };
        let buffer = i32::from(byte as i8);
        for (signal, handler) in &self.handlers {
            if *signal == buffer {
                handler(*signal);
            }
        }
    }

    /// Calls `handler` when `signal_number` arrives. The first call creates
    /// the pipe and starts watching it.
    ///
    /// Returns false if the pipe cannot be created or the signal handler
    /// cannot be installed. In that case the handler is not added.
    ///
    /// # Panics
    ///
    /// Panics if `signal_number` is 256 or more, as the C++ CHECK does.
    pub fn register_signal_handler(
        &mut self,
        os: &mut dyn SignalOs,
        signal_number: i32,
        handler: SignalHandler,
    ) -> bool {
        // Don't want to worry about multi-byte writes.
        assert!(signal_number < 256, "signal number must be below 256");
        // `write_fd` 0 means that no pipe exists yet, as in the C++.
        if self.write_fd == 0 {
            match os.create_pipe() {
                Err(_) => return false,
                Ok((read_fd, write_fd)) => {
                    self.read_fd = read_fd;
                    self.write_fd = write_fd;
                    os.watch_readable(read_fd);
                }
            }
        }
        if !os.install_signal_handler(signal_number, self.write_fd) {
            return false;
        }
        self.handlers.push((signal_number, handler));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeOs {
        pipe_result: Option<Result<(i32, i32), i32>>,
        install_ok: bool,
        pipes_created: usize,
        watched: Vec<i32>,
        installed: Vec<(i32, i32)>,
        pending_bytes: VecDeque<u8>,
        written: Vec<(i32, u8)>,
    }

    impl SignalOs for FakeOs {
        fn create_pipe(&mut self) -> Result<(i32, i32), i32> {
            self.pipes_created += 1;
            self.pipe_result.unwrap_or(Ok((3, 4)))
        }

        fn watch_readable(&mut self, read_fd: i32) {
            self.watched.push(read_fd);
        }

        fn install_signal_handler(&mut self, signal: i32, write_fd: i32) -> bool {
            self.installed.push((signal, write_fd));
            self.install_ok
        }

        fn read_byte(&mut self, _fd: i32) -> Option<u8> {
            self.pending_bytes.pop_front()
        }

        fn write_byte(&mut self, fd: i32, byte: u8) {
            self.written.push((fd, byte));
        }
    }

    fn recording_handler(
        log: Arc<Mutex<Vec<(&'static str, i32)>>>,
        name: &'static str,
    ) -> SignalHandler {
        Arc::new(move |signal| {
            if let Ok(mut guard) = log.lock() {
                guard.push((name, signal));
            }
        })
    }

    #[test]
    fn first_registration_creates_and_watches_pipe() {
        let mut os = FakeOs {
            install_ok: true,
            ..Default::default()
        };
        let mut registry = SignalRegistry::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        assert!(registry.register_signal_handler(&mut os, 2, recording_handler(log.clone(), "a")));
        assert!(registry.register_signal_handler(&mut os, 15, recording_handler(log, "b")));
        assert_eq!(1, os.pipes_created);
        assert_eq!(vec![3], os.watched);
        assert_eq!(vec![(2, 4), (15, 4)], os.installed);
    }

    #[test]
    fn failed_pipe_returns_false_and_adds_nothing() {
        let mut os = FakeOs {
            pipe_result: Some(Err(24)),
            install_ok: true,
            ..Default::default()
        };
        let mut registry = SignalRegistry::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        assert!(!registry.register_signal_handler(&mut os, 2, recording_handler(log.clone(), "a")));
        assert!(os.installed.is_empty());
        os.pending_bytes.push_back(2);
        registry.on_file_can_read_without_blocking(&mut os);
        assert!(log.lock().map(|g| g.is_empty()).unwrap_or(false));
    }

    #[test]
    fn failed_install_returns_false_and_adds_no_handler() {
        let mut os = FakeOs {
            install_ok: false,
            ..Default::default()
        };
        let mut registry = SignalRegistry::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        assert!(!registry.register_signal_handler(&mut os, 2, recording_handler(log.clone(), "a")));
        os.pending_bytes.push_back(2);
        registry.on_file_can_read_without_blocking(&mut os);
        assert!(log.lock().map(|g| g.is_empty()).unwrap_or(false));
    }

    #[test]
    fn arriving_byte_runs_matching_handlers_in_order() {
        let mut os = FakeOs {
            install_ok: true,
            ..Default::default()
        };
        let mut registry = SignalRegistry::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        registry.register_signal_handler(&mut os, 2, recording_handler(log.clone(), "first"));
        registry.register_signal_handler(&mut os, 2, recording_handler(log.clone(), "second"));
        registry.register_signal_handler(&mut os, 15, recording_handler(log.clone(), "other"));
        os.pending_bytes.push_back(2);
        registry.on_file_can_read_without_blocking(&mut os);
        let entries = log.lock().map(|g| g.clone()).unwrap_or_default();
        assert_eq!(vec![("first", 2), ("second", 2)], entries);
    }

    #[test]
    fn signal_above_127_never_matches() {
        let mut os = FakeOs {
            install_ok: true,
            ..Default::default()
        };
        let mut registry = SignalRegistry::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        registry.register_signal_handler(&mut os, 200, recording_handler(log.clone(), "a"));
        os.pending_bytes.push_back(200);
        registry.on_file_can_read_without_blocking(&mut os);
        assert!(log.lock().map(|g| g.is_empty()).unwrap_or(false));
    }

    #[test]
    fn global_handler_writes_low_byte() {
        let mut os = FakeOs::default();
        global_signal_handler(&mut os, 4, 0x102);
        assert_eq!(vec![(4, 2)], os.written);
    }

    #[test]
    #[should_panic]
    fn signal_number_256_panics() {
        let mut os = FakeOs::default();
        let mut registry = SignalRegistry::new();
        registry.register_signal_handler(&mut os, 256, Arc::new(|_| {}));
    }
}
