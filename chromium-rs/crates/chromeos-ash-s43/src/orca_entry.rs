// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/orca/public/cpp/orca_entry.h`: the types that
//! the Orca shared library exports.
//!
//! The C++ `OrcaLogger` struct holds a C function pointer and a `void*`. In the
//! port, the logger is a callback passed to the library (see
//! `orca_library::OrcaSharedLibrary`).

/// `OrcaLogSeverity`. The library sends only warnings and errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OrcaLogSeverity {
    Warning = 1,
    Error = 2,
}

/// `OrcaBindServiceStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OrcaBindServiceStatus {
    UnknownError = -1,
    Ok = 0,
}

impl OrcaBindServiceStatus {
    /// The status as the C integer. Other values are not defined by the header.
    pub fn from_i32(value: i32) -> Option<Self> {
        match value {
            -1 => Some(Self::UnknownError),
            0 => Some(Self::Ok),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(1, OrcaLogSeverity::Warning as i32);
        assert_eq!(2, OrcaLogSeverity::Error as i32);
        assert_eq!(-1, OrcaBindServiceStatus::UnknownError as i32);
        assert_eq!(0, OrcaBindServiceStatus::Ok as i32);
        assert_eq!(
            Some(OrcaBindServiceStatus::Ok),
            OrcaBindServiceStatus::from_i32(0)
        );
        assert_eq!(None, OrcaBindServiceStatus::from_i32(7));
    }
}
