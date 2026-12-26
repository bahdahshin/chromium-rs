// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_dbus_client_unittest.cc`.

use std::collections::BTreeMap;

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use super::{get_dbus_type_info, FlossDeviceId};

#[test]
fn get_dbus_type_info_containers() {
    // TEST_F(FlossDBusClientTest, GetDBusTypeInfoContainers).
    let vec_type_info = get_dbus_type_info::<Vec<BluetoothUuid>>();
    assert_eq!("aay", vec_type_info.dbus_signature);
    assert_eq!("vector<BluetoothUUID>", vec_type_info.type_name);

    let map_type_info = get_dbus_type_info::<BTreeMap<u8, BTreeMap<String, Vec<u16>>>>();
    assert_eq!("a{ya{saq}}", map_type_info.dbus_signature);
    assert_eq!(
        "map<uint8_t, map<string, vector<uint16>>>",
        map_type_info.type_name
    );

    let vec_dict_type_info = get_dbus_type_info::<Vec<FlossDeviceId>>();
    assert_eq!("aa{sv}", vec_dict_type_info.dbus_signature);
    assert_eq!("vector<FlossDeviceId>", vec_dict_type_info.type_name);
}
