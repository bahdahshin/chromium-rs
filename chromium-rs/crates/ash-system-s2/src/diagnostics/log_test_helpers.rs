// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/diagnostics/log_test_helpers.{h,cc}`, for the tests.

use chromium_base::strings::trim_ascii_whitespace;

#[cfg(test)]
use chromium_base::time::Time;

use super::time_format::TimeFormatter;

/// Splits `log` into its non-empty lines, with the whitespace of each line
/// trimmed.
pub fn get_log_lines(log: &str) -> Vec<String> {
    log.split('\n')
        .map(trim_ascii_whitespace)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// Splits `log_line` at any of the characters of `separators`, and returns the
/// non-empty parts with their whitespace trimmed.
pub fn get_log_line_contents(log_line: &str, separators: &str) -> Vec<String> {
    log_line
        .split(|c| separators.contains(c))
        .map(trim_ascii_whitespace)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// A formatter whose texts contain no '-', as the locale formats of the
/// tests.
#[cfg(test)]
pub struct FixedTimeFormatter;

#[cfg(test)]
impl TimeFormatter for FixedTimeFormatter {
    fn short_date_and_time(&self, _time: Time) -> String {
        "1/1/26, 12:00 PM".to_string()
    }

    fn short_date_and_time_with_time_zone(&self, _time: Time) -> String {
        "1/1/26, 12:00 PM UTC".to_string()
    }
}

#[cfg(test)]
pub use temp_dir::TempDir;

#[cfg(test)]
mod temp_dir {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary directory that is removed when dropped.
    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn create() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "ash-system-s2-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
