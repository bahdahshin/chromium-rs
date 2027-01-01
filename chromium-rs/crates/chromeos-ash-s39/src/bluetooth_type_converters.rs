// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/bluetooth/bluetooth_type_converters.h`
//! and `.cc`: the conversions between the ARC Bluetooth mojom types, the BlueZ
//! service records and attributes, and the Floss SDP records.
//!
//! The C++ `TypeConverter` specialisations are free functions here. Where the
//! C++ returns a `...Ptr` (a `std::unique_ptr` to a mojom struct), the function
//! returns a `Box`.
//!
//! The mojom types of `chromeos/ash/experiences/arc/mojom/bluetooth.mojom` are
//! not generated in this tree. They are mirrored below with the same fields.
//! `bdaddr_t` of `<bluetooth/bluetooth.h>` is mirrored as [`Bdaddr`].

use std::collections::BTreeMap;

use chromium_base::value::Value;
use device_bluetooth_s1::bluetooth_address::parse_bluetooth_address;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::bluez::service_attribute_value::{
    BluetoothServiceAttributeValueBlueZ as Attr, Sequence, Type as AttrType,
};
use device_bluetooth_s1::bluez::service_record::BluetoothServiceRecordBlueZ as Record;
use device_bluetooth_s5::floss_sdp_types::{
    BtSdpDipRecord, BtSdpHeaderOverlay, BtSdpMasRecord, BtSdpMnsRecord, BtSdpOpsRecord,
    BtSdpPceRecord, BtSdpPseRecord, BtSdpRecord, BtSdpSapRecord, BtSdpType,
};

/// `arc::kBluetoothSDPMaxDepth`.
pub const BLUETOOTH_SDP_MAX_DEPTH: usize = 32;

/// The size of a Bluetooth address, in bytes.
const ADDRESS_SIZE: usize = 6;
/// The address that a mojom address of the wrong size becomes.
const INVALID_ADDRESS: &str = "00:00:00:00:00:00";

// SDP service attribute ids, from the anonymous namespace of the .cc file.
const SERVICE_CLASS_ID_LIST: u16 = 0x0001;
const PROTOCOL_DESC_LIST: u16 = 0x0004;
const BROWSE_GROUP_LIST: u16 = 0x0005;
const BT_PROFILE_DESC_LIST: u16 = 0x0009;
const SERVICE_NAME: u16 = 0x0100;

// The attribute ids and UUIDs of the header, in namespace `mojo`.
pub const ATTR_ID_SERVICE_NAME: u16 = 0x0100;
pub const ATTR_ID_SERVICE_CLASS_ID_LIST: u16 = 0x0001;
pub const ATTR_ID_SERVICE_ID: u16 = 0x0003;
pub const ATTR_ID_PROTOCOL_DESC_LIST: u16 = 0x0004;
pub const ATTR_ID_BT_PROFILE_DESC_LIST: u16 = 0x0009;
pub const ATTR_ID_SERVICE_DESCRIPTION: u16 = 0x0101;
/// Device Identification (DI).
pub const ATTR_ID_SPECIFICATION_ID: u16 = 0x0200;
pub const ATTR_ID_VENDOR_ID: u16 = 0x0201;
pub const ATTR_ID_PRODUCT_ID: u16 = 0x0202;
pub const ATTR_ID_PRODUCT_VERSION: u16 = 0x0203;
pub const ATTR_ID_PRIMARY_RECORD: u16 = 0x0204;
pub const ATTR_ID_VENDOR_ID_SOURCE: u16 = 0x0205;
pub const ATTR_ID_SUPPORTED_FORMATS_LIST: u16 = 0x0303;
/// HFP, BIP.
pub const ATTR_ID_SUPPORTED_FEATURES: u16 = 0x0311;
/// Phone book access Profile.
pub const ATTR_ID_SUPPORTED_REPOSITORIES: u16 = 0x0314;
/// MAP profile.
pub const ATTR_ID_MAS_INSTANCE_ID: u16 = 0x0315;
/// MAP profile.
pub const ATTR_ID_SUPPORTED_MSG_TYPE: u16 = 0x0316;
/// MAP profile.
pub const ATTR_ID_MAP_SUPPORTED_FEATURES: u16 = 0x0317;
/// PBAP profile.
pub const ATTR_ID_PBAP_SUPPORTED_FEATURES: u16 = 0x0317;
pub const ATTR_ID_GOEP_L2CAP_PSM: u16 = 0x0200;
pub const UUID_PBAP_PCE: u16 = 0x112E;
pub const UUID_PBAP_PSE: u16 = 0x112F;
pub const UUID_MAP_MAS: u16 = 0x1132;
pub const UUID_SAP: u16 = 0x112D;
pub const UUID_SPP: u16 = 0x1101;
pub const UUID_DIP: u16 = 0x1200;
pub const UUID_MAP_MNS: u16 = 0x1133;
/// Common 16-bit protocol UUIDs.
pub const UUID_PROTOCOL_RFCOMM: u16 = 0x0003;
pub const UUID_PROTOCOL_OBEX: u16 = 0x0008;
pub const UUID_PROTOCOL_BNEP: u16 = 0x000F;
pub const UUID_PROTOCOL_HIDP: u16 = 0x0011;
pub const UUID_PROTOCOL_AVCTP: u16 = 0x0017;
pub const UUID_PROTOCOL_AVDTP: u16 = 0x0019;
pub const UUID_PROTOCOL_L2CAP: u16 = 0x0100;
pub const UUID_PROTOCOL_ATT: u16 = 0x0007;
/// MAP profile.
pub const UUID_SERVCLASS_MAP_PROFILE: u16 = 0x1134;
pub const UUID_SERVCLASS_PHONE_ACCESS: u16 = 0x1130;
pub const UUID_SERVCLASS_OBEX_OBJECT_PUSH: u16 = 0x1105;
/// SIM Access profile.
pub const UUID_SERVCLASS_SAP: u16 = 0x112D;

