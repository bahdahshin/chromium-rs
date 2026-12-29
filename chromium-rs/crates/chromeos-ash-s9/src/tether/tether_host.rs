// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/tether_host.h` and `.cc`.
//!
//! A `TetherHost` is either a `RemoteDeviceRef` (a device synced through
//! CryptAuth) or a presence device from Nearby. The C++ holds both in optional
//! members, and the Rust holds one of the two, so that the state with neither
//! cannot be built.

use chromeos_ash_s4::remote_device_ref::RemoteDeviceRef;

/// The part of `nearby::presence::PresenceDevice` that `TetherHost` uses:
/// `GetDeviceIdentityMetadata().device_id()` and `.device_name()`. The Nearby
/// class is not in any crate, so the caller supplies it.
pub trait PresenceDevice: Clone + PartialEq {
    fn device_id(&self) -> String;
    fn device_name(&self) -> String;
}

#[derive(Clone, Debug, PartialEq)]
enum HostSource<P> {
    RemoteDeviceRef(RemoteDeviceRef),
    PresenceDevice(P),
}

/// A tether host. `P` is the presence device type.
#[derive(Clone, Debug, PartialEq)]
pub struct TetherHost<P: PresenceDevice> {
    source: HostSource<P>,
}

impl<P: PresenceDevice> TetherHost<P> {
    pub fn from_remote_device_ref(remote_device_ref: RemoteDeviceRef) -> Self {
        TetherHost {
            source: HostSource::RemoteDeviceRef(remote_device_ref),
        }
    }

    pub fn from_presence_device(presence_device: P) -> Self {
        TetherHost {
            source: HostSource::PresenceDevice(presence_device),
        }
    }

    /// `remote_device_ref()`: `None` if this host is a presence device.
    pub fn remote_device_ref(&self) -> Option<&RemoteDeviceRef> {
        match &self.source {
            HostSource::RemoteDeviceRef(remote_device_ref) => Some(remote_device_ref),
            HostSource::PresenceDevice(_) => None,
        }
    }

    /// `presence_device()`: `None` if this host is a remote device.
    pub fn presence_device(&self) -> Option<&P> {
        match &self.source {
            HostSource::RemoteDeviceRef(_) => None,
            HostSource::PresenceDevice(presence_device) => Some(presence_device),
        }
    }

    pub fn get_device_id(&self) -> String {
        match &self.source {
            HostSource::RemoteDeviceRef(remote_device_ref) => remote_device_ref.get_device_id(),
            HostSource::PresenceDevice(presence_device) => presence_device.device_id(),
        }
    }

    pub fn get_name(&self) -> String {
        match &self.source {
            HostSource::PresenceDevice(presence_device) => presence_device.device_name(),
            HostSource::RemoteDeviceRef(remote_device_ref) => remote_device_ref.name().to_string(),
        }
    }

    pub fn get_truncated_device_id_for_logs(&self) -> String {
        Self::truncate_device_id_for_logs(&self.get_device_id())
    }

    pub fn truncate_device_id_for_logs(device_id: &str) -> String {
        RemoteDeviceRef::truncate_device_id_for_logs(device_id)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::test_util::create_remote_device_ref_list_for_test;

    #[derive(Clone, Debug, PartialEq)]
    struct FakePresenceDevice {
        device_id: String,
        device_name: String,
    }

    impl PresenceDevice for FakePresenceDevice {
        fn device_id(&self) -> String {
            self.device_id.clone()
        }

        fn device_name(&self) -> String {
            self.device_name.clone()
        }
    }

    type Host = TetherHost<FakePresenceDevice>;

    /// A presence device with a new name and ID, as the C++ test gets random
    /// UUIDs for them.
    fn create_presence_device_for_test() -> FakePresenceDevice {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        FakePresenceDevice {
            device_id: Host::truncate_device_id_for_logs(&format!("uuid-{n}-device-id")),
            device_name: format!("uuid-{n}-device-name"),
        }
    }

    fn create_remote_device_ref_for_test() -> RemoteDeviceRef {
        create_remote_device_ref_list_for_test(1).remove(0)
    }

    #[test]
    fn test_accessors_with_presence_device() {
        let presence_device = create_presence_device_for_test();
        let tether_host = Host::from_presence_device(presence_device.clone());
        assert_eq!(tether_host.presence_device(), Some(&presence_device));
        assert!(tether_host.remote_device_ref().is_none());
        assert_eq!(tether_host.get_device_id(), presence_device.device_id());
        assert_eq!(tether_host.get_name(), presence_device.device_name());
    }

    #[test]
    fn test_accessors_with_remote_device_ref() {
        let remote_device_ref = create_remote_device_ref_for_test();
        let tether_host = Host::from_remote_device_ref(remote_device_ref.clone());
        assert_eq!(tether_host.remote_device_ref(), Some(&remote_device_ref));
        assert!(tether_host.presence_device().is_none());
        assert_eq!(
            tether_host.get_device_id(),
            remote_device_ref.get_device_id()
        );
        assert_eq!(tether_host.get_name(), remote_device_ref.name());
    }

    #[test]
    fn test_equality_with_remote_device_ref() {
        let first = Host::from_remote_device_ref(create_remote_device_ref_for_test());
        let second =
            Host::from_remote_device_ref(first.remote_device_ref().cloned().unwrap_or_else(|| {
                panic!("the host is a remote device");
            }));
        assert_eq!(first, second);
    }

    #[test]
    fn test_inequality_with_remote_device_ref() {
        let refs = create_remote_device_ref_list_for_test(2);
        let first = Host::from_remote_device_ref(refs[0].clone());
        let second = Host::from_remote_device_ref(refs[1].clone());
        assert_ne!(first, second);
    }

    #[test]
    fn test_equality_with_presence_device() {
        let first = Host::from_presence_device(create_presence_device_for_test());
        let second =
            Host::from_presence_device(first.presence_device().cloned().unwrap_or_else(|| {
                panic!("the host is a presence device");
            }));
        assert_eq!(first, second);
    }

    #[test]
    fn test_inequality_with_presence_device() {
        let first = Host::from_presence_device(create_presence_device_for_test());
        let second = Host::from_presence_device(create_presence_device_for_test());
        assert_ne!(first, second);
    }

    #[test]
    fn test_inequality_with_remote_device_ref_and_presence_device() {
        let first = Host::from_remote_device_ref(create_remote_device_ref_for_test());
        let second = Host::from_presence_device(create_presence_device_for_test());
        assert_ne!(first, second);
    }
}
