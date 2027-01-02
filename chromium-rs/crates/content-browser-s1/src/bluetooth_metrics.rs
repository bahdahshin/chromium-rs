// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/bluetooth/bluetooth_metrics.h` and `.cc`.
//!
//! The Web Bluetooth metrics. The histogram samples are recorded with the
//! `Histograms` that the caller passes in. A hashed UUID is the lower 31 bits
//! of `base::PersistentHash` of its canonical text.
//!
//! The Web Bluetooth types of `web_bluetooth.mojom` are not in `chromium-mojom`,
//! so the parts of them that these functions read are defined here, with the
//! names of the mojom types.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// `blink::mojom::WebBluetoothGATTQueryQuantity`, which is not in
/// `chromium-mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebBluetoothGattQueryQuantity {
    Single,
    Multiple,
}

/// `blink::mojom::WebBluetoothScanFilter`, the parts that the metrics read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebBluetoothScanFilter {
    /// `services`: `None` when the filter has no service list.
    pub services: Option<Vec<BluetoothUuid>>,
}

/// `blink::mojom::WebBluetoothRequestDeviceOptions`, the parts that the metrics
/// read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WebBluetoothRequestDeviceOptions {
    pub optional_services: Vec<BluetoothUuid>,
    /// `filters`: `None` when the request has no filter list.
    pub filters: Option<Vec<WebBluetoothScanFilter>>,
}

/// The `CacheQueryOutcome` and `UMA*` enums of `bluetooth_metrics.h`. The
/// values are persisted in histograms.
/// `CacheQueryOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CacheQueryOutcome {
    Success = 0,
    BadRenderer = 1,
    NoDevice = 2,
    NoService = 3,
    NoCharacteristic = 4,
    NoDescriptor = 5,
}

/// `UMAConnectGATTOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaConnectGattOutcome {
    Success = 0,
    NoDevice = 1,
    Unknown = 2,
    InProgress = 3,
    Failed = 4,
    AuthFailed = 5,
    AuthCanceled = 6,
    AuthRejected = 7,
    AuthTimeout = 8,
    UnsupportedDevice = 9,
    NotReady = 10,
    AlreadyConnected = 11,
    AlreadyExists = 12,
    NotConnected = 13,
    DoesNotExist = 14,
    InvalidArgs = 15,
    NonAuthTimeout = 16,
    NoMemory = 17,
    JniEnvironment = 18,
    JniThreadAttach = 19,
    Wakelock = 20,
    UnexpectedState = 21,
    SocketError = 22,
    NotAllowed = 23,
}
impl UmaConnectGattOutcome {
    /// `UMAConnectGATTOutcome::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotAllowed;
}

/// `UMAGetCharacteristicOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaGetCharacteristicOutcome {
    Success = 0,
    NoDevice = 1,
    NoService = 2,
    NotFound = 3,
    Blocklisted = 4,
    NoCharacteristics = 5,
}
impl UmaGetCharacteristicOutcome {
    /// `UMAGetCharacteristicOutcome::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoCharacteristics;
}

/// `UMAGetDescriptorOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaGetDescriptorOutcome {
    Success = 0,
    NoDevice = 1,
    NoService = 2,
    NoCharacteristic = 3,
    NotFound = 4,
    Blocklisted = 5,
    NoDescriptors = 6,
}
impl UmaGetDescriptorOutcome {
    /// `UMAGetDescriptorOutcome::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoDescriptors;
}

/// `UMAGATTOperationOutcome`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaGattOperationOutcome {
    Success = 0,
    NoDevice = 1,
    NoService = 2,
    NoCharacteristic = 3,
    NoDescriptor = 4,
    Unknown = 5,
    Failed = 6,
    InProgress = 7,
    InvalidLength = 8,
    NotPermitted = 9,
    NotAuthorized = 10,
    NotPaired = 11,
    NotSupported = 12,
    Blocklisted = 13,
    NotAllowed = 14,
}
impl UmaGattOperationOutcome {
    /// `UMAGATTOperationOutcome::kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotAllowed;
}