/// `bdaddr_t` of `<bluetooth/bluetooth.h>`: six bytes, least significant
/// first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bdaddr {
    /// `b`.
    pub b: [u8; ADDRESS_SIZE],
}

/// `arc::mojom::BluetoothAddress`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BluetoothAddress {
    /// `address`: the bytes, most significant first.
    pub address: Vec<u8>,
}

/// `arc::mojom::BluetoothAddressPtr`.
pub type BluetoothAddressPtr = Box<BluetoothAddress>;

/// `arc::mojom::BluetoothSdpAttributeType`. The values are those of the BlueZ
/// `Type`, as the C++ assigns one to the other.
pub type BluetoothSdpAttributeType = AttrType;

/// `arc::mojom::BluetoothSdpAttribute`. `sequence` holds the elements of a
/// sequence attribute, and `value` is unset for a sequence.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BluetoothSdpAttribute {
    /// `type`.
    pub type_: BluetoothSdpAttributeType,
    /// `type_size`.
    pub type_size: u32,
    /// `sequence`.
    pub sequence: Vec<BluetoothSdpAttribute>,
    /// `deprecated_json_value`.
    pub deprecated_json_value: Option<String>,
    /// `value`.
    pub value: Option<Value>,
}

/// `arc::mojom::BluetoothSdpAttributePtr`.
pub type BluetoothSdpAttributePtr = Box<BluetoothSdpAttribute>;

/// `arc::mojom::BluetoothSdpRecord`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BluetoothSdpRecord {
    /// `attrs`, by attribute id.
    pub attrs: BTreeMap<u16, BluetoothSdpAttribute>,
}

/// `arc::mojom::BluetoothSdpRecordPtr`.
pub type BluetoothSdpRecordPtr = Box<BluetoothSdpRecord>;

/// `base::Value::GetInt()`, which CHECKs that the value is an integer.
///
/// # Panics
///
/// When the value is not an integer.
fn check_int(value: &Value) -> i32 {
    let Some(number) = value.as_int() else {
        panic!("CHECK failed: the value is not an integer");
    };
    number
}

/// `base::Value::GetString()`, which CHECKs that the value is a string.
///
/// # Panics
///
/// When the value is not a string.
fn check_str(value: &Value) -> &str {
    let Some(text) = value.as_str() else {
        panic!("CHECK failed: the value is not a string");
    };
    text
}

/// `base::Value::GetBool()`, which CHECKs that the value is a boolean.
///
/// # Panics
///
/// When the value is not a boolean.
fn check_bool(value: &Value) -> bool {
    let Some(flag) = value.as_bool() else {
        panic!("CHECK failed: the value is not a boolean");
    };
    flag
}

/// `BluetoothServiceAttributeValueBlueZ(type, size, value)` for a type that
/// is not a sequence.
fn leaf(type_: AttrType, size: usize, value: Value) -> Attr {
    Attr::new(type_, size, Some(value)).unwrap_or_default()
}

/// `TypeConverter<BluetoothAddressPtr, std::string>::Convert`.
pub fn address_from_string(address: &str) -> BluetoothAddressPtr {
    let mut bytes = vec![0u8; ADDRESS_SIZE];
    if !parse_bluetooth_address(address.as_bytes(), &mut bytes) {
        bytes.clear();
    }
    Box::new(BluetoothAddress { address: bytes })
}

