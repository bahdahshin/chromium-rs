// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/ftl_support_host_device_id_provider.h` and `.cc`.
//! Its files are not in the slice list, and the port is here so that the
//! device ID tests of `ftl_device_id_provider_unittest.cc` can run.

use chromium_proto::remoting::proto::ftl::v1::ftl_messages::{DeviceId, DeviceIdType_Type};

use super::ftl_device_id_provider::FtlDeviceIdProvider;

/// The prefix of the device ID of a support host (It2Me).
const SUPPORT_HOST_DEVICE_ID_PREFIX: &str = "crd-it2me-host-";

/// Gives the device ID of a support host, from its device registration ID.
pub struct FtlSupportHostDeviceIdProvider {
    support_host_device_id: String,
}

impl FtlSupportHostDeviceIdProvider {
    /// Creates the provider. The ID is the prefix followed by `device_id`.
    pub fn new(device_id: &str) -> Self {
        Self {
            support_host_device_id: format!("{SUPPORT_HOST_DEVICE_ID_PREFIX}{device_id}"),
        }
    }
}

impl FtlDeviceIdProvider for FtlSupportHostDeviceIdProvider {
    fn get_device_id(&mut self) -> DeviceId {
        DeviceId {
            r#type: DeviceIdType_Type::CHROMOTING_HOST_ID,
            id: self.support_host_device_id.clone(),
            unknown_fields: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn support_host_device_id_provider() {
        let mut provider = FtlSupportHostDeviceIdProvider::new("ftl-device-registration-id");
        let device_id = provider.get_device_id();
        assert_eq!(device_id.r#type, DeviceIdType_Type::CHROMOTING_HOST_ID);
        assert_eq!(device_id.id, "crd-it2me-host-ftl-device-registration-id");
    }
}
