// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/bluetooth/bluetooth_mojom_traits.{h,cc}`.
//!
//! The C++ `EnumTraits` and `StructTraits` specialisations are free functions
//! here. The `arc::mojom` Bluetooth types are not generated in this tree, so
//! [`mojom`] mirrors the fields of `chromeos/ash/experiences/arc/mojom/bluetooth.mojom`
//! that these traits read and write. A C++ `Read` that returns false is a
//! `None` here.
//!
//! The `StructTraits::uuid` of the C++ returns the bytes of a `BluetoothUUID`.
//! `mojo` serialisation is not in this crate, so the tests call the functions
//! directly on the mirrored values.

use chromium_base::strings::hex_encode;
use device_bluetooth_s1::bluetooth_common::BluetoothTransport;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;
use device_bluetooth_s1::bluez::service_attribute_value::Type as SdpAttributeValueType;
use device_fido_s2::bluetooth_advertisement::{
    AdvertisementType, BluetoothAdvertisementData, ManufacturerData, ServiceData,
};

/// The size of a `BluetoothUUID` in bytes (`kUUIDSize`).
const UUID_SIZE: usize = 16;

/// The mirrored `arc::mojom` Bluetooth types, with the fields that the traits read.
pub mod mojom {
    /// `arc::mojom::BluetoothUUID`. The mojom type is `array<uint8, 16>`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct BluetoothUuid {
        pub uuid: Vec<u8>,
    }

    /// `arc::mojom::BluetoothDeviceType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BluetoothDeviceType {
        Bredr = 0x1,
        Ble = 0x2,
        Dual = 0x3,
    }

    /// `arc::mojom::BluetoothSdpAttributeType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BluetoothSdpAttributeType {
        Nulltype = 0,
        Uint = 1,
        Int = 2,
        Uuid = 3,
        String = 4,
        Bool = 5,
        Sequence = 6,
        Url = 7,
    }

    /// `arc::mojom::BluetoothAdvertisementType`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum BluetoothAdvertisementType {
        AdvTypeConnectable = 0,
        AdvTypeScannable = 2,
        AdvTypeNonConnectable = 3,
    }

    /// `arc::mojom::BluetoothServiceData`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct BluetoothServiceData {
        pub uuid_16bit: u16,
        pub data: Vec<u8>,
    }

    /// `arc::mojom::BluetoothAdvertisingData`: the union, with its tags.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum BluetoothAdvertisingData {
        Flags(u8),
        ServiceUuids16(Vec<u16>),
        ServiceUuids(Vec<BluetoothUuid>),
        LocalName(String),
        TxPowerLevel(u8),
        ServiceData(BluetoothServiceData),
        ManufacturerData(Vec<u8>),
        OtherData(Vec<u8>),
    }

    /// `arc::mojom::BluetoothAdvertisement`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct BluetoothAdvertisement {
        pub type_: BluetoothAdvertisementType,
        pub include_tx_power: bool,
        pub data: Vec<BluetoothAdvertisingData>,
    }
}

use mojom::{BluetoothAdvertisementType, BluetoothDeviceType, BluetoothSdpAttributeType};

/// `EnumTraits<BluetoothDeviceType, device::BluetoothTransport>::ToMojom`.
pub fn bluetooth_device_type_to_mojom(transport: BluetoothTransport) -> BluetoothDeviceType {
    match transport {
        BluetoothTransport::Classic => BluetoothDeviceType::Bredr,
        BluetoothTransport::Le => BluetoothDeviceType::Ble,
        BluetoothTransport::Dual => BluetoothDeviceType::Dual,
        // DUMP_WILL_BE_NOTREACHED(): only a dump in the C++ build. The C++
        // returns DUAL here.
        BluetoothTransport::Invalid => BluetoothDeviceType::Dual,
    }
}

