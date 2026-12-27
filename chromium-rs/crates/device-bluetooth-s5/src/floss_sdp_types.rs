// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/floss/floss_sdp_types.h` and `.cc`.
//!
//! The SDP records that Floss sends as D-Bus values. The C++ template
//! specializations of `FlossDBusClient::ReadDBusParam`, `WriteDBusParam` and
//! `GetDBusTypeInfo` become trait impls of [`DBusRead`], [`DBusWrite`] and
//! [`DBusType`] from `device-bluetooth-s3`.
//!
//! A record is read as a dictionary of `{sv}` entries, which is the form that
//! Floss uses: the `type` entry tells the kind of record, and the `0` entry
//! holds the record itself.

use std::collections::HashMap;

use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::{MessageReader, MessageWriter};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s3::floss_dbus_client::{
    DBusRead, DBusType, DBusTypeInfo, DBusWrite, FlossDBusClient, StructReader,
};

/// `floss::BtSdpType`, a `uint32_t`. The C++ enum class accepts any value
/// when it is read, so the value is kept as it is. The named values are the
/// ones that Floss defines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct BtSdpType(u32);

impl BtSdpType {
    /// `kRaw`: a plain header overlay.
    pub const RAW: Self = Self(0);
    /// `kMapMas`: a Message Access Server.
    pub const MAP_MAS: Self = Self(1);
    /// `kMapMns`: a Message Notification Server.
    pub const MAP_MNS: Self = Self(2);
    /// `kPbapPse`: a Phonebook Access Server.
    pub const PBAP_PSE: Self = Self(3);
    /// `kPbapPce`: a Phonebook Access Client.
    pub const PBAP_PCE: Self = Self(4);
    /// `kOppServer`: an Object Push server.
    pub const OPP_SERVER: Self = Self(5);
    /// `kSapServer`: a SIM Access server.
    pub const SAP_SERVER: Self = Self(6);
    /// `kDip`: a Device Identification record.
    pub const DIP: Self = Self(7);

    /// `static_cast<BtSdpType>(value)`.
    pub const fn from_raw(value: u32) -> Self {
        Self(value)
    }

    /// `static_cast<uint32_t>(sdp_type)`.
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// `floss::BtSdpHeaderOverlay`: the fields that every SDP record has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpHeaderOverlay {
    pub sdp_type: BtSdpType,
    pub uuid: BluetoothUuid,
    pub service_name_length: u32,
    pub service_name: String,
    pub rfcomm_channel_number: i32,
    pub l2cap_psm: i32,
    pub profile_version: i32,
    pub user1_len: i32,
    pub user1_data: Vec<u8>,
    pub user2_len: i32,
    pub user2_data: Vec<u8>,
}

/// `floss::BtSdpMasRecord`: a Message Access Server record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpMasRecord {
    pub hdr: BtSdpHeaderOverlay,
    pub mas_instance_id: u32,
    pub supported_features: u32,
    pub supported_message_types: u32,
}

/// `floss::BtSdpMnsRecord`: a Message Notification Server record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpMnsRecord {
    pub hdr: BtSdpHeaderOverlay,
    pub supported_features: u32,
}

/// `floss::BtSdpPseRecord`: a Phonebook Access Server record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpPseRecord {
    pub hdr: BtSdpHeaderOverlay,
    pub supported_features: u32,
    pub supported_repositories: u32,
}

/// `floss::BtSdpPceRecord`: a Phonebook Access Client record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpPceRecord {
    pub hdr: BtSdpHeaderOverlay,
}

/// `floss::BtSdpOpsRecord`: an Object Push server record. The list of
/// formats is not ported, as in C++.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpOpsRecord {
    pub hdr: BtSdpHeaderOverlay,
    pub supported_formats_list_len: i32,
}

/// `floss::BtSdpSapRecord`: a SIM Access server record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpSapRecord {
    pub hdr: BtSdpHeaderOverlay,
}

/// `floss::BtSdpDipRecord`: a Device Identification record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BtSdpDipRecord {
    pub hdr: BtSdpHeaderOverlay,
    pub spec_id: u16,
    pub vendor: u16,
    pub vendor_id_source: u16,
    pub product: u16,
    pub version: u16,
    pub primary_record: bool,
}

/// `floss::BtSdpRecord`: a `std::variant` of the record types. The variant
/// is the header overlay, as in C++, when a record is read as a raw one.
#[derive(Clone, Debug, PartialEq)]
pub enum BtSdpRecord {
    Header(BtSdpHeaderOverlay),
    Mas(BtSdpMasRecord),
    Mns(BtSdpMnsRecord),
    Pse(BtSdpPseRecord),
    Pce(BtSdpPceRecord),
    Ops(BtSdpOpsRecord),
    Sap(BtSdpSapRecord),
    Dip(BtSdpDipRecord),
}

