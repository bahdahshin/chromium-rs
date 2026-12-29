// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `SCTVerifyStatus` enum of `net/cert/sct_status_flags.h`. The
//! header has no crate yet. Only the enum is here, with the values of the C++
//! enum. Value 2 is not used by the C++ code.

/// The verification status of a signed certificate timestamp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum SctVerifyStatus {
    /// Not a real status. It stops a default value from being read as a valid
    /// status. It is also used to count SCTs that cannot be decoded.
    #[default]
    None = 0,
    /// The SCT is from an unknown log, so its signature cannot be verified.
    LogUnknown = 1,
    /// The SCT is valid.
    Ok = 3,
    /// The SCT signature is invalid.
    InvalidSignature = 4,
    /// The SCT timestamp is in the future.
    InvalidTimestamp = 5,
}

/// The largest value of [`SctVerifyStatus`], `SCT_STATUS_MAX` in C++.
pub const SCT_STATUS_MAX: SctVerifyStatus = SctVerifyStatus::InvalidTimestamp;

/// Returns true if `status` is a valid [`SctVerifyStatus`], that is every
/// value except `None`, as `IsValidSCTStatus` in C++.
pub fn is_valid_sct_status(status: u32) -> bool {
    matches!(status, 1 | 3 | 4 | 5)
}
