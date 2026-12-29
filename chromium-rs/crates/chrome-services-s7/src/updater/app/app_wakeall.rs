// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/app/app_wakeall.{h,cc}`.
//!
//! Differences from the C++:
//! - `ThreadPool::PostTaskAndReplyWithResult` runs the work on the calling
//!   thread, and the reply calls `Shutdown` with its result.
//! - `GetInstallDirectory(scope)` is in `chrome/updater/util/util.cc`, which is
//!   not ported here. The caller passes it in as `install_directory`.
//! - `base::FileEnumerator` is `std::fs::read_dir`, which does not follow
//!   symbolic links for the directory test. A name that is not UTF-8 is read
//!   lossily, which is never a valid version.
//! - The child process is launched with `std::process::Command`. The wait is a
//!   poll, with the 10 minute limit of the C++. A child that is still running
//!   at the limit is left running, as in C++.
//! - `VLOG` and `VPLOG` are not ported.

use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use chrome_updater_s1::constants::{ERROR_NO_BASE_DIRECTORY, ERROR_OK, SYSTEM_SWITCH, WAKE_SWITCH};
use chrome_updater_s1::updater_scope::{is_system_install, UpdaterScope};
use chromium_base::command_line::CommandLine;
use components_update_client_s1::version::Version;
use device_bluetooth_s4::updater::app::{App, AppState};
use device_bluetooth_s4::updater::util::get_executable_relative_path;

/// `base::Minutes(10)`: how long each wake process may run.
const WAKE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// How often the wait looks at the child process.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// `GetInstallDirectory(scope)`.
pub type InstallDirectoryFn = Box<dyn Fn(UpdaterScope) -> Option<PathBuf>>;

/// `updater::AppWakeAll`: launches `--wake` for each version of the updater in
/// the same scope.
pub struct AppWakeAll {
    state: AppState,
    install_directory: InstallDirectoryFn,
}

impl App for AppWakeAll {
    fn state(&self) -> &AppState {
        &self.state
    }

    /// `AppWakeAll::FirstTaskRun()`.
    fn first_task_run(&self) {
        let exit_code = wake_all(self.updater_scope(), &self.install_directory);
        self.shutdown(exit_code);
    }
}

/// The work of the posted task: returns the exit code of the reply.
fn wake_all(scope: UpdaterScope, install_directory: &InstallDirectoryFn) -> i32 {
    let Some(base) = install_directory(scope) else {
        return ERROR_NO_BASE_DIRECTORY;
    };
    // FileEnumerator(base, false, DIRECTORIES).
    if let Ok(entries) = std::fs::read_dir(&base) {
        for entry in entries.flatten() {
            let is_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if !is_directory {
                continue;
            }
            let name = entry.file_name();
            if !Version::parse(&name.to_string_lossy()).is_valid() {
                continue;
            }
            let mut command = Command::new(entry.path().join(get_executable_relative_path()));
            command.arg(format!("--{WAKE_SWITCH}"));
            if is_system_install(scope) {
                command.arg(format!("--{SYSTEM_SWITCH}"));
            }
            // A child that cannot start is skipped, and so is a wait that times out.
            if let Ok(mut child) = command.spawn() {
                wait_with_timeout(&mut child, WAKE_TIMEOUT);
            }
        }
    }
    ERROR_OK
}

/// `Process::WaitForExitWithTimeout(timeout, &exit)`. Returns the exit code, or
/// `None` at the timeout.
fn wait_with_timeout(child: &mut std::process::Child, timeout: Duration) -> Option<i32> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.code().unwrap_or(-1)),
            Ok(None) => {}
            Err(_) => return None,
        }
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        thread::sleep(POLL_INTERVAL.min(deadline - now));
    }
}

/// `MakeAppWakeAll()`.
pub fn make_app_wake_all(
    command_line: &CommandLine,
    install_directory: InstallDirectoryFn,
) -> Rc<AppWakeAll> {
    Rc::new(AppWakeAll {
        state: AppState::new(command_line),
        install_directory,
    })
}
