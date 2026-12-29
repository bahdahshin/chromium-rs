// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/crash/crashpad_database_platform.h`.
//!
//! The header declares two platform hooks. Their implementations are in the
//! POSIX and Windows files, which no slice of this port has yet, so the hooks
//! are a trait. The `Logger` is the interface of `CrashpadDatabaseManager`,
//! whose header no crate has.

use std::path::{Path, PathBuf};

/// `CrashpadDatabaseManager::Logger`: receives the messages of the database.
pub trait Logger {
    /// Logs an informational message.
    fn log(&self, message: &str);

    /// Logs an error message.
    fn log_error(&self, message: &str);
}

/// `base::ScopedClosureRunner`: runs a closure when it is dropped, unless it has
/// been released. No crate of this port has the class, so it is defined here.
pub struct ScopedClosureRunner {
    closure: Option<Box<dyn FnOnce()>>,
}

impl ScopedClosureRunner {
    /// Creates a runner for `closure`.
    pub fn new(closure: Box<dyn FnOnce()>) -> Self {
        Self {
            closure: Some(closure),
        }
    }

    /// Runs the closure now, and disarms the runner.
    pub fn run_and_reset(&mut self) {
        if let Some(closure) = self.closure.take() {
            closure();
        }
    }

    /// Disarms the runner. The closure is not run.
    pub fn release(&mut self) {
        self.closure = None;
    }
}

impl Drop for ScopedClosureRunner {
    fn drop(&mut self) {
        self.run_and_reset();
    }
}

/// The platform hooks of the Crashpad database, `remoting::internal` in C++.
pub trait CrashpadDatabasePlatform {
    /// Resolves the default Crashpad database path for the current platform.
    /// When `allow_create_temp_dir` is false, never creates a fallback
    /// temporary directory, and returns an empty path instead.
    fn resolve_crashpad_database_path(&self, allow_create_temp_dir: bool) -> PathBuf;

    /// Validates `normalized_path` before read-only inspection, and returns a
    /// guard that stays alive while Crashpad opens the database and loads the
    /// reports. On POSIX the guard adopts the effective credentials of the
    /// database directory owner when running as root. Returns `None`, and logs
    /// the failure through `logger`, if the database can't be prepared.
    fn prepare_database_for_inspection(
        &self,
        normalized_path: &Path,
        logger: &dyn Logger,
    ) -> Option<ScopedClosureRunner>;
}