/// `TypeConverter<std::string, BluetoothAddress>::Convert`.
pub fn address_to_string(address: &BluetoothAddress) -> String {
    if address.address.len() != ADDRESS_SIZE {
        return INVALID_ADDRESS.to_string();
    }
    address
        .address
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// `TypeConverter<BluetoothAddressPtr, bdaddr_t>::Convert`: the bytes in
/// reverse order.
pub fn address_from_bdaddr(address: &Bdaddr) -> BluetoothAddressPtr {
    Box::new(BluetoothAddress {
        address: address.b.iter().rev().copied().collect(),
    })
}

/// `TypeConverter<bdaddr_t, BluetoothAddress>::Convert`: the bytes in reverse
/// order. The C++ writes every byte it reads into `b`. Here a short address
/// leaves the rest of `b` zero, and only the first six bytes are used.
pub fn bdaddr_from_address(address: &BluetoothAddress) -> Bdaddr {
    let mut result = Bdaddr::default();
    for (dst, src) in result.b.iter_mut().zip(address.address.iter().rev()) {
        *dst = *src;
    }
    result
}

/// `TypeConverter<BluetoothSdpAttributePtr, BluetoothServiceAttributeValueBlueZ>`
/// `::Convert(attr, depth)`. A sequence deeper than
/// [`BLUETOOTH_SDP_MAX_DEPTH`] becomes a null attribute.
///
/// # Panics
///
/// When the value of a non-sequence attribute does not have the type that its
/// attribute type needs, as the C++ `GetInt()`, `GetString()` and `GetBool()`
/// CHECK.
pub fn sdp_attribute_from_bluez(attr: &Attr, depth: usize) -> BluetoothSdpAttributePtr {
    let mut result = BluetoothSdpAttribute {
        type_: attr.type_(),
        type_size: attr.size() as u32,
        ..Default::default()
    };
    match result.type_ {
        AttrType::Null => {
            result.value = Some(Value::Null);
        }
        AttrType::Uint | AttrType::Int => {
            result.value = Some(Value::Int(check_int(attr.value())));
        }
        AttrType::Url | AttrType::Uuid | AttrType::String => {
            result.value = Some(Value::String(check_str(attr.value()).to_string()));
        }
        AttrType::Bool => {
            result.value = Some(Value::Bool(check_bool(attr.value())));
        }
        AttrType::Sequence => {
            if depth + 1 >= BLUETOOTH_SDP_MAX_DEPTH {
                return sdp_attribute_from_bluez(&Attr::default(), 0);
            }
            for child in attr.sequence() {
                result
                    .sequence
                    .push(*sdp_attribute_from_bluez(child, depth + 1));
            }
            result.type_size = result.sequence.len() as u32;
        }
    }
    Box::new(result)
}

/// `TypeConverter<BluetoothServiceAttributeValueBlueZ, BluetoothSdpAttributePtr>`
/// `::Convert(attr, depth)`.
pub fn bluez_attribute_from_sdp(attr: &BluetoothSdpAttribute, depth: usize) -> Attr {
    let type_ = attr.type_;
    if type_ != AttrType::Sequence && attr.value.is_none() {
        return Attr::default();
    }
    match type_ {
        AttrType::Null => Attr::default(),
        AttrType::Uint
        | AttrType::Int
        | AttrType::Url
        | AttrType::Uuid
        | AttrType::String
        | AttrType::Bool => {
            let value = attr.value.clone().unwrap_or(Value::Null);
            leaf(type_, attr.type_size as usize, value)
        }
        AttrType::Sequence => {
            if depth + 1 >= BLUETOOTH_SDP_MAX_DEPTH || attr.sequence.is_empty() {
                return Attr::default();
            }
            let sequence: Sequence = attr
                .sequence
                .iter()
                .map(|child| bluez_attribute_from_sdp(child, depth + 1))
                .collect();
            Attr::from_sequence(Box::new(sequence))
        }
    }
}

/// `TypeConverter<BluetoothSdpRecordPtr, BluetoothServiceRecordBlueZ>::Convert`.
/// Only the attributes that Android supports are copied.
pub fn sdp_record_from_bluez(record: &Record) -> BluetoothSdpRecordPtr {
    let mut result = BluetoothSdpRecord::default();
    for id in record.get_attribute_ids() {
        match id {
            SERVICE_CLASS_ID_LIST
            | PROTOCOL_DESC_LIST
            | BROWSE_GROUP_LIST
            | BT_PROFILE_DESC_LIST
            | SERVICE_NAME => {
                if let Some(value) = record.get_attribute_value(id) {
                    result.attrs.insert(id, *sdp_attribute_from_bluez(value, 0));
                }
            }
            _ => {}
        }
    }
    Box::new(result)
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, BluetoothSdpRecordPtr>::Convert`.
///
/// An attribute id that Android does not support is skipped. The C++ reaches
/// `NOTREACHED()` there.
pub fn bluez_record_from_sdp(record: &BluetoothSdpRecord) -> Record {
    let mut record_bluez = Record::default();
    for (id, attr) in &record.attrs {
        match *id {
            SERVICE_CLASS_ID_LIST
            | PROTOCOL_DESC_LIST
            | BROWSE_GROUP_LIST
            | BT_PROFILE_DESC_LIST
            | SERVICE_NAME => {
                record_bluez.add_record_entry(*id, bluez_attribute_from_sdp(attr, 0));
            }
            _ => {}
        }
    }
    record_bluez
}

/// `TypeConverter<floss::BtSdpHeaderOverlay, BluetoothServiceRecordBlueZ>`
/// `::Convert`. The overlay of a record with no relevant attributes is a raw
/// one with the default values.
pub fn header_overlay_from_bluez(bluez_record: &Record) -> BtSdpHeaderOverlay {
    let mut record_overlay = BtSdpHeaderOverlay {
        sdp_type: BtSdpType::RAW,
        service_name_length: 0,
        service_name: String::new(),
        rfcomm_channel_number: 0,
        l2cap_psm: -1,
        profile_version: 0,
        ..Default::default()
    };
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SERVICE_NAME) {
        if let Some(service_name) = attribute.value().as_str() {
            record_overlay.service_name = service_name.to_string();
            record_overlay.service_name_length = attribute.size() as u32;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SERVICE_CLASS_ID_LIST) {
        for serv_id in attribute.sequence() {
            if let Some(uuid) = serv_id.value().as_str() {
                record_overlay.uuid = BluetoothUuid::new(uuid);
                break;
            }
        }
    }
    if let Some(maybe_protocol_list) = bluez_record.get_attribute_value(ATTR_ID_PROTOCOL_DESC_LIST)
    {
        if maybe_protocol_list.type_() == AttrType::Sequence {
            for protocol_record in maybe_protocol_list.sequence() {
                if protocol_record.type_() != AttrType::Sequence {
                    continue;
                }
                let protocol_record_sequence = protocol_record.sequence();
                // At least two values: the UUID itself and the channel number.
                let [first, second, ..] = protocol_record_sequence else {
                    continue;
                };
                let Some(uuid) = first.value().as_str() else {
                    continue;
                };
                let uuid_as_bytes = BluetoothUuid::new(uuid).get_bytes();
                if uuid_as_bytes.is_empty() {
                    break;
                }
                let (Some(&high), Some(&low)) = (uuid_as_bytes.get(2), uuid_as_bytes.get(3)) else {
                    continue;
                };
                if ((u16::from(high) << 8) | u16::from(low)) != UUID_PROTOCOL_RFCOMM {
                    continue;
                }
                let Some(channel_number) = second.value().as_int() else {
                    continue;
                };
                record_overlay.rfcomm_channel_number = channel_number;
            }
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_GOEP_L2CAP_PSM) {
        if let Some(l2cap_psm) = attribute.value().as_int() {
            record_overlay.l2cap_psm = l2cap_psm;
        }
    }
    record_overlay
}

/// The profile version of `profile_uuid` in the profile descriptor list, from
/// the Core Specification V 5.3 | Vol 3, Part B, Section 5.1.11.
///
/// The C++ `GetInt()` on the UUID of a descriptor CHECKs that it is an
/// integer. Here a UUID that is not an integer does not match.
fn get_profile_version_from_bluez_record(bluez_record: &Record, profile_uuid: u16) -> Option<i32> {
    let profile_list = bluez_record.get_attribute_value(ATTR_ID_BT_PROFILE_DESC_LIST)?;
    if !profile_list.is_sequence() {
        return None;
    }
    for profile in profile_list.sequence() {
        if !profile.is_sequence() {
            continue;
        }
        let profile_descriptor = profile.sequence();
        let [first, second, ..] = profile_descriptor else {
            continue;
        };
        if first.type_() != AttrType::Uuid {
            continue;
        }
        if first.value().as_int() != Some(i32::from(profile_uuid)) {
            continue;
        }
        if second.type_() != AttrType::Uint {
            continue;
        }
        return second.value().as_int();
    }
    None
}

/// `MakeDescListForBlueZRecord`: a list that holds one descriptor of the
/// profile or protocol and its version.
///
/// The C++ writes the id in decimal (`base::NumberToString`) and reads it as
/// the hexadecimal digits of a UUID. That is kept here.
fn make_desc_list_for_bluez_record(profile_or_protocol_uuid: u16, version: i32) -> Attr {
    let mut maybe_short_uuid = profile_or_protocol_uuid.to_string();
    let padding = 4usize.saturating_sub(maybe_short_uuid.len());
    maybe_short_uuid.insert_str(0, &"0".repeat(padding));
    let full_uuid = BluetoothUuid::new(&maybe_short_uuid)
        .canonical_value()
        .to_string();

    let descriptor = vec![
        leaf(
            AttrType::Uuid,
            full_uuid.len(),
            Value::String(full_uuid.clone()),
        ),
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&version),
            Value::Int(version),
        ),
    ];
    let desc_list: Sequence = vec![Attr::from_sequence(Box::new(descriptor))];
    Attr::from_sequence(Box::new(desc_list))
}

/// `TypeConverter<floss::BtSdpMasRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn mas_record_from_bluez(bluez_record: &Record) -> BtSdpMasRecord {
    let mut mas_record = BtSdpMasRecord {
        hdr: header_overlay_from_bluez(bluez_record),
        ..Default::default()
    };
    mas_record.hdr.sdp_type = BtSdpType::MAP_MAS;
    mas_record.mas_instance_id = 0;
    mas_record.supported_features = 0x0000_001F;
    mas_record.supported_message_types = 0;
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_MAS_INSTANCE_ID) {
        if let Some(mas_instance_id) = attribute.value().as_int() {
            mas_record.mas_instance_id = mas_instance_id as u32;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SUPPORTED_MSG_TYPE) {
        if let Some(supported_message_types) = attribute.value().as_int() {
            mas_record.supported_message_types = supported_message_types as u32;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_MAP_SUPPORTED_FEATURES) {
        if let Some(supported_features) = attribute.value().as_int() {
            mas_record.supported_features = supported_features as u32;
        }
    }
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_MAP_PROFILE)
    {
        mas_record.hdr.profile_version = profile_version;
    }
    mas_record
}

/// `TypeConverter<floss::BtSdpMnsRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn mns_record_from_bluez(bluez_record: &Record) -> BtSdpMnsRecord {
    let mut mns_record = BtSdpMnsRecord {
        hdr: header_overlay_from_bluez(bluez_record),
        ..Default::default()
    };
    mns_record.hdr.sdp_type = BtSdpType::MAP_MNS;
    mns_record.supported_features = 0x0000_001F;
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_MAP_SUPPORTED_FEATURES) {
        if let Some(supported_features) = attribute.value().as_int() {
            mns_record.supported_features = supported_features as u32;
        }
    }
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_MAP_PROFILE)
    {
        mns_record.hdr.profile_version = profile_version;
    }
    mns_record
}

