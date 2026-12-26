// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/remote_device.h` and `.cc`.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use chromium_base::strings::{base64_decode, base64_encode};

use crate::beacon_seed::BeaconSeed;
use crate::software_feature::SoftwareFeature;
use crate::software_feature_state::SoftwareFeatureState;

/// A device that is associated with the user's account. The public key and the
/// persistent symmetric key are bytes, not text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RemoteDevice {
    pub user_email: String,
    /// The Instance ID is the primary identifier for devices with CryptAuth v2.
    /// It is empty for devices without it.
    pub instance_id: String,
    pub name: String,
    pub pii_free_name: String,
    pub public_key: Vec<u8>,
    pub persistent_symmetric_key: Vec<u8>,
    /// The last time a feature bit changed for the device in the CryptAuth server.
    pub last_update_time_millis: i64,
    pub software_features: BTreeMap<SoftwareFeature, SoftwareFeatureState>,
    pub beacon_seeds: Vec<BeaconSeed>,
    /// The Bluetooth public address, as "01:23:45:67:89:AB". Empty if the device
    /// has no synced address.
    pub bluetooth_public_address: String,
}

/// `RemoteDeviceList`.
pub type RemoteDeviceList = Vec<RemoteDevice>;

impl RemoteDevice {
    /// `GenerateDeviceId()`: the base64 of the public key.
    pub fn generate_device_id(public_key: &[u8]) -> String {
        base64_encode(public_key)
    }

    /// `DerivePublicKey()`: the public key that gives `device_id`, or empty if
    /// `device_id` is not valid base64.
    pub fn derive_public_key(device_id: &str) -> Vec<u8> {
        base64_decode(device_id).unwrap_or_default()
    }

    /// `GetDeviceId()`.
    pub fn get_device_id(&self) -> String {
        Self::generate_device_id(&self.public_key)
    }

    /// `operator<`. If at least one device has an Instance ID, the Instance IDs
    /// are compared. Otherwise the device IDs are compared. The device IDs are
    /// compared, not the public keys, because public keys can hold null bytes.
    pub fn is_less_than(&self, other: &Self) -> bool {
        if !self.instance_id.is_empty() || !other.instance_id.is_empty() {
            return self.instance_id < other.instance_id;
        }
        self.get_device_id() < other.get_device_id()
    }
}

impl PartialOrd for RemoteDevice {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.is_less_than(other) {
            Some(Ordering::Less)
        } else if other.is_less_than(self) {
            Some(Ordering::Greater)
        } else {
            Some(Ordering::Equal)
        }
    }
}