/// `GetHeaderOverlayFromSdpRecord(record)`: the header overlay of a record.
pub fn get_header_overlay_from_sdp_record(record: &BtSdpRecord) -> BtSdpHeaderOverlay {
    match record {
        BtSdpRecord::Header(header) => header.clone(),
        BtSdpRecord::Mas(record) => record.hdr.clone(),
        BtSdpRecord::Mns(record) => record.hdr.clone(),
        BtSdpRecord::Pse(record) => record.hdr.clone(),
        BtSdpRecord::Pce(record) => record.hdr.clone(),
        BtSdpRecord::Ops(record) => record.hdr.clone(),
        BtSdpRecord::Sap(record) => record.hdr.clone(),
        BtSdpRecord::Dip(record) => record.hdr.clone(),
    }
}

/// `GetUUIDFromSdpRecord(record)`: the UUID of the header overlay.
pub fn get_uuid_from_sdp_record(record: &BtSdpRecord) -> BluetoothUuid {
    get_header_overlay_from_sdp_record(record).uuid
}

/// The key of the `type` entry of a record.
const TYPE_KEY: &str = "type";
/// The key of the entry that holds the record itself.
const VARIANT_VALUE_KEY: &str = "0";

impl DBusType for BtSdpType {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "u".to_string(),
            type_name: "BtSdpType".to_string(),
        }
    }
}

impl DBusRead for BtSdpType {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let mut raw_type = 0u32;
        if !<u32 as DBusRead>::read(reader, &mut raw_type) {
            return false;
        }
        *value = BtSdpType::from_raw(raw_type);
        true
    }
}

impl DBusWrite for BtSdpType {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
        writer.append_uint32(data.raw());
    }
}

/// Implements the three D-Bus traits for an `a{sv}` record, where each field
/// is a key and a field name. The C++ writes the same keys and reads them with
/// the same struct reader, with all the fields required.
macro_rules! impl_sdp_dbus_struct {
    ($ty:ident, $type_name:literal, [$(($key:literal, $field:ident)),* $(,)?]) => {
        impl DBusType for $ty {
            fn dbus_type_info() -> DBusTypeInfo {
                DBusTypeInfo {
                    dbus_signature: "a{sv}".to_string(),
                    type_name: $type_name.to_string(),
                }
            }
        }

        impl DBusRead for $ty {
            fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
                let struct_reader = StructReader::<L, Self>::new(vec![$(
                    (
                        $key.to_string(),
                        FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.$field),
                    ),
                )*]);
                struct_reader.read_dbus_param(reader, value)
            }
        }

        impl DBusWrite for $ty {
            fn write<L: LibDbus>(writer: &mut MessageWriter<L>, data: &Self) {
                let mut array_writer = MessageWriter::new(None);
                writer.open_array("{sv}", &mut array_writer);
                $(
                    FlossDBusClient::write_dict_entry(&mut array_writer, $key, &data.$field);
                )*
                writer.close_container(&mut array_writer);
            }
        }
    };
}

impl_sdp_dbus_struct!(
    BtSdpHeaderOverlay,
    "BtSdpHeaderOverlay",
    [
        ("sdp_type", sdp_type),
        ("uuid", uuid),
        ("service_name_length", service_name_length),
        ("service_name", service_name),
        ("rfcomm_channel_number", rfcomm_channel_number),
        ("l2cap_psm", l2cap_psm),
        ("profile_version", profile_version),
        ("user1_len", user1_len),
        ("user1_data", user1_data),
        ("user2_len", user2_len),
        ("user2_data", user2_data),
    ]
);

impl_sdp_dbus_struct!(
    BtSdpMasRecord,
    "BtSdpMasRecord",
    [
        ("hdr", hdr),
        ("mas_instance_id", mas_instance_id),
        ("supported_features", supported_features),
        ("supported_message_types", supported_message_types),
    ]
);

impl_sdp_dbus_struct!(
    BtSdpMnsRecord,
    "BtSdpMnsRecord",
    [("hdr", hdr), ("supported_features", supported_features)]
);

impl_sdp_dbus_struct!(
    BtSdpPseRecord,
    "BtSdpPseRecord",
    [
        ("hdr", hdr),
        ("supported_features", supported_features),
        ("supported_repositories", supported_repositories),
    ]
);

impl_sdp_dbus_struct!(BtSdpPceRecord, "BtSdpPceRecord", [("hdr", hdr)]);

impl_sdp_dbus_struct!(
    BtSdpOpsRecord,
    "BtSdpOpsRecord",
    [
        ("hdr", hdr),
        ("supported_formats_list_len", supported_formats_list_len),
    ]
);

impl_sdp_dbus_struct!(BtSdpSapRecord, "BtSdpSapRecord", [("hdr", hdr)]);

impl_sdp_dbus_struct!(
    BtSdpDipRecord,
    "BtSdpDipRecord",
    [
        ("hdr", hdr),
        ("spec_id", spec_id),
        ("vendor", vendor),
        ("vendor_id_source", vendor_id_source),
        ("product", product),
        ("version", version),
        ("primary_record", primary_record),
    ]
);