/// `UMAGATTOperation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaGattOperation {
    CharacteristicRead = 0,
    CharacteristicWrite = 1,
    StartNotifications = 2,
    DescriptorReadObsolete = 3,
    DescriptorWriteObsolete = 4,
}

/// `UMARSSISignalStrengthLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UmaRssiSignalStrengthLevel {
    LessThanOrEqualToMinRssi = 0,
    Level0 = 1,
    Level1 = 2,
    Level2 = 3,
    Level3 = 4,
    Level4 = 5,
    GreaterThanOrEqualToMaxRssi = 6,
}
impl UmaRssiSignalStrengthLevel {
    /// `UMARSSISignalStrengthLevel::kMaxValue`.
    pub const MAX_VALUE: Self = Self::GreaterThanOrEqualToMaxRssi;
}

/// `HashUUID(std::string_view canonical_uuid)`: the lower 31 bits of the
/// persistent hash of the 36-character canonical UUID text.
///
/// # Panics
///
/// Never. The 36-character length is checked in debug builds only, as the
/// `DCHECK` of the C++ is.
pub fn hash_uuid(canonical_uuid: &str) -> i64 {
    debug_assert_eq!(
        canonical_uuid.len(),
        36,
        "HashUUID requires 128 bit UUID strings in canonical format"
    );
    let data = persistent_hash(canonical_uuid.as_bytes());
    // Strip off the sign bit to make the hash look nicer.
    i64::from(data & 0x7fff_ffff)
}

/// `HashUUID(const std::optional<BluetoothUUID>& uuid)`: 0 for no UUID.
pub fn hash_uuid_optional(uuid: Option<&BluetoothUuid>) -> i64 {
    uuid.map_or(0, |uuid| hash_uuid(uuid.canonical_value()))
}