/// `EnumTraits<BluetoothDeviceType, device::BluetoothTransport>::FromMojom`.
pub fn bluetooth_device_type_from_mojom(
    mojom_type: BluetoothDeviceType,
) -> Option<BluetoothTransport> {
    match mojom_type {
        BluetoothDeviceType::Bredr => Some(BluetoothTransport::Classic),
        BluetoothDeviceType::Ble => Some(BluetoothTransport::Le),
        BluetoothDeviceType::Dual => Some(BluetoothTransport::Dual),
    }
}

/// `EnumTraits<BluetoothSdpAttributeType, BluetoothServiceAttributeValueBlueZ::Type>::ToMojom`.
pub fn sdp_attribute_type_to_mojom(input: SdpAttributeValueType) -> BluetoothSdpAttributeType {
    match input {
        SdpAttributeValueType::Null => BluetoothSdpAttributeType::Nulltype,
        SdpAttributeValueType::Uint => BluetoothSdpAttributeType::Uint,
        SdpAttributeValueType::Int => BluetoothSdpAttributeType::Int,
        SdpAttributeValueType::Uuid => BluetoothSdpAttributeType::Uuid,
        SdpAttributeValueType::String => BluetoothSdpAttributeType::String,
        SdpAttributeValueType::Bool => BluetoothSdpAttributeType::Bool,
        SdpAttributeValueType::Sequence => BluetoothSdpAttributeType::Sequence,
        SdpAttributeValueType::Url => BluetoothSdpAttributeType::Url,
    }
}

/// `EnumTraits<BluetoothSdpAttributeType, BluetoothServiceAttributeValueBlueZ::Type>::FromMojom`.
pub fn sdp_attribute_type_from_mojom(input: BluetoothSdpAttributeType) -> SdpAttributeValueType {
    match input {
        BluetoothSdpAttributeType::Nulltype => SdpAttributeValueType::Null,
        BluetoothSdpAttributeType::Uint => SdpAttributeValueType::Uint,
        BluetoothSdpAttributeType::Int => SdpAttributeValueType::Int,
        BluetoothSdpAttributeType::Uuid => SdpAttributeValueType::Uuid,
        BluetoothSdpAttributeType::String => SdpAttributeValueType::String,
        BluetoothSdpAttributeType::Bool => SdpAttributeValueType::Bool,
        BluetoothSdpAttributeType::Sequence => SdpAttributeValueType::Sequence,
        BluetoothSdpAttributeType::Url => SdpAttributeValueType::Url,
    }
}

/// `StructTraits<BluetoothUUIDDataView, device::BluetoothUUID>::uuid`.
pub fn bluetooth_uuid_to_mojom(input: &BluetoothUuid) -> mojom::BluetoothUuid {
    mojom::BluetoothUuid {
        uuid: input.get_bytes(),
    }
}

/// `StructTraits<BluetoothUUIDDataView, device::BluetoothUUID>::Read`.
///
/// Returns `None` when the bytes are not 16 long. The C++ DCHECKs that the
/// UUID built from them is valid.
pub fn bluetooth_uuid_from_mojom(uuid: &mojom::BluetoothUuid) -> Option<BluetoothUuid> {
    if uuid.uuid.len() != UUID_SIZE {
        return None;
    }
    // BluetoothUUID expects the format below with the dashes inserted.
    // xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx
    let mut uuid_str = hex_encode(&uuid.uuid);
    for pos in [8, 13, 18, 23] {
        uuid_str.insert(pos, '-');
    }
    let result = BluetoothUuid::new(uuid_str.as_bytes());
    debug_assert!(result.is_valid());
    Some(result)
}

/// `EnumTraits<BluetoothAdvertisementType, device::BluetoothAdvertisement::AdvertisementType>::FromMojom`.
pub fn advertisement_type_from_mojom(mojom_type: BluetoothAdvertisementType) -> AdvertisementType {
    match mojom_type {
        BluetoothAdvertisementType::AdvTypeConnectable
        | BluetoothAdvertisementType::AdvTypeScannable => AdvertisementType::Peripheral,
        BluetoothAdvertisementType::AdvTypeNonConnectable => AdvertisementType::Broadcast,
    }
}

