// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the SDP record helpers. The C++ file has no unit tests. The D-Bus
//! encodings are not run here, since this crate has no D-Bus library to drive
//! them with (see the crate documentation).

use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

use crate::floss_sdp_types::{
    get_header_overlay_from_sdp_record, get_uuid_from_sdp_record, BtSdpDipRecord,
    BtSdpHeaderOverlay, BtSdpMasRecord, BtSdpRecord, BtSdpType,
};

fn header_with_uuid(uuid: &str) -> BtSdpHeaderOverlay {
    BtSdpHeaderOverlay {
        uuid: BluetoothUuid::new(uuid),
        service_name: "service".to_string(),
        ..BtSdpHeaderOverlay::default()
    }
}

#[test]
fn sdp_type_values_match_floss() {
    assert_eq!(BtSdpType::RAW.raw(), 0);
    assert_eq!(BtSdpType::MAP_MAS.raw(), 1);
    assert_eq!(BtSdpType::MAP_MNS.raw(), 2);
    assert_eq!(BtSdpType::PBAP_PSE.raw(), 3);
    assert_eq!(BtSdpType::PBAP_PCE.raw(), 4);
    assert_eq!(BtSdpType::OPP_SERVER.raw(), 5);
    assert_eq!(BtSdpType::SAP_SERVER.raw(), 6);
    assert_eq!(BtSdpType::DIP.raw(), 7);
}

#[test]
fn sdp_type_keeps_values_that_are_not_named() {
    // A C++ enum class of uint32_t holds any value that is read.
    assert_eq!(BtSdpType::from_raw(99).raw(), 99);
    assert_ne!(BtSdpType::from_raw(99), BtSdpType::RAW);
}

#[test]
fn header_overlay_of_a_raw_record_is_the_record() {
    let header = header_with_uuid("1132");
    let record = BtSdpRecord::Header(header.clone());
    assert_eq!(get_header_overlay_from_sdp_record(&record), header);
    assert_eq!(
        get_uuid_from_sdp_record(&record),
        BluetoothUuid::new("1132")
    );
}

#[test]
fn header_overlay_of_each_record_type_is_its_hdr_field() {
    let mas = BtSdpMasRecord {
        hdr: header_with_uuid("1132"),
        mas_instance_id: 3,
        supported_features: 0x1f,
        supported_message_types: 0x7,
    };
    let record = BtSdpRecord::Mas(mas.clone());
    assert_eq!(get_header_overlay_from_sdp_record(&record), mas.hdr);
    assert_eq!(
        get_uuid_from_sdp_record(&record),
        BluetoothUuid::new("1132")
    );

    let dip = BtSdpDipRecord {
        hdr: header_with_uuid("1200"),
        spec_id: 0x0103,
        vendor: 0x18d1,
        vendor_id_source: 1,
        product: 0x4ee7,
        version: 0x0100,
        primary_record: true,
    };
    let record = BtSdpRecord::Dip(dip.clone());
    assert_eq!(
        get_uuid_from_sdp_record(&record),
        BluetoothUuid::new("1200")
    );
    assert_eq!(get_header_overlay_from_sdp_record(&record), dip.hdr);
}
