// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sessions/core/session_constants.{h,cc}`.
//!
//! The C++ values are `base::FilePath` string views. They are `&str` here,
//! since the file names are ASCII.

/// Directory name of the sessions files.
pub const SESSIONS_DIRECTORY: &str = "Sessions";

/// Directory name of the encrypted sessions files.
pub const ENCRYPTED_SESSIONS_DIRECTORY: &str = "Sessions_Encrypted";

/// Prefix of the tab session file names.
pub const TAB_SESSION_FILE_NAME_PREFIX: &str = "Tabs";

/// Prefix of the session file names.
pub const SESSION_FILE_NAME_PREFIX: &str = "Session";

/// Prefix of the app session file names.
pub const APP_SESSION_FILE_NAME_PREFIX: &str = "Apps";

/// Separator between the name and the timestamp of a session file.
pub const TIMESTAMP_SEPARATOR: &str = "_";

/// The largest number of navigations that is persisted (`gMaxPersistNavigationCount`).
pub const MAX_PERSIST_NAVIGATION_COUNT: i32 = 6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cc() {
        assert_eq!(SESSIONS_DIRECTORY, "Sessions");
        assert_eq!(ENCRYPTED_SESSIONS_DIRECTORY, "Sessions_Encrypted");
        assert_eq!(TAB_SESSION_FILE_NAME_PREFIX, "Tabs");
        assert_eq!(SESSION_FILE_NAME_PREFIX, "Session");
        assert_eq!(APP_SESSION_FILE_NAME_PREFIX, "Apps");
        assert_eq!(TIMESTAMP_SEPARATOR, "_");
        assert_eq!(MAX_PERSIST_NAVIGATION_COUNT, 6);
    }
}
