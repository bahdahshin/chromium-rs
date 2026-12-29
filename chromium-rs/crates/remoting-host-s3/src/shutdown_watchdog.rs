// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/shutdown_watchdog.h` and `.cc`.
//!
//! The C++ class uses `base::Watchdog`, which is not in chromium-base. The
//! port uses a thread that waits on a channel. Dropping the watchdog, or
//! arming it again, cancels the wait of the thread.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

/// Exits the process with the exit code that is stored in `exit_code`.
fn alarm_with(exit_code: &Mutex<i32>) {
    // Holding the lock while the process exits is not safe, so the code is
    // copied first, as in the C++.
    let code = *lock_ignoring_poison(exit_code);
    std::process::exit(code);
}

fn lock_ignoring_poison(exit_code: &Mutex<i32>) -> MutexGuard<'_, i32> {
    match exit_code.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// A watchdog that ends the process if the shutdown takes too long.
pub struct ShutdownWatchdog {
    duration: Duration,
    // Protects the exit code, since the alarm runs on another thread.
    exit_code: Arc<Mutex<i32>>,
    // Dropping this sender cancels the wait of the current thread.
    cancel: Option<Sender<()>>,
}

impl ShutdownWatchdog {
    /// Creates a watchdog that waits for `duration` after it is armed before
    /// it shuts the process down.
    pub fn new(duration: Duration) -> Self {
        Self {
            duration,
            // The C++ leaves this uninitialized. The port starts at 0, which is
            // the exit code that is assumed when none is set.
            exit_code: Arc::new(Mutex::new(0)),
            cancel: None,
        }
    }

    /// Starts the countdown. If the watchdog is already armed, the countdown
    /// starts again.
    pub fn arm(&mut self) {
        let (cancel, cancelled) = mpsc::channel::<()>();
        // Replacing the sender drops the old one, which cancels the old wait.
        self.cancel = Some(cancel);
        let exit_code = self.exit_code.clone();
        let duration = self.duration;
        thread::spawn(move || {
            if let Err(RecvTimeoutError::Timeout) = cancelled.recv_timeout(duration) {
                alarm_with(&exit_code);
            }
        });
    }

    /// Sets the exit code that the process uses when the alarm goes off. Call
    /// it before `arm()`. Otherwise the exit code is 0.
    pub fn set_exit_code(&self, exit_code: i32) {
        *lock_ignoring_poison(&self.exit_code) = exit_code;
    }

    /// Exits the process with the stored exit code. The C++ `Alarm()` calls
    /// `_exit()`, which std does not have. This calls `std::process::exit()`,
    /// which also runs the C `atexit()` handlers.
    pub fn alarm(&self) -> ! {
        alarm_with(&self.exit_code);
        // `alarm_with` does not return, so this is not reached.
        std::process::exit(0)
    }
}

impl Drop for ShutdownWatchdog {
    fn drop(&mut self) {
        // Dropping the sender cancels the countdown. No alarm runs.
        self.cancel = None;
    }
}
