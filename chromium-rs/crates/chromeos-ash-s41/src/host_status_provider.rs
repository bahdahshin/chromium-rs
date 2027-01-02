// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/host_status_provider.h` and
//! `.cc`.
//!
//! The C++ class is a base class with a pure virtual `GetHostWithStatus`. The
//! observer list is in [`HostStatusProviderBase`], which the subclass holds.

use std::rc::Rc;

use chromeos_ash_s1::pa_log;
use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;
use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::HostStatus;

/// `HostStatusProvider::HostStatusWithDevice`.
#[derive(Clone, Debug, PartialEq)]
pub struct HostStatusWithDevice {
    host_status: HostStatus,
    host_device: Option<RemoteDeviceRef>,
}

impl HostStatusWithDevice {
    /// The constructor.
    ///
    /// # Panics
    ///
    /// Panics if a device is given for a status that has none, or no device is
    /// given for a status that has one, as `NOTREACHED` does in C++.
    pub fn new(host_status: HostStatus, host_device: Option<RemoteDeviceRef>) -> Self {
        match host_status {
            HostStatus::kNoEligibleHosts | HostStatus::kEligibleHostExistsButNoHostSet => {
                assert!(
                    host_device.is_none(),
                    "HostStatusWithDevice::HostStatusWithDevice(): Tried to construct a \
                     HostStatusWithDevice with a status indicating no device, but a device \
                     was provided. Status: {:?}, IDs: {}",
                    host_status,
                    host_device
                        .as_ref()
                        .map(|device| device.get_instance_id_device_id_for_logs())
                        .unwrap_or_default()
                );
            }
            _ => {
                assert!(
                    host_device.is_some(),
                    "HostStatusWithDevice::HostStatusWithDevice(): Tried to construct a \
                     HostStatusWithDevice with a status indicating a device, but no device \
                     was provided. Status: {host_status:?}"
                );
            }
        }
        Self {
            host_status,
            host_device,
        }
    }

    /// `host_status()`.
    pub fn host_status(&self) -> HostStatus {
        self.host_status
    }

    /// `host_device()`.
    pub fn host_device(&self) -> Option<&RemoteDeviceRef> {
        self.host_device.as_ref()
    }
}

/// `HostStatusProvider::Observer`.
pub trait HostStatusProviderObserver {
    /// `OnHostStatusChange`.
    fn on_host_status_change(&self, host_status_with_device: &HostStatusWithDevice);
}

/// `HostStatusProvider::GetHostWithStatus`, the pure virtual method that a
/// subclass implements.
pub trait HostStatusProvider {
    /// `GetHostWithStatus`.
    fn get_host_with_status(&self) -> HostStatusWithDevice;
}

/// The observers of a `HostStatusProvider`.
#[derive(Default)]
pub struct HostStatusProviderBase {
    observer_list: ObserverList<dyn HostStatusProviderObserver>,
}

impl HostStatusProviderBase {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn HostStatusProviderObserver>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn HostStatusProviderObserver>) {
        self.observer_list.remove(observer);
    }

    /// `NotifyHostStatusChange`: logs the change, then calls each observer.
    ///
    /// # Panics
    ///
    /// As [`HostStatusWithDevice::new`].
    pub fn notify_host_status_change(
        &self,
        host_status: HostStatus,
        host_device: Option<RemoteDeviceRef>,
    ) {
        let host_status_with_device = HostStatusWithDevice::new(host_status, host_device);
        pa_log!(
            Info,
            "notify_host_status_change: {}",
            host_status_with_device_to_string(&host_status_with_device)
        );
        self.observer_list
            .notify(|observer| observer.on_host_status_change(&host_status_with_device));
    }
}

/// `HostStatusToString`.
fn host_status_to_string(status: HostStatus) -> &'static str {
    match status {
        HostStatus::kNoEligibleHosts => "[kNoEligibleHosts]",
        HostStatus::kEligibleHostExistsButNoHostSet => "[kEligibleHostExistsButNoHostSet]",
        HostStatus::kHostSetLocallyButWaitingForBackendConfirmation => {
            "[kHostSetLocallyButWaitingForBackendConfirmation]"
        }
        HostStatus::kHostSetButNotYetVerified => "[kHostSetButNotYetVerified]",
        HostStatus::kHostVerified => "[kHostVerified]",
    }
}

/// `HostStatusWithDeviceToString`, with the line breaks of the C++.
fn host_status_with_device_to_string(host_status_with_device: &HostStatusWithDevice) -> String {
    let device_name = match host_status_with_device.host_device() {
        Some(device) => device.pii_free_name().to_string(),
        None => " no device".to_string(),
    };
    format!(
        "{{\n  {}: {}\n}}",
        host_status_to_string(host_status_with_device.host_status()),
        device_name
    )
}