/// `base::PersistentHash` (SuperFastHash of `base/hash/hash.cc`). Its value is
/// stored, so it must not change.
fn persistent_hash(data: &[u8]) -> u32 {
    fn get16(bytes: &[u8], at: usize) -> u32 {
        let lo = u32::from(bytes.get(at).copied().unwrap_or(0));
        let hi = u32::from(bytes.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    if data.is_empty() {
        return 0;
    }
    let len = data.len();
    let mut hash = len as u32;
    let rem = len & 3;
    let blocks = len >> 2;
    for block in 0..blocks {
        let at = block * 4;
        hash = hash.wrapping_add(get16(data, at));
        let tmp = (get16(data, at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // The end cases read the bytes after the last full block.
    let tail = blocks * 4;
    let byte = |i: usize| data.get(tail + i).copied().unwrap_or(0);
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 16;
            // The byte is signed, as in the C code.
            hash ^= (i32::from(byte(2) as i8) as u32) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(i32::from(byte(0) as i8) as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Forces the avalanching of the final bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

/// `RecordRequestDeviceOptions`: one sample per distinct service UUID of the
/// request, from the optional services and the filters.
///
/// The C++ visits the distinct UUIDs in hash-table order. Here they are visited
/// in sorted order. The samples are the same, and only their order differs.
pub fn record_request_device_options(
    histograms: &Histograms,
    options: &WebBluetoothRequestDeviceOptions,
) {
    let mut union_of_services: BTreeSet<&str> = BTreeSet::new();
    for service in &options.optional_services {
        union_of_services.insert(service.canonical_value());
    }
    if let Some(filters) = &options.filters {
        for filter in filters {
            let Some(services) = &filter.services else {
                continue;
            };
            for service in services {
                union_of_services.insert(service.canonical_value());
            }
        }
    }
    for service in union_of_services {
        histograms.record(
            "Bluetooth.Web.RequestDevice.UnionOfServices.Services",
            hash_uuid(service),
        );
    }
}

/// `RecordConnectGATTOutcome(UMAConnectGATTOutcome)`.
pub fn record_connect_gatt_outcome(histograms: &Histograms, outcome: UmaConnectGattOutcome) {
    histograms.record("Bluetooth.Web.ConnectGATT.Outcome", outcome as i64);
}

/// `RecordConnectGATTOutcome(CacheQueryOutcome)`.
///
/// # Panics
///
/// When `outcome` is not `NoDevice`, as the `CHECK_EQ` of the C++ does.
pub fn record_connect_gatt_outcome_for_cache_query(
    histograms: &Histograms,
    outcome: CacheQueryOutcome,
) {
    assert_eq!(outcome, CacheQueryOutcome::NoDevice);
    record_connect_gatt_outcome(histograms, UmaConnectGattOutcome::NoDevice);
}

/// `RecordGetPrimaryServicesServices`.
pub fn record_get_primary_services_services(
    histograms: &Histograms,
    quantity: WebBluetoothGattQueryQuantity,
    service: Option<&BluetoothUuid>,
) {
    match quantity {
        WebBluetoothGattQueryQuantity::Single => histograms.record(
            "Bluetooth.Web.GetPrimaryService.Services",
            hash_uuid_optional(service),
        ),
        WebBluetoothGattQueryQuantity::Multiple => histograms.record(
            "Bluetooth.Web.GetPrimaryServices.Services",
            hash_uuid_optional(service),
        ),
    }
}

/// `RecordGetCharacteristicsCharacteristic`.
pub fn record_get_characteristics_characteristic(
    histograms: &Histograms,
    quantity: WebBluetoothGattQueryQuantity,
    characteristic: Option<&BluetoothUuid>,
) {
    match quantity {
        WebBluetoothGattQueryQuantity::Single => histograms.record(
            "Bluetooth.Web.GetCharacteristic.Characteristic",
            hash_uuid_optional(characteristic),
        ),
        WebBluetoothGattQueryQuantity::Multiple => histograms.record(
            "Bluetooth.Web.GetCharacteristics.Characteristic",
            hash_uuid_optional(characteristic),
        ),
    }
}

/// `RecordGATTOperationOutcome`. The two descriptor operations record nothing.
pub fn record_gatt_operation_outcome(
    histograms: &Histograms,
    operation: UmaGattOperation,
    outcome: UmaGattOperationOutcome,
) {
    match operation {
        UmaGattOperation::CharacteristicRead => {
            record_characteristic_read_value_outcome(histograms, outcome);
        }
        UmaGattOperation::CharacteristicWrite => {
            record_characteristic_write_value_outcome(histograms, outcome);
        }
        UmaGattOperation::StartNotifications => {
            record_start_notifications_outcome(histograms, outcome);
        }
        UmaGattOperation::DescriptorReadObsolete | UmaGattOperation::DescriptorWriteObsolete => {}
    }
}

/// `TranslateCacheQueryOutcomeToGATTOperationOutcome`.
///
/// # Panics
///
/// When `outcome` is `Success` or `BadRenderer`, which are not recorded, as the
/// `NOTREACHED` of the C++ does.
fn translate_cache_query_outcome_to_gatt_operation_outcome(
    outcome: CacheQueryOutcome,
) -> UmaGattOperationOutcome {
    match outcome {
        CacheQueryOutcome::Success | CacheQueryOutcome::BadRenderer => {
            unreachable!("success and renderer crashes are not recorded")
        }
        CacheQueryOutcome::NoDevice => UmaGattOperationOutcome::NoDevice,
        CacheQueryOutcome::NoService => UmaGattOperationOutcome::NoService,
        CacheQueryOutcome::NoCharacteristic => UmaGattOperationOutcome::NoCharacteristic,
        CacheQueryOutcome::NoDescriptor => UmaGattOperationOutcome::NoDescriptor,
    }
}

/// `RecordCharacteristicReadValueOutcome(UMAGATTOperationOutcome)`.
pub fn record_characteristic_read_value_outcome(
    histograms: &Histograms,
    outcome: UmaGattOperationOutcome,
) {
    histograms.record(
        "Bluetooth.Web.Characteristic.ReadValue.Outcome",
        outcome as i64,
    );
}

/// `RecordCharacteristicReadValueOutcome(CacheQueryOutcome)`.
///
/// # Panics
///
/// See [`translate_cache_query_outcome_to_gatt_operation_outcome`].
pub fn record_characteristic_read_value_outcome_for_cache_query(
    histograms: &Histograms,
    outcome: CacheQueryOutcome,
) {
    record_characteristic_read_value_outcome(
        histograms,
        translate_cache_query_outcome_to_gatt_operation_outcome(outcome),
    );
}

/// `RecordCharacteristicWriteValueOutcome(UMAGATTOperationOutcome)`.
pub fn record_characteristic_write_value_outcome(
    histograms: &Histograms,
    outcome: UmaGattOperationOutcome,
) {
    histograms.record(
        "Bluetooth.Web.Characteristic.WriteValue.Outcome",
        outcome as i64,
    );
}

/// `RecordCharacteristicWriteValueOutcome(CacheQueryOutcome)`.
///
/// # Panics
///
/// See [`translate_cache_query_outcome_to_gatt_operation_outcome`].
pub fn record_characteristic_write_value_outcome_for_cache_query(
    histograms: &Histograms,
    outcome: CacheQueryOutcome,
) {
    record_characteristic_write_value_outcome(
        histograms,
        translate_cache_query_outcome_to_gatt_operation_outcome(outcome),
    );
}

/// `RecordStartNotificationsOutcome(UMAGATTOperationOutcome)`.
pub fn record_start_notifications_outcome(
    histograms: &Histograms,
    outcome: UmaGattOperationOutcome,
) {
    histograms.record(
        "Bluetooth.Web.Characteristic.StartNotifications.Outcome",
        outcome as i64,
    );
}

/// `RecordStartNotificationsOutcome(CacheQueryOutcome)`.
///
/// # Panics
///
/// See [`translate_cache_query_outcome_to_gatt_operation_outcome`].
pub fn record_start_notifications_outcome_for_cache_query(
    histograms: &Histograms,
    outcome: CacheQueryOutcome,
) {
    record_start_notifications_outcome(
        histograms,
        translate_cache_query_outcome_to_gatt_operation_outcome(outcome),
    );
}

/// `RecordRSSISignalStrength(int rssi)`.
pub fn record_rssi_signal_strength(histograms: &Histograms, rssi: i32) {
    histograms.record(
        "Bluetooth.Web.RequestDevice.RSSISignalStrength",
        i64::from(rssi),
    );
}

/// `RecordRSSISignalStrengthLevel`.
pub fn record_rssi_signal_strength_level(
    histograms: &Histograms,
    level: UmaRssiSignalStrengthLevel,
) {
    histograms.record(
        "Bluetooth.Web.RequestDevice.RSSISignalStrengthLevel",
        level as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID_A: &str = "0000180d-0000-1000-8000-00805f9b34fb";
    const UUID_B: &str = "0000180f-0000-1000-8000-00805f9b34fb";

    fn uuid(text: &str) -> BluetoothUuid {
        BluetoothUuid::new(text)
    }

    #[test]
    fn persistent_hash_of_nothing_is_zero() {
        assert_eq!(persistent_hash(b""), 0);
    }

    #[test]
    fn hashed_uuid_has_31_bits_and_no_uuid_is_zero() {
        let hashed = hash_uuid(UUID_A);
        assert!((0..=0x7fff_ffff).contains(&hashed));
        assert_eq!(hash_uuid_optional(None), 0);
        assert_eq!(hash_uuid_optional(Some(&uuid(UUID_A))), hashed);
    }

    #[test]
    fn request_device_options_record_each_service_once() {
        let histograms = Histograms::default();
        let options = WebBluetoothRequestDeviceOptions {
            optional_services: vec![uuid(UUID_A), uuid(UUID_A)],
            filters: Some(vec![
                WebBluetoothScanFilter {
                    services: Some(vec![uuid(UUID_B)]),
                },
                WebBluetoothScanFilter { services: None },
            ]),
        };
        record_request_device_options(&histograms, &options);
        let name = "Bluetooth.Web.RequestDevice.UnionOfServices.Services";
        assert_eq!(histograms.total(name), 2);
        assert_eq!(histograms.count(name, hash_uuid(UUID_A)), 1);
        assert_eq!(histograms.count(name, hash_uuid(UUID_B)), 1);
    }

    #[test]
    fn connect_outcome_for_cache_query_records_no_device() {
        let histograms = Histograms::default();
        record_connect_gatt_outcome_for_cache_query(&histograms, CacheQueryOutcome::NoDevice);
        assert_eq!(
            histograms.samples("Bluetooth.Web.ConnectGATT.Outcome"),
            vec![1]
        );
    }

    #[test]
    #[should_panic]
    fn connect_outcome_for_other_cache_query_panics() {
        let histograms = Histograms::default();
        record_connect_gatt_outcome_for_cache_query(&histograms, CacheQueryOutcome::NoService);
    }

    #[test]
    fn descriptor_operations_record_nothing() {
        let histograms = Histograms::default();
        record_gatt_operation_outcome(
            &histograms,
            UmaGattOperation::DescriptorReadObsolete,
            UmaGattOperationOutcome::Success,
        );
        record_gatt_operation_outcome(
            &histograms,
            UmaGattOperation::DescriptorWriteObsolete,
            UmaGattOperationOutcome::Success,
        );
        assert_eq!(
            histograms.total("Bluetooth.Web.Characteristic.ReadValue.Outcome"),
            0
        );
        assert_eq!(
            histograms.total("Bluetooth.Web.Characteristic.WriteValue.Outcome"),
            0
        );
    }

    #[test]
    fn cache_query_outcome_maps_to_gatt_outcome() {
        let histograms = Histograms::default();
        record_characteristic_read_value_outcome_for_cache_query(
            &histograms,
            CacheQueryOutcome::NoService,
        );
        assert_eq!(
            histograms.samples("Bluetooth.Web.Characteristic.ReadValue.Outcome"),
            vec![UmaGattOperationOutcome::NoService as i64]
        );
    }

    #[test]
    #[should_panic]
    fn success_is_not_translated_from_a_cache_query() {
        let histograms = Histograms::default();
        record_start_notifications_outcome_for_cache_query(&histograms, CacheQueryOutcome::Success);
    }

    #[test]
    fn rssi_and_its_level_are_recorded() {
        let histograms = Histograms::default();
        record_rssi_signal_strength(&histograms, -40);
        record_rssi_signal_strength_level(&histograms, UmaRssiSignalStrengthLevel::Level2);
        assert_eq!(
            histograms.samples("Bluetooth.Web.RequestDevice.RSSISignalStrength"),
            vec![-40]
        );
        assert_eq!(
            histograms.samples("Bluetooth.Web.RequestDevice.RSSISignalStrengthLevel"),
            vec![3]
        );
    }

    #[test]
    fn primary_services_use_the_quantity_in_the_name() {
        let histograms = Histograms::default();
        record_get_primary_services_services(
            &histograms,
            WebBluetoothGattQueryQuantity::Multiple,
            None,
        );
        assert_eq!(
            histograms.samples("Bluetooth.Web.GetPrimaryServices.Services"),
            vec![0]
        );
        assert_eq!(
            histograms.total("Bluetooth.Web.GetPrimaryService.Services"),
            0
        );
    }
}
