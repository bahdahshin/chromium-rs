// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of the operating system that the NSS setup reads: environment
//! variables, the home directory and the file system.

use std::path::{Path, PathBuf};

/// Access to the operating system. Tests pass a fake.
pub trait Platform {
    /// The value of the environment variable `name`, if it is set.
    fn env_var(&self, name: &str) -> Option<String>;
    /// The home directory, if there is one (`DIR_HOME`).
    fn home_dir(&self) -> Option<PathBuf>;
    /// True on ChromeOS.
    fn is_chromeos(&self) -> bool;
    fn directory_exists(&self, path: &Path) -> bool;
    /// Creates `path` and any missing parents. Returns true if `path` is a
    /// directory afterwards, as `base::CreateDirectory` does.
    fn create_directory(&self, path: &Path) -> bool;
}

/// The real operating system, through `std`. The home directory is `$HOME`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemPlatform;

impl Platform for SystemPlatform {
    fn env_var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn home_dir(&self) -> Option<PathBuf> {
        self.env_var("HOME").map(PathBuf::from)
    }

    fn is_chromeos(&self) -> bool {
        false
    }

    fn directory_exists(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn create_directory(&self, path: &Path) -> bool {
        std::fs::create_dir_all(path).is_ok() && path.is_dir()
    }
}
