// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/sct_status_flags.h` and `net/cert/sct_status_flags.cc`.
//! The enum is the one of `net-ssl-s1`, which `SSLInfo` already uses.

pub use net_ssl_s1::sct_status_flags::{SctVerifyStatus, SCT_STATUS_MAX};

/// Returns true if `status` is a valid [`SctVerifyStatus`], as
/// `IsValidSCTStatus` in C++. The value 2 is obsolete and is not valid.
pub fn is_valid_sct_status(status: u32) -> bool {
    match status {
        x if x == SctVerifyStatus::LogUnknown as u32 => true,
        x if x == SctVerifyStatus::InvalidSignature as u32 => true,
        x if x == SctVerifyStatus::Ok as u32 => true,
        x if x == SctVerifyStatus::InvalidTimestamp as u32 => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_statuses() {
        assert!(is_valid_sct_status(1));
        assert!(!is_valid_sct_status(2));
        assert!(is_valid_sct_status(3));
        assert!(is_valid_sct_status(4));
        assert!(is_valid_sct_status(5));
        assert!(!is_valid_sct_status(0));
        assert!(!is_valid_sct_status(6));
        assert!(!is_valid_sct_status(u32::MAX));
    }
}