/// `TypeConverter<floss::BtSdpPseRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn pse_record_from_bluez(bluez_record: &Record) -> BtSdpPseRecord {
    let mut pse_record = BtSdpPseRecord {
        hdr: header_overlay_from_bluez(bluez_record),
        ..Default::default()
    };
    pse_record.hdr.sdp_type = BtSdpType::PBAP_PSE;
    pse_record.supported_features = 0x0000_0003;
    pse_record.supported_repositories = 0;
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SUPPORTED_REPOSITORIES) {
        if let Some(supported_repositories) = attribute.value().as_int() {
            pse_record.supported_repositories = supported_repositories as u32;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SUPPORTED_FEATURES) {
        if let Some(supported_features) = attribute.value().as_int() {
            pse_record.supported_features = supported_features as u32;
        }
    }
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_PHONE_ACCESS)
    {
        pse_record.hdr.profile_version = profile_version;
    }
    pse_record
}

/// `TypeConverter<floss::BtSdpPceRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn pce_record_from_bluez(bluez_record: &Record) -> BtSdpPceRecord {
    let mut pce_record = BtSdpPceRecord {
        hdr: header_overlay_from_bluez(bluez_record),
    };
    pce_record.hdr.sdp_type = BtSdpType::PBAP_PCE;
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_PHONE_ACCESS)
    {
        pce_record.hdr.profile_version = profile_version;
    }
    pce_record
}

/// `TypeConverter<floss::BtSdpOpsRecord, BluetoothServiceRecordBlueZ>::Convert`.
/// The list of supported formats is not converted, as in the C++.
pub fn ops_record_from_bluez(bluez_record: &Record) -> BtSdpOpsRecord {
    let mut ops_record = BtSdpOpsRecord {
        hdr: header_overlay_from_bluez(bluez_record),
        ..Default::default()
    };
    ops_record.hdr.sdp_type = BtSdpType::OPP_SERVER;
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_OBEX_OBJECT_PUSH)
    {
        ops_record.hdr.profile_version = profile_version;
    }
    ops_record
}

/// `TypeConverter<floss::BtSdpSapRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn sap_record_from_bluez(bluez_record: &Record) -> BtSdpSapRecord {
    let mut sap_record = BtSdpSapRecord {
        hdr: header_overlay_from_bluez(bluez_record),
    };
    sap_record.hdr.sdp_type = BtSdpType::SAP_SERVER;
    if let Some(profile_version) =
        get_profile_version_from_bluez_record(bluez_record, UUID_SERVCLASS_SAP)
    {
        sap_record.hdr.profile_version = profile_version;
    }
    sap_record
}

