// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/nearby/public/cpp/nearby_client_uuids.{h,cc}`.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

const DATA_MIGRATION_UUID: &str = "60c68e7e-5acc-3ac1-a505-5d3beb02fec4";
const NEARBY_SHARING_UUID: &str = "a82efa21-ae5c-3dde-9bbc-f16da7b16c5a";
const SECURE_CHANNEL_UUID: &str = "a384bd4f-41ea-3b02-8901-8c2ed9a79970";
const QUICK_START_UUID: &str = "5e164731-1999-3405-9061-08a610fd3787";
const COPRESENCE_SERVICE_UUID: &str = "0000fef3-0000-1000-8000-00805f9b34fb";

/// `GetNearbyClientUuids`: the UUIDs of the clients of Nearby, in C++ order.
pub fn get_nearby_client_uuids() -> &'static [BluetoothUuid] {
    static UUIDS: OnceLock<Vec<BluetoothUuid>> = OnceLock::new();
    UUIDS.get_or_init(|| {
        vec![
            BluetoothUuid::new(DATA_MIGRATION_UUID),
            BluetoothUuid::new(NEARBY_SHARING_UUID),
            BluetoothUuid::new(SECURE_CHANNEL_UUID),
            BluetoothUuid::new(QUICK_START_UUID),
            BluetoothUuid::new(COPRESENCE_SERVICE_UUID),
        ]
    })
}

/// `IsNearbyClientUuid`: true when `uuid` is one of the client UUIDs.
pub fn is_nearby_client_uuid(uuid: &BluetoothUuid) -> bool {
    static SET: OnceLock<BTreeSet<BluetoothUuid>> = OnceLock::new();
    SET.get_or_init(|| get_nearby_client_uuids().iter().cloned().collect())
        .contains(uuid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_five_uuids_in_order() {
        let uuids = get_nearby_client_uuids();
        assert_eq!(5, uuids.len());
        assert_eq!(DATA_MIGRATION_UUID, uuids[0].canonical_value());
        assert_eq!(COPRESENCE_SERVICE_UUID, uuids[4].canonical_value());
    }

    #[test]
    fn every_listed_uuid_is_a_client_uuid() {
        for uuid in get_nearby_client_uuids() {
            assert!(is_nearby_client_uuid(uuid));
        }
    }

    #[test]
    fn short_form_of_copresence_uuid_matches() {
        assert!(is_nearby_client_uuid(&BluetoothUuid::new("FEF3")));
    }

    #[test]
    fn other_uuid_is_not_a_client_uuid() {
        assert!(!is_nearby_client_uuid(&BluetoothUuid::new("180d")));
        assert!(!is_nearby_client_uuid(&BluetoothUuid::default()));
    }
}
