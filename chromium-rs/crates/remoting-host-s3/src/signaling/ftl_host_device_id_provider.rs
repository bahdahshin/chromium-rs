// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_host_device_id_provider.h` and `.cc`.

use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{DeviceId, DeviceIdType_Type};

use super::ftl_device_id_provider::FtlDeviceIdProvider;

/// The prefix of a host device ID on Linux. The C++ picks it with the build
/// flags, and this port uses the Linux branch.
pub const LINUX_DEVICE_ID_PREFIX: &str = "crd-linux-host-";

/// The prefix of a host device ID on ChromeOS. It is not used by this port,
/// and it is here for the ChromeOS branch of the C++.
pub const CHROMEOS_DEVICE_ID_PREFIX: &str = "crd-cros-host-";

/// Gives a device ID for a remoting host, from the host ID.
pub struct FtlHostDeviceIdProvider {
    device_id: DeviceId,
}

impl FtlHostDeviceIdProvider {
    /// Creates the provider with the Linux device ID prefix.
    pub fn new(host_id: &str) -> Self {
        Self::with_prefix(LINUX_DEVICE_ID_PREFIX, host_id)
    }

    /// Creates the provider with `prefix`, followed by `host_id`.
    pub fn with_prefix(prefix: &str, host_id: &str) -> Self {
        Self {
            device_id: DeviceId {
                r#type: DeviceIdType_Type::CHROMOTING_HOST_ID,
                id: format!("{prefix}{host_id}"),
                unknown_fields: Vec::new(),
            },
        }
    }
}

impl FtlDeviceIdProvider for FtlHostDeviceIdProvider {
    fn get_device_id(&mut self) -> DeviceId {
        self.device_id.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_device_id_provider() {
        let mut provider = FtlHostDeviceIdProvider::new("test_host_id");
        let device_id = provider.get_device_id();
        assert_eq!(device_id.r#type, DeviceIdType_Type::CHROMOTING_HOST_ID);
        assert!(device_id.id.starts_with("crd-"));
        // The middle portion of the ID is platform specific.
        assert!(device_id.id.ends_with("-test_host_id"));
    }
}