/// `TypeConverter<floss::BtSdpDipRecord, BluetoothServiceRecordBlueZ>::Convert`.
pub fn dip_record_from_bluez(bluez_record: &Record) -> BtSdpDipRecord {
    let mut dip_record = BtSdpDipRecord {
        hdr: header_overlay_from_bluez(bluez_record),
        ..Default::default()
    };
    dip_record.hdr.sdp_type = BtSdpType::DIP;
    dip_record.spec_id = 0;
    dip_record.vendor = 0;
    dip_record.vendor_id_source = 0;
    dip_record.product = 0;
    dip_record.version = 0;
    dip_record.primary_record = false;
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SPECIFICATION_ID) {
        if let Some(spec_id) = attribute.value().as_int() {
            dip_record.spec_id = spec_id as u16;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_VENDOR_ID) {
        if let Some(vendor) = attribute.value().as_int() {
            dip_record.vendor = vendor as u16;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_VENDOR_ID_SOURCE) {
        if let Some(vendor_id_source) = attribute.value().as_int() {
            dip_record.vendor_id_source = vendor_id_source as u16;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_PRODUCT_ID) {
        if let Some(product) = attribute.value().as_int() {
            dip_record.product = product as u16;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_PRODUCT_VERSION) {
        if let Some(version) = attribute.value().as_int() {
            dip_record.version = version as u16;
        }
    }
    if let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_PRIMARY_RECORD) {
        if let Some(primary_record) = attribute.value().as_bool() {
            dip_record.primary_record = primary_record;
        }
    }
    dip_record
}

/// `TypeConverter<floss::BtSdpRecord, BluetoothServiceRecordBlueZ>::Convert`.
/// A record without a service id is a header overlay. A record whose service
/// id is unknown is the default record, which is a header overlay too.
pub fn floss_record_from_bluez(bluez_record: &Record) -> BtSdpRecord {
    let Some(attribute) = bluez_record.get_attribute_value(ATTR_ID_SERVICE_ID) else {
        return BtSdpRecord::Header(header_overlay_from_bluez(bluez_record));
    };
    let Some(service_id) = attribute.value().as_int() else {
        return BtSdpRecord::Header(BtSdpHeaderOverlay::default());
    };
    match u16::try_from(service_id) {
        Ok(UUID_MAP_MAS) => BtSdpRecord::Mas(mas_record_from_bluez(bluez_record)),
        Ok(UUID_MAP_MNS) => BtSdpRecord::Mns(mns_record_from_bluez(bluez_record)),
        Ok(UUID_PBAP_PSE) => BtSdpRecord::Pse(pse_record_from_bluez(bluez_record)),
        Ok(UUID_PBAP_PCE) => BtSdpRecord::Pce(pce_record_from_bluez(bluez_record)),
        Ok(UUID_SPP) => BtSdpRecord::Ops(ops_record_from_bluez(bluez_record)),
        Ok(UUID_SAP) => BtSdpRecord::Sap(sap_record_from_bluez(bluez_record)),
        Ok(UUID_DIP) => BtSdpRecord::Dip(dip_record_from_bluez(bluez_record)),
        _ => BtSdpRecord::Header(BtSdpHeaderOverlay::default()),
    }
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpHeaderOverlay>`
/// `::Convert`. The L2CAP protocol descriptor takes the RFCOMM channel number
/// as its version, as in the C++.
pub fn bluez_record_from_header_overlay(record: &BtSdpHeaderOverlay) -> Record {
    let mut bluez_record = Record::default();
    bluez_record.add_record_entry(
        ATTR_ID_SERVICE_NAME,
        leaf(
            AttrType::String,
            record.service_name_length as usize,
            Value::String(record.service_name.clone()),
        ),
    );
    let uuid = record.uuid.canonical_value();
    let seq: Sequence = vec![leaf(
        AttrType::Uuid,
        uuid.len(),
        Value::String(uuid.to_string()),
    )];
    bluez_record.add_record_entry(
        ATTR_ID_SERVICE_CLASS_ID_LIST,
        Attr::from_sequence(Box::new(seq)),
    );
    if record.rfcomm_channel_number > 0 {
        bluez_record.add_record_entry(
            ATTR_ID_PROTOCOL_DESC_LIST,
            make_desc_list_for_bluez_record(UUID_PROTOCOL_RFCOMM, record.rfcomm_channel_number),
        );
    }
    if record.l2cap_psm > -1 {
        bluez_record.add_record_entry(
            ATTR_ID_GOEP_L2CAP_PSM,
            leaf(
                AttrType::Uint,
                std::mem::size_of_val(&record.l2cap_psm),
                Value::Int(record.l2cap_psm),
            ),
        );
        bluez_record.add_record_entry(
            ATTR_ID_PROTOCOL_DESC_LIST,
            make_desc_list_for_bluez_record(UUID_PROTOCOL_L2CAP, record.rfcomm_channel_number),
        );
    }
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpMasRecord>::Convert`.
pub fn bluez_record_from_mas(record: &BtSdpMasRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(UUID_SERVCLASS_MAP_PROFILE, record.hdr.profile_version),
    );
    bluez_record.add_record_entry(
        ATTR_ID_MAS_INSTANCE_ID,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.mas_instance_id),
            Value::Int(record.mas_instance_id as i32),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_SUPPORTED_MSG_TYPE,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.supported_message_types),
            Value::Int(record.supported_message_types as i32),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_SUPPORTED_FEATURES,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.supported_features),
            Value::Int(record.supported_features as i32),
        ),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpMnsRecord>::Convert`.
pub fn bluez_record_from_mns(record: &BtSdpMnsRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(UUID_SERVCLASS_MAP_PROFILE, record.hdr.profile_version),
    );
    bluez_record.add_record_entry(
        ATTR_ID_SUPPORTED_FEATURES,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.supported_features),
            Value::Int(record.supported_features as i32),
        ),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpPseRecord>::Convert`.