/// `AdvertisementEntry` and its subclasses of the C++ anonymous namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdvertisementEntry {
    /// The base `AdvertisementEntry`: adds nothing to the data.
    Base,
    /// `ServiceUUID16Entry`.
    ServiceUuid16(Vec<u16>),
    /// `ServiceUUIDEntry`.
    ServiceUuid(Vec<BluetoothUuid>),
    /// `ServiceDataEntry`.
    ServiceData {
        service_uuid: u16,
        service_data: Vec<u8>,
    },
    /// `ManufacturerDataEntry`.
    ManufacturerData { company_id_code: u16, blob: Vec<u8> },
}

impl AdvertisementEntry {
    /// `AdvertisementEntry::AddTo`.
    pub fn add_to(&self, data: &mut BluetoothAdvertisementData) {
        match self {
            Self::Base => {}
            Self::ServiceUuid16(service_uuids_16) => {
                let mut string_uuids = data.service_uuids().unwrap_or_default();
                for uuid in service_uuids_16 {
                    string_uuids.push(format!("{uuid:04x}"));
                }
                data.set_service_uuids(Some(string_uuids));
            }
            Self::ServiceUuid(service_uuids) => {
                let mut string_uuids = data.service_uuids().unwrap_or_default();
                for uuid in service_uuids {
                    string_uuids.push(uuid.value().to_owned());
                }
                data.set_service_uuids(Some(string_uuids));
            }
            Self::ServiceData {
                service_uuid,
                service_data,
            } => {
                let string_uuid = format!("{service_uuid:04x}");
                let mut map = ServiceData::new();
                map.insert(string_uuid, service_data.clone());
                data.set_service_data(Some(map));
            }
            Self::ManufacturerData {
                company_id_code,
                blob,
            } => {
                let mut map = ManufacturerData::new();
                map.insert(*company_id_code, blob.clone());
                data.set_manufacturer_data(Some(map));
            }
        }
    }
}

/// `ExtractCompanyIdentifierCode`: takes the little-endian company identifier
/// code from the front of `blob`. The caller checks that there are 2 bytes.
fn extract_company_identifier_code(blob: &mut Vec<u8>) -> u16 {
    // The company identifier code is in little-endian.
    let company_id_code = (u16::from(blob[1]) << 8) | u16::from(blob[0]);
    blob.drain(..2);
    company_id_code
}

/// `UnionTraits<BluetoothAdvertisingDataDataView, std::unique_ptr<AdvertisementEntry>>::Read`.
///
/// Returns `None` when the entry is malformed, as the C++ `Read` does.
pub fn advertising_entry_from_mojom(
    data: &mojom::BluetoothAdvertisingData,
) -> Option<AdvertisementEntry> {
    match data {
        mojom::BluetoothAdvertisingData::ServiceUuids16(uuids) => {
            Some(AdvertisementEntry::ServiceUuid16(uuids.clone()))
        }
        mojom::BluetoothAdvertisingData::ServiceUuids(uuids) => {
            let mut converted = Vec::with_capacity(uuids.len());
            for uuid in uuids {
                converted.push(bluetooth_uuid_from_mojom(uuid)?);
            }
            Some(AdvertisementEntry::ServiceUuid(converted))
        }
        mojom::BluetoothAdvertisingData::ServiceData(service_data) => {
            Some(AdvertisementEntry::ServiceData {
                service_uuid: service_data.uuid_16bit,
                service_data: service_data.data.clone(),
            })
        }
        mojom::BluetoothAdvertisingData::ManufacturerData(blob) => {
            // We get manufacturer data as a big blob. The first two bytes
            // should be a company identifier code and the rest is manufacturer-
            // specific.
            if blob.len() < 2 {
                // LOG(WARNING): "Advertisement had malformed manufacturer data".
                return None;
            }
            let mut blob = blob.clone();
            let company_id_code = extract_company_identifier_code(&mut blob);
            Some(AdvertisementEntry::ManufacturerData {
                company_id_code,
                blob,
            })
        }
        // The default branch: data that is not handled yet is dropped without
        // failing the whole advertisement.
        mojom::BluetoothAdvertisingData::Flags(_)
        | mojom::BluetoothAdvertisingData::LocalName(_)
        | mojom::BluetoothAdvertisingData::TxPowerLevel(_)
        | mojom::BluetoothAdvertisingData::OtherData(_) => Some(AdvertisementEntry::Base),
    }
}

