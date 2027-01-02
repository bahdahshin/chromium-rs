// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_key_information.h` and `.cc`.

use chromium_base::strings::hex_encode;
use std::fmt;

/// `CdmKeyInformation::KeyStatus`: the status of a key in a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyStatus {
    Usable = 0,
    InternalError = 1,
    Expired = 2,
    OutputRestricted = 3,
    OutputDownscaled = 4,
    KeyStatusPending = 5,
    Released = 6,
    UsableInFuture = 7,
}

/// `CdmKeyInformation::KEY_STATUS_MAX`.
pub const KEY_STATUS_MAX: KeyStatus = KeyStatus::UsableInFuture;

/// `CdmKeyInformation`: the id, status and system code of one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CdmKeyInformation {
    /// The key id. Key ids are bytes, which need not be UTF-8.
    pub key_id: Vec<u8>,
    pub status: KeyStatus,
    pub system_code: u32,
}

impl Default for CdmKeyInformation {
    /// The default constructor, used for passing the type through IPC. Its
    /// status is `INTERNAL_ERROR`.
    fn default() -> Self {
        Self {
            key_id: Vec::new(),
            status: KeyStatus::InternalError,
            system_code: 0,
        }
    }
}

impl CdmKeyInformation {
    /// The constructors of the C++ class: the key id as a string, as a pointer
    /// and length, or as a span. All of them copy the bytes of the key id.
    pub fn new(key_id: &[u8], status: KeyStatus, system_code: u32) -> Self {
        Self {
            key_id: key_id.to_vec(),
            status,
            system_code,
        }
    }

    /// `CdmKeyInformation::KeyStatusToString`.
    pub fn key_status_to_string(key_status: KeyStatus) -> &'static str {
        match key_status {
            KeyStatus::Usable => "USABLE",
            KeyStatus::InternalError => "INTERNAL_ERROR",
            KeyStatus::Expired => "EXPIRED",
            KeyStatus::OutputRestricted => "OUTPUT_RESTRICTED",
            KeyStatus::OutputDownscaled => "OUTPUT_DOWNSCALED",
            KeyStatus::KeyStatusPending => "KEY_STATUS_PENDING",
            KeyStatus::Released => "RELEASED",
            KeyStatus::UsableInFuture => "USABLE_IN_FUTURE",
        }
    }
}

/// `operator<<` of `CdmKeyInformation::KeyStatus`, for logging.
impl fmt::Display for KeyStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(CdmKeyInformation::key_status_to_string(*self))
    }
}

/// `operator<<` of `CdmKeyInformation`, for logging. The key id is in hex.
impl fmt::Display for CdmKeyInformation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "key_id = {}, status = {}, system_code = {}",
            hex_encode(&self.key_id),
            self.status,
            self.system_code
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_internal_error_with_no_key_id() {
        let info = CdmKeyInformation::default();
        assert!(info.key_id.is_empty());
        assert_eq!(info.status, KeyStatus::InternalError);
        assert_eq!(info.system_code, 0);
    }

    #[test]
    fn constructor_copies_the_key_id_bytes() {
        let key_id = [0x00, 0xff, 0x41];
        let info = CdmKeyInformation::new(&key_id, KeyStatus::Usable, 7);
        assert_eq!(info.key_id, vec![0x00, 0xff, 0x41]);
        assert_eq!(info.status, KeyStatus::Usable);
        assert_eq!(info.system_code, 7);
    }

    #[test]
    fn status_strings_match_the_cpp_names() {
        let expected = [
            (KeyStatus::Usable, "USABLE"),
            (KeyStatus::InternalError, "INTERNAL_ERROR"),
            (KeyStatus::Expired, "EXPIRED"),
            (KeyStatus::OutputRestricted, "OUTPUT_RESTRICTED"),
            (KeyStatus::OutputDownscaled, "OUTPUT_DOWNSCALED"),
            (KeyStatus::KeyStatusPending, "KEY_STATUS_PENDING"),
            (KeyStatus::Released, "RELEASED"),
            (KeyStatus::UsableInFuture, "USABLE_IN_FUTURE"),
        ];
        for (status, text) in expected {
            assert_eq!(CdmKeyInformation::key_status_to_string(status), text);
            assert_eq!(status.to_string(), text);
        }
        assert_eq!(KEY_STATUS_MAX as i32, 7);
    }

    #[test]
    fn display_writes_the_key_id_in_upper_case_hex() {
        let info = CdmKeyInformation::new(&[0xab, 0x01], KeyStatus::Expired, 3);
        assert_eq!(
            info.to_string(),
            "key_id = AB01, status = EXPIRED, system_code = 3"
        );
    }
}