pub fn bluez_record_from_pse(record: &BtSdpPseRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(UUID_SERVCLASS_PHONE_ACCESS, record.hdr.profile_version),
    );
    bluez_record.add_record_entry(
        ATTR_ID_SUPPORTED_REPOSITORIES,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.supported_repositories),
            Value::Int(record.supported_repositories as i32),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_SUPPORTED_FEATURES,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.supported_features),
            Value::Int(record.supported_features as i32),
        ),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpPceRecord>::Convert`.
pub fn bluez_record_from_pce(record: &BtSdpPceRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(UUID_SERVCLASS_PHONE_ACCESS, record.hdr.profile_version),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpOpsRecord>::Convert`.
/// The supported formats are not converted, as in the C++.
pub fn bluez_record_from_ops(record: &BtSdpOpsRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(
            UUID_SERVCLASS_OBEX_OBJECT_PUSH,
            record.hdr.profile_version,
        ),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpSapRecord>::Convert`.
pub fn bluez_record_from_sap(record: &BtSdpSapRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_BT_PROFILE_DESC_LIST,
        make_desc_list_for_bluez_record(UUID_SERVCLASS_SAP, record.hdr.profile_version),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpDipRecord>::Convert`.
pub fn bluez_record_from_dip(record: &BtSdpDipRecord) -> Record {
    let mut bluez_record = bluez_record_from_header_overlay(&record.hdr);
    bluez_record.add_record_entry(
        ATTR_ID_SPECIFICATION_ID,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.spec_id),
            Value::Int(i32::from(record.spec_id)),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_VENDOR_ID,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.vendor),
            Value::Int(i32::from(record.vendor)),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_VENDOR_ID_SOURCE,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.vendor_id_source),
            Value::Int(i32::from(record.vendor_id_source)),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_PRODUCT_ID,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.product),
            Value::Int(i32::from(record.product)),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_PRODUCT_VERSION,
        leaf(
            AttrType::Uint,
            std::mem::size_of_val(&record.version),
            Value::Int(i32::from(record.version)),
        ),
    );
    bluez_record.add_record_entry(
        ATTR_ID_PRIMARY_RECORD,
        leaf(
            AttrType::Bool,
            std::mem::size_of_val(&record.primary_record),
            Value::Bool(record.primary_record),
        ),
    );
    bluez_record
}

/// `TypeConverter<BluetoothServiceRecordBlueZ, floss::BtSdpRecord>::Convert`:
/// the conversion of the alternative that the record holds.
pub fn bluez_record_from_floss(record: &BtSdpRecord) -> Record {
    match record {
        BtSdpRecord::Header(record) => bluez_record_from_header_overlay(record),
        BtSdpRecord::Mas(record) => bluez_record_from_mas(record),
        BtSdpRecord::Mns(record) => bluez_record_from_mns(record),
        BtSdpRecord::Pse(record) => bluez_record_from_pse(record),
        BtSdpRecord::Pce(record) => bluez_record_from_pce(record),
        BtSdpRecord::Ops(record) => bluez_record_from_ops(record),
        BtSdpRecord::Sap(record) => bluez_record_from_sap(record),
        BtSdpRecord::Dip(record) => bluez_record_from_dip(record),
    }
}

#[cfg(test)]
mod tests {
    //! Ports `bluetooth_type_converters_unittest.cc`.

    use super::*;

    const ADDRESS_STR: &str = "1A:2B:3C:4D:5E:6F";
    const INVALID_ADDRESS_STR: &str = "00:00:00:00:00:00";
    const ADDRESS_ARRAY: [u8; ADDRESS_SIZE] = [0x1a, 0x2b, 0x3c, 0x4d, 0x5e, 0x6f];
    const FILLER_BYTE: u8 = 0x79;

    /// `CreateDeepMojoSequenceAttribute`.
    fn create_deep_mojo_sequence_attribute(depth: usize) -> BluetoothSdpAttributePtr {
        let mut value = BluetoothSdpAttribute::default();
        if depth > 0 {
            value.type_ = AttrType::Sequence;
            value.value = Some(Value::Null);
            value
                .sequence
                .push(*create_deep_mojo_sequence_attribute(depth - 1));
            value.type_size = value.sequence.len() as u32;
        } else {
            let data: u16 = 3;
            value.type_ = AttrType::Uint;
            value.type_size = std::mem::size_of_val(&data) as u32;
            value.value = Some(Value::Int(i32::from(data)));
        }
        Box::new(value)
    }

    /// `GetDepthOfMojoAttribute`.
    fn get_depth_of_mojo_attribute(attribute: &BluetoothSdpAttribute) -> usize {
        let mut depth = 1;
        if attribute.type_ == AttrType::Sequence {
            for value in &attribute.sequence {
                depth = depth.max(get_depth_of_mojo_attribute(value) + 1);
            }
        }
        depth
    }

    /// `CreateDeepBlueZSequenceAttribute`.
    fn create_deep_bluez_sequence_attribute(depth: usize) -> Attr {
        if depth > 0 {
            let sequence: Sequence = vec![create_deep_bluez_sequence_attribute(depth - 1)];
            Attr::from_sequence(Box::new(sequence))
        } else {
            leaf(AttrType::Uint, std::mem::size_of::<u16>(), Value::Int(3))
        }
    }

    /// `GetDepthOfBlueZAttribute`.
    fn get_depth_of_bluez_attribute(attribute: &Attr) -> usize {
        let mut depth = 1;
        if attribute.type_() == AttrType::Sequence {
            for value in attribute.sequence() {
                depth = depth.max(get_depth_of_bluez_attribute(value) + 1);
            }
        }
        depth
    }