/// `StructTraits<BluetoothAdvertisementDataView, std::unique_ptr<device::BluetoothAdvertisement::Data>>::Read`.
///
/// Returns `None` when an entry is malformed.
pub fn advertisement_data_from_mojom(
    advertisement: &mojom::BluetoothAdvertisement,
) -> Option<BluetoothAdvertisementData> {
    let adv_type = advertisement_type_from_mojom(advertisement.type_);
    let mut adv_entries = Vec::with_capacity(advertisement.data.len());
    for entry in &advertisement.data {
        adv_entries.push(advertising_entry_from_mojom(entry)?);
    }
    let mut data = BluetoothAdvertisementData::new(adv_type);
    for adv_entry in &adv_entries {
        adv_entry.add_to(&mut data);
    }
    data.set_include_tx_power(advertisement.include_tx_power);
    Some(data)
}

/// `StructTraits<BluetoothAdvertisementDataView, ...>::type`: a dummy getter
/// that the C++ marks NOTREACHED. Only serialization calls it.
///
/// # Panics
///
/// Always.
pub fn advertisement_data_type(_data: &BluetoothAdvertisementData) -> AdvertisementType {
    panic!("NOTREACHED: the type of an advertisement is only read by serialization");
}

/// `StructTraits<BluetoothAdvertisementDataView, ...>::include_tx_power`: a dummy
/// getter that the C++ marks NOTREACHED.
///
/// # Panics
///
/// Always.
pub fn advertisement_data_include_tx_power(_data: &BluetoothAdvertisementData) -> bool {
    panic!("NOTREACHED: include_tx_power is only read by serialization");
}

/// `StructTraits<BluetoothAdvertisementDataView, ...>::data`: a dummy getter
/// that the C++ marks NOTREACHED.
///
/// # Panics
///
/// Always.
pub fn advertisement_data_data(
    _data: &BluetoothAdvertisementData,
) -> Vec<mojom::BluetoothAdvertisingData> {
    panic!("NOTREACHED: the entries of an advertisement are only read by serialization");
}

#[cfg(test)]
mod tests {
    use super::mojom::{BluetoothAdvertisingData, BluetoothServiceData};
    use super::*;

    const UUID_STR: &str = "12345678-1234-5678-9abc-def123456789";
    const UUID_ARRAY: [u8; 16] = [
        0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf1, 0x23, 0x45, 0x67,
        0x89,
    ];
    const UUID16_STR: &str = "1234";
    const UUID16: u16 = 0x1234;
    const SERVICE_DATA: [u8; 5] = [0x11, 0x22, 0x33, 0x44, 0x55];
    const MANUFACTURER_DATA: [u8; 2] = [0x00, 0xe0];

    #[test]
    fn serialize_bluetooth_uuid() {
        let uuid_device = BluetoothUuid::new(UUID_STR);
        let uuid_mojo = bluetooth_uuid_to_mojom(&uuid_device);
        assert_eq!(uuid_mojo.uuid, UUID_ARRAY.to_vec());
    }