/// Reads the value of the `0` entry of a record: a variant holding a `T`.
fn read_variant_value<L: LibDbus, T: DBusRead + Default>(
    entry_reader: &mut MessageReader<L>,
) -> Option<T> {
    let mut variant_reader = MessageReader::new(None);
    if !entry_reader.pop_variant(&mut variant_reader) {
        return None;
    }
    let mut value = T::default();
    if !FlossDBusClient::read_dbus_param(&mut variant_reader, &mut value) {
        return None;
    }
    Some(value)
}

/// Writes the `type` entry and the `0` entry of a record of type `T`.
fn write_record_entries<L: LibDbus, T: DBusWrite + DBusType>(
    array_writer: &mut MessageWriter<L>,
    sdp_type: BtSdpType,
    record: &T,
) {
    FlossDBusClient::write_dict_entry(array_writer, TYPE_KEY, &sdp_type.raw());
    FlossDBusClient::write_dict_entry(array_writer, VARIANT_VALUE_KEY, record);
}

impl DBusRead for BtSdpRecord {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, record: &mut Self) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return false;
        }

        // The entries may come in any order, and the `type` entry tells which
        // record the `0` entry holds. So all the entries are read first, keyed
        // by name.
        let mut unparsed_args: HashMap<String, MessageReader<L>> = HashMap::new();
        while array_reader.has_more_data() {
            let mut entry_reader = MessageReader::new(None);
            if !array_reader.pop_dict_entry(&mut entry_reader) {
                return false;
            }
            let mut key = String::new();
            if !entry_reader.pop_string(&mut key) {
                return false;
            }
            unparsed_args.insert(key, entry_reader);
        }

        // The C++ logs which of the two entries is missing.
        if !unparsed_args.contains_key(TYPE_KEY) || !unparsed_args.contains_key(VARIANT_VALUE_KEY) {
            return false;
        }

        let mut sdp_type = BtSdpType::default();
        {
            let Some(type_entry) = unparsed_args.get_mut(TYPE_KEY) else {
                return false;
            };
            let mut sdp_type_variant_reader = MessageReader::new(None);
            if !type_entry.pop_variant(&mut sdp_type_variant_reader)
                || !FlossDBusClient::read_dbus_param(&mut sdp_type_variant_reader, &mut sdp_type)
            {
                return false;
            }
        }

        let Some(value_entry) = unparsed_args.get_mut(VARIANT_VALUE_KEY) else {
            return false;
        };
        let parsed = match sdp_type {
            BtSdpType::RAW => {
                read_variant_value::<L, BtSdpHeaderOverlay>(value_entry).map(BtSdpRecord::Header)
            }
            BtSdpType::MAP_MAS => {
                read_variant_value::<L, BtSdpMasRecord>(value_entry).map(BtSdpRecord::Mas)
            }
            BtSdpType::MAP_MNS => {
                read_variant_value::<L, BtSdpMnsRecord>(value_entry).map(BtSdpRecord::Mns)
            }
            BtSdpType::PBAP_PSE => {
                read_variant_value::<L, BtSdpPseRecord>(value_entry).map(BtSdpRecord::Pse)
            }
            BtSdpType::PBAP_PCE => {
                read_variant_value::<L, BtSdpPceRecord>(value_entry).map(BtSdpRecord::Pce)
            }
            BtSdpType::OPP_SERVER => {
                read_variant_value::<L, BtSdpOpsRecord>(value_entry).map(BtSdpRecord::Ops)
            }
            BtSdpType::SAP_SERVER => {
                read_variant_value::<L, BtSdpSapRecord>(value_entry).map(BtSdpRecord::Sap)
            }
            BtSdpType::DIP => {
                read_variant_value::<L, BtSdpDipRecord>(value_entry).map(BtSdpRecord::Dip)
            }
            // The C++ `default:` case.
            _ => None,
        };
        match parsed {
            Some(parsed) => {
                *record = parsed;
                true
            }
            None => false,
        }
    }
}

impl DBusWrite for BtSdpRecord {
    fn write<L: LibDbus>(writer: &mut MessageWriter<L>, record: &Self) {
        let mut array_writer = MessageWriter::new(None);
        writer.open_array("{sv}", &mut array_writer);
        match record {
            BtSdpRecord::Header(r) => write_record_entries(&mut array_writer, BtSdpType::RAW, r),
            BtSdpRecord::Mas(r) => write_record_entries(&mut array_writer, BtSdpType::MAP_MAS, r),
            BtSdpRecord::Mns(r) => write_record_entries(&mut array_writer, BtSdpType::MAP_MNS, r),
            BtSdpRecord::Pse(r) => write_record_entries(&mut array_writer, BtSdpType::PBAP_PSE, r),
            BtSdpRecord::Pce(r) => write_record_entries(&mut array_writer, BtSdpType::PBAP_PCE, r),
            BtSdpRecord::Ops(r) => {
                write_record_entries(&mut array_writer, BtSdpType::OPP_SERVER, r)
            }
            BtSdpRecord::Sap(r) => {
                write_record_entries(&mut array_writer, BtSdpType::SAP_SERVER, r)
            }
            BtSdpRecord::Dip(r) => write_record_entries(&mut array_writer, BtSdpType::DIP, r),
        }
        writer.close_container(&mut array_writer);
    }
}

#[cfg(test)]
mod tests;
