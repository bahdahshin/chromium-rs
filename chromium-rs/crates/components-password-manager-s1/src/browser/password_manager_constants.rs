// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_constants.h`
//! and `password_manager_constants.cc`.
//!
//! The file names are the `FILE_PATH_LITERAL` strings, which are `char` strings
//! on Linux. The file names that are defined only for Android are not ported.

use chromium_base::time::TimeDelta;

pub const LOGIN_DATA_FOR_PROFILE_FILE_NAME: &str = "Login Data";
pub const LOGIN_DATA_FOR_ACCOUNT_FILE_NAME: &str = "Login Data For Account";
pub const LOGIN_DATA_JOURNAL_FOR_PROFILE_FILE_NAME: &str = "Login Data-journal";
pub const LOGIN_DATA_JOURNAL_FOR_ACCOUNT_FILE_NAME: &str = "Login Data For Account-journal";

pub const PASSWORD_MANAGER_ACCOUNT_DASHBOARD_URL: &str = "https://passwords.google.com";
pub const PASSWORD_MANAGER_HELP_CENTER_IOS_URL: &str =
    "https://support.google.com/chrome/answer/95606?ios=1";
pub const MANAGE_MY_PASSWORDS_URL: &str = "https://passwords.google.com/app";
pub const REFERRER_URL: &str = "https://passwords.google/";

pub const MAX_SINGLE_USERNAME_FIELDS_TO_STORE: i32 = 10;
pub const SINGLE_USERNAME_TIME_TO_LIVE: TimeDelta = TimeDelta::from_minutes(5);

/// `u"********"`: eight asterisks, as UTF-16 code units.
pub const PASSWORD_PREVIEW_MASK: &[u16] = &[b'*' as u16; 8];

pub const DELAY_SUGGESTIONS_ON_AUTOFOCUS_TIMEOUT: TimeDelta = TimeDelta::from_secs(4);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants() {
        assert_eq!(MAX_SINGLE_USERNAME_FIELDS_TO_STORE, 10);
        assert_eq!(SINGLE_USERNAME_TIME_TO_LIVE, TimeDelta::from_minutes(5));
        assert_eq!(
            DELAY_SUGGESTIONS_ON_AUTOFOCUS_TIMEOUT,
            TimeDelta::from_secs(4)
        );
        assert_eq!(PASSWORD_PREVIEW_MASK.len(), 8);
        assert!(PASSWORD_PREVIEW_MASK
            .iter()
            .all(|&unit| unit == u16::from(b'*')));
    }
}