    #[test]
    fn deserialize_bluetooth_uuid() {
        let uuid_mojo = mojom::BluetoothUuid {
            uuid: UUID_ARRAY.to_vec(),
        };
        let uuid_device = bluetooth_uuid_from_mojom(&uuid_mojo);
        assert!(uuid_device.is_some());
        let uuid_device = uuid_device.unwrap_or_else(|| BluetoothUuid::new(""));
        assert_eq!(uuid_device.canonical_value(), UUID_STR);
    }

    #[test]
    fn deserialize_bluetooth_uuid_wrong_length() {
        // Serialization rejects the UUID for every length other than 16 bytes.
        let uuid_mojo = mojom::BluetoothUuid {
            uuid: UUID_ARRAY[..15].to_vec(),
        };
        assert!(bluetooth_uuid_from_mojom(&uuid_mojo).is_none());
    }

    #[test]
    fn deserialize_bluetooth_advertisement() {
        // Create 16bit service UUIDs, service UUIDs, service data and manufacturer data.
        let adv_data = vec![
            BluetoothAdvertisingData::ServiceUuids16(vec![UUID16]),
            BluetoothAdvertisingData::ServiceUuids(vec![mojom::BluetoothUuid {
                uuid: UUID_ARRAY.to_vec(),
            }]),
            BluetoothAdvertisingData::ServiceData(BluetoothServiceData {
                uuid_16bit: UUID16,
                data: SERVICE_DATA.to_vec(),
            }),
            BluetoothAdvertisingData::ManufacturerData(MANUFACTURER_DATA.to_vec()),
        ];

        let advertisement_mojo = mojom::BluetoothAdvertisement {
            type_: BluetoothAdvertisementType::AdvTypeConnectable,
            include_tx_power: false,
            data: adv_data,
        };

        let advertisement = advertisement_data_from_mojom(&advertisement_mojo);
        assert!(advertisement.is_some());
        let Some(mut advertisement) = advertisement else {
            return;
        };
        assert_eq!(
            advertisement.advertisement_type(),
            AdvertisementType::Peripheral
        );

        let converted_uuids = advertisement.service_uuids();
        assert!(converted_uuids.is_some());
        let converted_uuids = converted_uuids.unwrap_or_default();
        assert_eq!(converted_uuids.len(), 2);
        assert_eq!(
            converted_uuids.first().map(String::as_str),
            Some(UUID16_STR)
        );
        assert_eq!(converted_uuids.get(1).map(String::as_str), Some(UUID_STR));

        let converted_service = advertisement.service_data();
        assert!(converted_service.is_some());
        let converted_service = converted_service.unwrap_or_default();
        assert_eq!(converted_service.len(), 1);
        let Some((service_key, service_value)) = converted_service.iter().next() else {
            panic!("no service data");
        };
        assert_eq!(service_key, UUID16_STR);
        assert_eq!(service_value.as_slice(), &SERVICE_DATA);

        let converted_manufacturer = advertisement.manufacturer_data();
        assert!(converted_manufacturer.is_some());
        let converted_manufacturer = converted_manufacturer.unwrap_or_default();
        assert_eq!(converted_manufacturer.len(), 1);
        let Some((&cic, blob)) = converted_manufacturer.iter().next() else {
            panic!("no manufacturer data");
        };
        assert_eq!(cic & 0xff, u16::from(MANUFACTURER_DATA[0]));
        assert_eq!((cic >> 8) & 0xff, u16::from(MANUFACTURER_DATA[1]));
        assert_eq!(blob.len(), MANUFACTURER_DATA.len() - 2);
    }

    #[test]
    fn deserialize_bluetooth_advertisement_failure() {
        // Create empty manufacturer data. Manufacturer data must include the CIC
        // which is 2 bytes long.
        let advertisement_mojo = mojom::BluetoothAdvertisement {
            type_: BluetoothAdvertisementType::AdvTypeConnectable,
            include_tx_power: false,
            data: vec![BluetoothAdvertisingData::ManufacturerData(Vec::new())],
        };
        assert!(advertisement_data_from_mojom(&advertisement_mojo).is_none());
    }
}