    #[test]
    fn convert_mojo_bluetooth_address_from_string() {
        let address_mojo = address_from_string(ADDRESS_STR);
        assert_eq!(address_mojo.address, ADDRESS_ARRAY.to_vec());
    }

    #[test]
    fn convert_mojo_bluetooth_address_to_string() {
        // The address is shorter than expected (invalid address).
        let mut address_mojo = BluetoothAddress {
            address: ADDRESS_ARRAY[..ADDRESS_SIZE - 1].to_vec(),
        };
        assert_eq!(INVALID_ADDRESS_STR, address_to_string(&address_mojo));

        // Success case.
        address_mojo.address.push(ADDRESS_ARRAY[ADDRESS_SIZE - 1]);
        assert_eq!(ADDRESS_STR, address_to_string(&address_mojo));

        // The address is longer than expected (invalid address).
        address_mojo.address.push(FILLER_BYTE);
        assert_eq!(INVALID_ADDRESS_STR, address_to_string(&address_mojo));
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_null_type() {
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Null,
            type_size: 0,
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Null, blue_z.type_());
        assert_eq!(0, blue_z.size());
        assert_eq!(&Value::Null, blue_z.value());
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_bool_type() {
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Bool,
            type_size: std::mem::size_of::<bool>() as u32,
            value: Some(Value::Bool(true)),
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Bool, blue_z.type_());
        assert_eq!(std::mem::size_of::<bool>(), blue_z.size());
        assert_eq!(&Value::Bool(true), blue_z.value());
        assert_eq!(Some(true), blue_z.value().as_bool());
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_uint_type() {
        const VALUE: u16 = 10;
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Uint,
            type_size: std::mem::size_of_val(&VALUE) as u32,
            value: Some(Value::Int(i32::from(VALUE))),
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Uint, blue_z.type_());
        assert_eq!(std::mem::size_of_val(&VALUE), blue_z.size());
        assert_eq!(Some(i32::from(VALUE)), blue_z.value().as_int());
        assert_eq!(VALUE, blue_z.value().as_int().unwrap_or(0) as u16);
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_int_type() {
        const VALUE: i16 = 20;
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Int,
            type_size: std::mem::size_of_val(&VALUE) as u32,
            value: Some(Value::Int(i32::from(VALUE))),
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Int, blue_z.type_());
        assert_eq!(std::mem::size_of_val(&VALUE), blue_z.size());
        assert_eq!(Some(i32::from(VALUE)), blue_z.value().as_int());
        assert_eq!(VALUE, blue_z.value().as_int().unwrap_or(0) as i16);
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_uuid_type() {
        // UUIDs are all stored in string form, but they can be converted to
        // one of UUID16, UUID32 and UUID128.
        const VALUE: &str = "00000000-0000-1000-8000-00805f9b34fb";
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Uuid,
            type_size: std::mem::size_of::<u16>() as u32,
            value: Some(Value::String(VALUE.to_string())),
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Uuid, blue_z.type_());
        assert_eq!(std::mem::size_of::<u16>(), blue_z.size());
        assert_eq!(Some(VALUE), blue_z.value().as_str());
    }

