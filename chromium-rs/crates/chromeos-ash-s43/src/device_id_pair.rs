// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/device_id_pair.{h,cc}`.

use std::collections::HashSet;
use std::fmt;

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;

/// The IDs of the remote device (the one this device connects to) and of the
/// local device, for one connection attempt.
///
/// The derived `Ord` compares the remote ID first, then the local ID, as the
/// C++ `operator<` does.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceIdPair {
    remote_device_id: String,
    local_device_id: String,
}

/// `DeviceIdPairSet`.
pub type DeviceIdPairSet = HashSet<DeviceIdPair>;

impl DeviceIdPair {
    /// Creates a pair of IDs.
    pub fn new(remote_device_id: impl Into<String>, local_device_id: impl Into<String>) -> Self {
        Self {
            remote_device_id: remote_device_id.into(),
            local_device_id: local_device_id.into(),
        }
    }

    /// The ID of the remote device.
    pub fn remote_device_id(&self) -> &str {
        &self.remote_device_id
    }

    /// The ID of the local device.
    pub fn local_device_id(&self) -> &str {
        &self.local_device_id
    }
}

/// `operator<<`: both IDs, shortened for logs.
impl fmt::Display for DeviceIdPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{remote_id: \"{}\", local_id: \"{}\"}}",
            RemoteDeviceRef::truncate_device_id_for_logs(&self.remote_device_id),
            RemoteDeviceRef::truncate_device_id_for_logs(&self.local_device_id),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_and_set_membership() {
        let pair = DeviceIdPair::new("remote", "local");
        assert_eq!(pair, DeviceIdPair::new("remote", "local"));
        assert_ne!(pair, DeviceIdPair::new("remote", "other"));
        let mut set = DeviceIdPairSet::new();
        assert!(set.insert(pair.clone()));
        assert!(!set.insert(pair));
    }

    #[test]
    fn ordering_compares_remote_id_first() {
        let a = DeviceIdPair::new("a", "z");
        let b = DeviceIdPair::new("b", "a");
        assert!(a < b);
        let c = DeviceIdPair::new("a", "y");
        assert!(c < a);
    }

    #[test]
    fn display_truncates_ids() {
        let pair = DeviceIdPair::new("0123456789abcdef", "short");
        assert_eq!(
            "{remote_id: \"01234...bcdef\", local_id: \"short\"}",
            pair.to_string()
        );
    }
}
