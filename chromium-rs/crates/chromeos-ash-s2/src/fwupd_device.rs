// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/fwupd_device.h` and `.cc`.

/// `FwupdDevice`: the data of a device that fwupd reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FwupdDevice {
    pub id: String,
    pub device_name: String,
    pub needs_reboot: bool,
}

impl FwupdDevice {
    /// `FwupdDevice(const std::string& id, const std::string& device_name,
    /// bool needs_reboot)`.
    pub fn new(id: String, device_name: String, needs_reboot: bool) -> Self {
        Self {
            id,
            device_name,
            needs_reboot,
        }
    }
}

/// `FwupdDeviceList`.
pub type FwupdDeviceList = Vec<FwupdDevice>;