    #[test]
    fn convert_mojo_value_attribute_to_bluez_attribute_string_type() {
        // TYPE_URL is the same case as TYPE_STRING.
        const VALUE: &str = "Some SDP service";
        let value_size = VALUE.len();
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::String,
            type_size: value_size as u32,
            value: Some(Value::String(VALUE.to_string())),
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::String, blue_z.type_());
        assert_eq!(value_size, blue_z.size());
        assert_eq!(Some(VALUE), blue_z.value().as_str());
    }

    #[test]
    fn convert_mojo_sequence_attribute_to_bluez_attribute() {
        const L2CAP_UUID: &str = "00000100-0000-1000-8000-00805f9b34fb";
        const L2CAP_CHANNEL: u16 = 3;
        // A sequence with the two values below.
        let mut sequence_mojo = BluetoothSdpAttribute {
            type_: AttrType::Sequence,
            ..Default::default()
        };
        sequence_mojo.sequence.push(BluetoothSdpAttribute {
            type_: AttrType::Uuid,
            type_size: std::mem::size_of::<u16>() as u32,
            value: Some(Value::String(L2CAP_UUID.to_string())),
            ..Default::default()
        });
        sequence_mojo.sequence.push(BluetoothSdpAttribute {
            type_: AttrType::Uint,
            type_size: std::mem::size_of_val(&L2CAP_CHANNEL) as u32,
            value: Some(Value::Int(i32::from(L2CAP_CHANNEL))),
            ..Default::default()
        });
        sequence_mojo.type_size = sequence_mojo.sequence.len() as u32;
        sequence_mojo.value = None;

        let sequence_blue_z = bluez_attribute_from_sdp(&sequence_mojo, 0);
        assert_eq!(AttrType::Sequence, sequence_blue_z.type_());
        assert_eq!(
            sequence_mojo.sequence.len(),
            sequence_blue_z.sequence().len()
        );
        let sequence = sequence_blue_z.sequence();
        assert_eq!(2, sequence.len());
        {
            let blue_z = &sequence[0];
            assert_eq!(AttrType::Uuid, blue_z.type_());
            assert_eq!(std::mem::size_of::<u16>(), blue_z.size());
            assert_eq!(Some(L2CAP_UUID), blue_z.value().as_str());
        }
        {
            let blue_z = &sequence[1];
            assert_eq!(AttrType::Uint, blue_z.type_());
            assert_eq!(std::mem::size_of_val(&L2CAP_CHANNEL), blue_z.size());
            assert_eq!(Some(i32::from(L2CAP_CHANNEL)), blue_z.value().as_int());
        }
    }

    #[test]
    fn convert_invalid_mojo_value_attribute_to_bluez_attribute() {
        // A Mojo attribute without a value.
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Uint,
            type_size: std::mem::size_of::<u32>() as u32,
            value: None,
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Null, blue_z.type_());
        assert_eq!(0, blue_z.size());
        assert_eq!(&Value::Null, blue_z.value());
    }

    #[test]
    fn convert_invalid_mojo_sequence_attribute_to_bluez_attribute_no_data() {
        // A Mojo attribute with an empty sequence.
        let mojo = BluetoothSdpAttribute {
            type_: AttrType::Sequence,
            type_size: 0,
            value: None,
            ..Default::default()
        };
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Null, blue_z.type_());
        assert_eq!(0, blue_z.size());
        assert_eq!(&Value::Null, blue_z.value());
    }

    #[test]
    fn convert_invalid_mojo_sequence_attribute_to_bluez_attribute_too_deep() {
        // A Mojo attribute with the depth = kBluetoothSDPMaxDepth + 3.
        let mojo = create_deep_mojo_sequence_attribute(BLUETOOTH_SDP_MAX_DEPTH + 3);
        let blue_z = bluez_attribute_from_sdp(&mojo, 0);
        assert_eq!(AttrType::Sequence, blue_z.type_());
        assert_eq!(1, blue_z.size());
        assert_eq!(
            BLUETOOTH_SDP_MAX_DEPTH,
            get_depth_of_bluez_attribute(&blue_z)
        );
    }

    #[test]
    fn convert_bluez_value_attribute_to_mojo_attribute_null_type() {
        // Check NULL type.
        let blue_z = Attr::default();
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Null, mojo.type_);
        assert_eq!(0, mojo.type_size);
        assert_eq!(Some(Value::Null), mojo.value);
    }

    #[test]
    fn convert_bluez_value_attribute_to_mojo_attribute_uint_type() {
        // Check integer types (INT, UINT).
        const VALUE: u16 = 10;
        let blue_z = leaf(
            AttrType::Uint,
            std::mem::size_of_val(&VALUE),
            Value::Int(i32::from(VALUE)),
        );
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Uint, mojo.type_);
        assert_eq!(std::mem::size_of_val(&VALUE) as u32, mojo.type_size);
        assert_eq!(Some(Value::Int(i32::from(VALUE))), mojo.value);
    }

    #[test]
    fn convert_bluez_value_attribute_to_mojo_attribute_bool_type() {
        // Check bool type.
        let blue_z = leaf(
            AttrType::Bool,
            std::mem::size_of::<bool>(),
            Value::Bool(false),
        );
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Bool, mojo.type_);
        assert_eq!(std::mem::size_of::<bool>() as u32, mojo.type_size);
        assert_eq!(Some(Value::Bool(false)), mojo.value);
    }

    #[test]
    fn convert_bluez_value_attribute_to_mojo_attribute_uuid_type() {
        // Check UUID type.
        const VALUE: &str = "00000100-0000-1000-8000-00805f9b34fb";
        let blue_z = leaf(
            AttrType::Uuid,
            std::mem::size_of::<u16>(),
            Value::String(VALUE.to_string()),
        );
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Uuid, mojo.type_);
        assert_eq!(std::mem::size_of::<u16>() as u32, mojo.type_size);
        assert_eq!(Some(Value::String(VALUE.to_string())), mojo.value);
    }

    #[test]
    fn convert_bluez_value_attribute_to_mojo_attribute_string_type() {
        // Check string types (STRING, URL).
        const VALUE: &str = "Some Service Name";
        let blue_z = leaf(
            AttrType::String,
            VALUE.len(),
            Value::String(VALUE.to_string()),
        );
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::String, mojo.type_);
        assert_eq!(VALUE.len() as u32, mojo.type_size);
        assert_eq!(Some(Value::String(VALUE.to_string())), mojo.value);
    }

    #[test]
    fn convert_bluez_sequence_attribute_to_mojo_attribute() {
        const L2CAP_UUID: &str = "00000100-0000-1000-8000-00805f9b34fb";
        const L2CAP_CHANNEL: u16 = 3;
        let sequence: Sequence = vec![
            leaf(
                AttrType::Uuid,
                std::mem::size_of::<u16>(),
                Value::String(L2CAP_UUID.to_string()),
            ),
            leaf(
                AttrType::Uint,
                std::mem::size_of::<u16>(),
                Value::Int(i32::from(L2CAP_CHANNEL)),
            ),
        ];
        let blue_z = Attr::from_sequence(Box::new(sequence));
        assert_eq!(2, blue_z.sequence().len());
        let sequence_mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Sequence, sequence_mojo.type_);
        assert_eq!(blue_z.size() as u32, sequence_mojo.type_size);
        assert_eq!(
            sequence_mojo.type_size as usize,
            sequence_mojo.sequence.len()
        );
        {
            let mojo = &sequence_mojo.sequence[0];
            assert_eq!(AttrType::Uuid, mojo.type_);
            assert_eq!(std::mem::size_of::<u16>() as u32, mojo.type_size);
            assert_eq!(Some(Value::String(L2CAP_UUID.to_string())), mojo.value);
        }
        {
            let mojo = &sequence_mojo.sequence[1];
            assert_eq!(AttrType::Uint, mojo.type_);
            assert_eq!(std::mem::size_of::<u16>() as u32, mojo.type_size);
            assert_eq!(Some(Value::Int(i32::from(L2CAP_CHANNEL))), mojo.value);
        }
    }

    #[test]
    fn convert_invalid_bluez_sequence_attribute_to_bluez_attribute_too_deep() {
        let blue_z = create_deep_bluez_sequence_attribute(BLUETOOTH_SDP_MAX_DEPTH + 3);
        let mojo = sdp_attribute_from_bluez(&blue_z, 0);
        assert_eq!(AttrType::Sequence, mojo.type_);
        assert_eq!(1, mojo.type_size);
        assert_eq!(BLUETOOTH_SDP_MAX_DEPTH, get_depth_of_mojo_attribute(&mojo));
    }
}
