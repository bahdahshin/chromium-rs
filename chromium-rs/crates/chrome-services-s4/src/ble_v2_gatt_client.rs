// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/ble_v2_gatt_client.{h,cc}`.
//!
//! `BleV2GattClient` is the GATT client that Nearby Connections uses on top of
//! a `bluetooth::mojom::Device`. The C++ class runs each Mojo call on a
//! sequenced task runner and blocks the calling thread on a `WaitableEvent`
//! until the reply comes back. This port has no second thread and no blocking
//! wait. The Device calls are a trait, `SyncDevice`, which returns each reply
//! directly. The logic around the calls is the same as in the C++.
//!
//! The nearby `api::ble_v2::GattClient` interface is in third_party/nearby,
//! which is not in the crates. Its methods are inherent methods here.

use std::collections::BTreeMap;
use std::time::Instant;

use chrome_services_s1::sharing::nearby::platform::bluetooth_utils::bluetooth_uuid_to_nearby_uuid;
use chrome_services_s1::sharing::nearby::platform::nearby_platform_metrics as metrics;
use chrome_services_s1::sharing::nearby::platform::Uuid;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::device::bluetooth::public::mojom::device::{
    CharacteristicInfo, GattResult, ServiceInfo,
};
use chromium_mojom::device::bluetooth::public::mojom::uuid::UUID;
use device_bluetooth_s1::bluetooth_gatt_characteristic::{
    PERMISSION_READ, PERMISSION_WRITE, PROPERTY_INDICATE, PROPERTY_NOTIFY, PROPERTY_READ,
    PROPERTY_WRITE,
};
use device_bluetooth_s1::bluetooth_uuid::BluetoothUuid;

/// The `bluetooth::mojom::Device` calls that this client makes. Each reply is
/// returned directly, where the C++ posts the call and waits for the reply.
pub trait SyncDevice {
    /// `Disconnect()`. The C++ ignores the reply.
    fn disconnect(&self);

    /// `GetServices(callback)`: all services of the remote device.
    fn get_services(&self) -> Vec<ServiceInfo>;

    /// `GetCharacteristics(service_id, callback)`. `None` on failure.
    fn get_characteristics(&self, service_id: &str) -> Option<Vec<CharacteristicInfo>>;

    /// `ReadValueForCharacteristic(service_id, characteristic_id, callback)`.
    fn read_value_for_characteristic(
        &self,
        service_id: &str,
        characteristic_id: &str,
    ) -> (GattResult, Option<Vec<u8>>);
}

/// `nearby::api::ble_v2::GattCharacteristic::Permission`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    None,
    Read,
    Write,
}

/// `nearby::api::ble_v2::GattCharacteristic::Property`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Property {
    None,
    Read,
    Write,
    Indicate,
    Notify,
}

/// `nearby::api::ble_v2::GattCharacteristic`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GattCharacteristic {
    pub uuid: Uuid,
    pub service_uuid: Uuid,
    pub permission: Permission,
    pub property: Property,
}

/// Representation of the remote GattServices discovered by `BleV2GattClient`.
#[derive(Clone, Debug, Default)]
pub struct GattService {
    /// `service_info`. It is null until the factory's object is filled in.
    pub service_info: Option<ServiceInfo>,
    /// `characteristics`. `None` until they are discovered.
    pub characteristics: Option<Vec<CharacteristicInfo>>,
}

/// `BleV2GattClient::GattService::Factory`: makes the GATT service objects.
pub trait GattServiceFactory {
    fn create(&self) -> GattService;
}

/// `BleV2GattClient::GattService::Factory::Create`: an empty service.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultGattServiceFactory;

impl GattServiceFactory for DefaultGattServiceFactory {
    fn create(&self) -> GattService {
        GattService::default()
    }
}

/// The key of a UUID in the services map. The C++ key is `std::string(uuid)`,
/// which holds the two 64-bit halves of the UUID.
type UuidKey = (u64, u64);

fn uuid_key(uuid: &Uuid) -> UuidKey {
    (uuid.most_sig_bits, uuid.least_sig_bits)
}

/// `BluetoothUuidToNearbyUuid` for a Mojo UUID, which holds the text form.
fn nearby_uuid_of(uuid: &UUID) -> Uuid {
    bluetooth_uuid_to_nearby_uuid(&BluetoothUuid::new(uuid.uuid.as_str()))
}

/// `WereAllExpectedCharacteristicsFound`.
fn were_all_expected_characteristics_found(
    found_characteristics: &[CharacteristicInfo],
    expected_characteristic_uuids: &[Uuid],
) -> bool {
    let found: Vec<Uuid> = found_characteristics
        .iter()
        .map(|characteristic| nearby_uuid_of(&characteristic.uuid))
        .collect();
    expected_characteristic_uuids
        .iter()
        .all(|uuid| found.contains(uuid))
}

/// `ConvertPermission`. The C++ checks `PERMISSION_WRITE` twice, and the second
/// check is never reached. It is kept as it is.
fn convert_permission(permissions: u32) -> Permission {
    if permissions & PERMISSION_READ != 0 {
        return Permission::Read;
    }
    if permissions & PERMISSION_WRITE != 0 {
        return Permission::Write;
    }
    if permissions & PERMISSION_WRITE != 0 {
        return Permission::Write;
    }
    Permission::None
}

/// `ConvertProperty`.
fn convert_property(properties: u32) -> Property {
    if properties & PROPERTY_READ != 0 {
        return Property::Read;
    }
    if properties & PROPERTY_WRITE != 0 {
        return Property::Write;
    }
    if properties & PROPERTY_INDICATE != 0 {
        return Property::Indicate;
    }
    if properties & PROPERTY_NOTIFY != 0 {
        return Property::Notify;
    }
    Property::None
}

/// `GattResultToString`.
pub fn gatt_result_to_string(result: GattResult) -> &'static str {
    match result {
        GattResult::SUCCESS => "Success",
        GattResult::UNKNOWN => "Unknown",
        GattResult::FAILED => "Failed",
        GattResult::IN_PROGRESS => "In Progress",
        GattResult::INVALID_LENGTH => "Invalid Length",
        GattResult::NOT_PERMITTED => "Not Permitted",
        GattResult::NOT_AUTHORIZED => "Not Authorized",
        GattResult::NOT_PAIRED => "Not Paired",
        GattResult::NOT_SUPPORTED => "Not Supported",
        GattResult::SERVICE_NOT_FOUND => "Service Not Found",
        GattResult::CHARACTERISTIC_NOT_FOUND => "Characteristic Not Found",
        GattResult::DESCRIPTOR_NOT_FOUND => "Descriptor Not Found",
    }
}

/// The GATT client of one remote device.
pub struct BleV2GattClient {
    have_gatt_services_been_discovered: bool,
    /// Map of service UUID to the GATT services on the remote device with that
    /// UUID. Android's GATT server can hold duplicate services with one UUID,
    /// and each may hold different characteristics. So each key has a list.
    uuid_to_discovered_gatt_services_map: BTreeMap<UuidKey, Vec<GattService>>,
    gatt_service_factory: Box<dyn GattServiceFactory>,
    /// `remote_device_`. It is `None` after a disconnect.
    remote_device: Option<Box<dyn SyncDevice>>,
    histograms: Histograms,
}

impl BleV2GattClient {
    /// `BleV2GattClient::BleV2GattClient`. The C++ CHECKs that the device is
    /// bound. Here `device` is always present, so the CHECK cannot fail.
    pub fn new(
        device: Box<dyn SyncDevice>,
        gatt_service_factory: Option<Box<dyn GattServiceFactory>>,
        histograms: Histograms,
    ) -> Self {
        Self {
            have_gatt_services_been_discovered: false,
            uuid_to_discovered_gatt_services_map: BTreeMap::new(),
            gatt_service_factory: gatt_service_factory
                .unwrap_or_else(|| Box::new(DefaultGattServiceFactory)),
            remote_device: Some(device),
            histograms,
        }
    }

    /// `DoDiscoverServices`, with `OnGetGattServices` for the reply. Returns
    /// false if the device is no longer bound.
    fn do_discover_services(&mut self) -> bool {
        let Some(device) = self.remote_device.as_ref() else {
            return false;
        };
        let services = device.get_services();
        self.on_get_gatt_services(services);
        true
    }

    /// `OnGetGattServices`: stores every service, so that later calls can ask
    /// for another UUID without asking the device again.
    fn on_get_gatt_services(&mut self, services: Vec<ServiceInfo>) {
        for service in services {
            let nearby_service_uuid = nearby_uuid_of(&service.uuid);
            let key = uuid_key(&nearby_service_uuid);
            let entry = self
                .uuid_to_discovered_gatt_services_map
                .entry(key)
                .or_default();
            let mut gatt_service = self.gatt_service_factory.create();
            gatt_service.service_info = Some(service);
            entry.push(gatt_service);
        }
    }

    /// `DoGetCharacteristics` with `OnGetCharacteristics`: asks the device for
    /// the characteristics of one stored service and keeps the reply.
    fn do_get_characteristics(gatt_service: &mut GattService, device: &dyn SyncDevice) {
        let Some(service_info) = gatt_service.service_info.as_ref() else {
            return;
        };
        let characteristics = device.get_characteristics(&service_info.id);
        Self::on_get_characteristics(gatt_service, characteristics);
    }

    /// `OnGetCharacteristics`. A failed reply keeps `characteristics` unset.
    fn on_get_characteristics(
        gatt_service: &mut GattService,
        characteristics: Option<Vec<CharacteristicInfo>>,
    ) {
        if characteristics.is_some() {
            gatt_service.characteristics = characteristics;
        }
    }

    /// `DiscoverServiceAndCharacteristics`. Returns true if a service with
    /// `service_uuid` has all of the `characteristic_uuids`.
    pub fn discover_service_and_characteristics(
        &mut self,
        service_uuid: &Uuid,
        characteristic_uuids: &[Uuid],
    ) -> bool {
        // Step 1: find the service, by asking the device once for all services.
        if !self.have_gatt_services_been_discovered {
            if !self.do_discover_services() {
                return false;
            }
            self.have_gatt_services_been_discovered = true;
        }

        let key = uuid_key(service_uuid);
        if !self.uuid_to_discovered_gatt_services_map.contains_key(&key) {
            return false;
        }

        // Step 2: for each service with this UUID, get its characteristics if
        // they are not known yet, and check that all the expected ones are there.
        let Some(device) = self.remote_device.as_deref() else {
            return false;
        };
        let Some(services) = self.uuid_to_discovered_gatt_services_map.get_mut(&key) else {
            return false;
        };
        for gatt_service in services.iter_mut() {
            if gatt_service.characteristics.is_none() {
                Self::do_get_characteristics(gatt_service, device);
                if gatt_service.characteristics.is_none() {
                    continue;
                }
            }
            let Some(found) = gatt_service.characteristics.as_deref() else {
                continue;
            };
            if were_all_expected_characteristics_found(found, characteristic_uuids) {
                return true;
            }
        }
        false
    }

    /// `GetCharacteristicInfoMojom`: the characteristic and the ID of its
    /// service, if the client has discovered them.
    fn get_characteristic_info_mojom(
        &self,
        service_uuid: &Uuid,
        characteristic_uuid: &Uuid,
    ) -> Option<(CharacteristicInfo, String)> {
        let services = self
            .uuid_to_discovered_gatt_services_map
            .get(&uuid_key(service_uuid))?;
        for gatt_service in services {
            let Some(characteristics) = gatt_service.characteristics.as_ref() else {
                continue;
            };
            let found = characteristics
                .iter()
                .find(|info| nearby_uuid_of(&info.uuid) == *characteristic_uuid);
            if let Some(found) = found {
                let service_id = gatt_service.service_info.as_ref()?.id.clone();
                return Some((found.clone(), service_id));
            }
        }
        None
    }

    /// `GetCharacteristic`.
    pub fn get_characteristic(
        &self,
        service_uuid: &Uuid,
        characteristic_uuid: &Uuid,
    ) -> Option<GattCharacteristic> {
        let (info, _) = self.get_characteristic_info_mojom(service_uuid, characteristic_uuid)?;
        // The nearby API has one permission and one property per characteristic.
        // The bit flags are reduced to the first match.
        Some(GattCharacteristic {
            uuid: *characteristic_uuid,
            service_uuid: *service_uuid,
            permission: convert_permission(info.permissions),
            property: convert_property(info.properties),
        })
    }

    /// `DoReadCharacteristic` with `OnReadCharacteristic`: reads the value and
    /// records the metrics. A failed read gives `None`.
    fn do_read_characteristic(&self, service_id: &str, characteristic_id: &str) -> Option<Vec<u8>> {
        let start = Instant::now();
        let device = self.remote_device.as_ref()?;
        let (result, value) = device.read_value_for_characteristic(service_id, characteristic_id);
        self.on_read_characteristic(start, result, value)
    }

    /// `OnReadCharacteristic`. The C++ CHECKs that a failed result has no value
    /// and that a success has one. This port returns `None` for both cases.
    fn on_read_characteristic(
        &self,
        start: Instant,
        result: GattResult,
        value: Option<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        if result != GattResult::SUCCESS {
            if value.is_some() {
                return None;
            }
            metrics::record_gatt_client_read_characteristic_failure_reason(
                &self.histograms,
                result,
            );
            return None;
        }
        let value = value?;
        let elapsed =
            TimeDelta::from_micros(i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX));
        metrics::record_gatt_client_read_characteristic_duration(&self.histograms, elapsed);
        // The C++ copies the bytes into a `std::string`, which may hold any
        // bytes. The bytes are returned as they are.
        Some(value)
    }

    /// `ReadCharacteristic`. The value is the bytes that the device returned.
    pub fn read_characteristic(&self, characteristic: &GattCharacteristic) -> Option<Vec<u8>> {
        let Some((info, service_id)) =
            self.get_characteristic_info_mojom(&characteristic.service_uuid, &characteristic.uuid)
        else {
            metrics::record_gatt_client_read_characteristic_result(&self.histograms, false);
            return None;
        };
        let result = self.do_read_characteristic(&service_id, &info.id);
        metrics::record_gatt_client_read_characteristic_result(&self.histograms, result.is_some());
        result
    }

    /// `WriteCharacteristic`. Not implemented in the C++ either (NOTIMPLEMENTED),
    /// so this returns false.
    pub fn write_characteristic<W>(
        &self,
        _characteristic: &GattCharacteristic,
        _value: &str,
        _write_type: W,
    ) -> bool {
        false
    }

    /// `SetCharacteristicSubscription`. Not implemented in the C++ either
    /// (NOTIMPLEMENTED), so this returns false.
    pub fn set_characteristic_subscription(
        &self,
        _characteristic: &GattCharacteristic,
        _enable: bool,
        _on_characteristic_changed_cb: Box<dyn FnMut(&str)>,
    ) -> bool {
        false
    }

    /// `Disconnect`: asks the device to disconnect, if it is still bound.
    pub fn disconnect(&self) {
        self.do_disconnect();
    }

    /// `DoDisconnect`.
    fn do_disconnect(&self) {
        if let Some(device) = self.remote_device.as_ref() {
            device.disconnect();
        }
    }

    /// `Shutdown`: disconnects, drops the device and forgets the services.
    /// The C++ runs this on the task runner and then signals the destructor.
    fn shutdown(&mut self) {
        if self.remote_device.is_some() {
            self.disconnect();
            self.remote_device = None;
        }
        self.uuid_to_discovered_gatt_services_map.clear();
    }

    /// `OnMojoDisconnect`: the device pipe closed. The device is dropped and
    /// the services are forgotten.
    pub fn on_mojo_disconnect(&mut self) {
        self.remote_device = None;
        self.uuid_to_discovered_gatt_services_map.clear();
    }
}

impl Drop for BleV2GattClient {
    /// The destructor runs `Shutdown` (the C++ does it on the task runner).
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_permission_prefers_read_then_write() {
        assert_eq!(convert_permission(PERMISSION_READ), Permission::Read);
        assert_eq!(convert_permission(PERMISSION_WRITE), Permission::Write);
        assert_eq!(
            convert_permission(PERMISSION_READ | PERMISSION_WRITE),
            Permission::Read
        );
        assert_eq!(convert_permission(0), Permission::None);
    }

    #[test]
    fn convert_property_order() {
        assert_eq!(convert_property(PROPERTY_READ), Property::Read);
        assert_eq!(convert_property(PROPERTY_WRITE), Property::Write);
        assert_eq!(convert_property(PROPERTY_INDICATE), Property::Indicate);
        assert_eq!(convert_property(PROPERTY_NOTIFY), Property::Notify);
        assert_eq!(
            convert_property(PROPERTY_NOTIFY | PROPERTY_INDICATE),
            Property::Indicate
        );
        assert_eq!(convert_property(0), Property::None);
    }

    #[test]
    fn gatt_result_names() {
        assert_eq!(gatt_result_to_string(GattResult::SUCCESS), "Success");
        assert_eq!(
            gatt_result_to_string(GattResult::DESCRIPTOR_NOT_FOUND),
            "Descriptor Not Found"
        );
    }
}

#[cfg(test)]
mod client_tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use super::*;

    /// The mojom UUID of a 16-bit test value, such as `"0000"`.
    fn short_uuid(value: u16) -> UUID {
        UUID {
            uuid: format!("{value:04x}"),
        }
    }

    /// The nearby UUID of a 16-bit test value.
    fn nearby_uuid(value: u16) -> Uuid {
        nearby_uuid_of(&short_uuid(value))
    }

    const SERVICE_UUID_1: u16 = 0x0000;
    const SERVICE_UUID_2: u16 = 0x1111;
    const CHARACTERISTIC_UUID_1: u16 = 0x2222;
    const CHARACTERISTIC_UUID_2: u16 = 0x3333;
    const SERVICE_ID_1: &str = "1234";
    const SERVICE_ID_2: &str = "5678";

    fn read_characteristic_value() -> Vec<u8> {
        vec![0x01, 0x02, 0x03, 0x04, 0x05]
    }

    fn service_info(service_uuid: u16, service_id: &str) -> ServiceInfo {
        ServiceInfo {
            id: service_id.to_string(),
            uuid: short_uuid(service_uuid),
            ..Default::default()
        }
    }

    fn characteristic_infos(characteristic_uuid: u16) -> Vec<CharacteristicInfo> {
        vec![CharacteristicInfo {
            uuid: short_uuid(characteristic_uuid),
            ..Default::default()
        }]
    }

    /// `bluetooth::FakeDevice`: the replies are set by the test. `dropped` is
    /// set when the device is dropped, which stands for the Mojo pipe closing.
    #[derive(Default)]
    struct FakeDevice {
        services: RefCell<Vec<ServiceInfo>>,
        characteristics: RefCell<BTreeMap<String, Option<Vec<CharacteristicInfo>>>>,
        read_response: RefCell<(Option<GattResult>, Option<Vec<u8>>)>,
        disconnected: Cell<bool>,
    }

    impl FakeDevice {
        fn set_services(&self, services: Vec<ServiceInfo>) {
            *self.services.borrow_mut() = services;
        }

        fn set_characteristics(
            &self,
            service_id: &str,
            characteristics: Option<Vec<CharacteristicInfo>>,
        ) {
            self.characteristics
                .borrow_mut()
                .insert(service_id.to_string(), characteristics);
        }

        fn set_read_value_response(&self, result: GattResult, value: Option<Vec<u8>>) {
            *self.read_response.borrow_mut() = (Some(result), value);
        }
    }

    impl SyncDevice for FakeDevice {
        fn disconnect(&self) {
            self.disconnected.set(true);
        }

        fn get_services(&self) -> Vec<ServiceInfo> {
            self.services.borrow().clone()
        }

        fn get_characteristics(&self, service_id: &str) -> Option<Vec<CharacteristicInfo>> {
            self.characteristics
                .borrow()
                .get(service_id)
                .cloned()
                .flatten()
        }

        fn read_value_for_characteristic(
            &self,
            _service_id: &str,
            _characteristic_id: &str,
        ) -> (GattResult, Option<Vec<u8>>) {
            let (result, value) = self.read_response.borrow().clone();
            (result.unwrap_or(GattResult::FAILED), value)
        }
    }

    /// Lets the test keep a handle to the device that the client owns.
    impl<T: SyncDevice> SyncDevice for Rc<T> {
        fn disconnect(&self) {
            (**self).disconnect();
        }

        fn get_services(&self) -> Vec<ServiceInfo> {
            (**self).get_services()
        }

        fn get_characteristics(&self, service_id: &str) -> Option<Vec<CharacteristicInfo>> {
            (**self).get_characteristics(service_id)
        }

        fn read_value_for_characteristic(
            &self,
            service_id: &str,
            characteristic_id: &str,
        ) -> (GattResult, Option<Vec<u8>>) {
            (**self).read_value_for_characteristic(service_id, characteristic_id)
        }
    }

    struct Fixture {
        client: BleV2GattClient,
        device: Rc<FakeDevice>,
        histograms: Histograms,
    }

    fn fixture() -> Fixture {
        let device = Rc::new(FakeDevice::default());
        let histograms = Histograms::default();
        let client = BleV2GattClient::new(Box::new(Rc::clone(&device)), None, histograms.clone());
        Fixture {
            client,
            device,
            histograms,
        }
    }

    /// Sets one service with its characteristics, and discovers them.
    fn successfully_discover(fixture: &mut Fixture, service: u16, characteristic: u16) {
        fixture
            .device
            .set_services(vec![service_info(service, SERVICE_ID_1)]);
        fixture
            .device
            .set_characteristics(SERVICE_ID_1, Some(characteristic_infos(characteristic)));
        assert!(fixture.client.discover_service_and_characteristics(
            &nearby_uuid(service),
            &[nearby_uuid(characteristic)],
        ));
        assert!(fixture
            .client
            .get_characteristic(&nearby_uuid(service), &nearby_uuid(characteristic))
            .is_some());
    }

    fn gatt_characteristic(service: u16, characteristic: u16) -> GattCharacteristic {
        GattCharacteristic {
            uuid: nearby_uuid(characteristic),
            service_uuid: nearby_uuid(service),
            permission: Permission::Read,
            property: Property::Read,
        }
    }

    const RESULT_HISTOGRAM: &str = "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.Result";
    const DURATION_HISTOGRAM: &str =
        "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.Duration";
    const FAILURE_REASON_HISTOGRAM: &str =
        "Nearby.Connections.BleV2.GattClient.ReadCharacteristic.FailureReason";

    #[test]
    fn discover_service_and_characteristics_success() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
    }

    #[test]
    fn discover_fails_if_no_service_uuid_match() {
        let mut f = fixture();
        f.device
            .set_services(vec![service_info(SERVICE_UUID_2, SERVICE_ID_1)]);
        assert!(!f
            .client
            .discover_service_and_characteristics(&nearby_uuid(SERVICE_UUID_1), &[]));
        assert!(f
            .client
            .get_characteristic(
                &nearby_uuid(SERVICE_UUID_1),
                &nearby_uuid(CHARACTERISTIC_UUID_1)
            )
            .is_none());
    }

    #[test]
    fn discover_fails_if_get_characteristic_error() {
        let mut f = fixture();
        f.device
            .set_services(vec![service_info(SERVICE_UUID_1, SERVICE_ID_1)]);
        f.device.set_characteristics(SERVICE_ID_1, None);
        assert!(!f.client.discover_service_and_characteristics(
            &nearby_uuid(SERVICE_UUID_1),
            &[nearby_uuid(CHARACTERISTIC_UUID_1)],
        ));
        assert!(f
            .client
            .get_characteristic(
                &nearby_uuid(SERVICE_UUID_1),
                &nearby_uuid(CHARACTERISTIC_UUID_1)
            )
            .is_none());
    }

    #[test]
    fn discover_fails_if_no_characteristic_uuid_match() {
        let mut f = fixture();
        f.device
            .set_services(vec![service_info(SERVICE_UUID_1, SERVICE_ID_1)]);
        f.device.set_characteristics(
            SERVICE_ID_1,
            Some(characteristic_infos(CHARACTERISTIC_UUID_2)),
        );
        assert!(!f.client.discover_service_and_characteristics(
            &nearby_uuid(SERVICE_UUID_1),
            &[nearby_uuid(CHARACTERISTIC_UUID_1)],
        ));
        assert!(f
            .client
            .get_characteristic(
                &nearby_uuid(SERVICE_UUID_1),
                &nearby_uuid(CHARACTERISTIC_UUID_1)
            )
            .is_none());
    }

    #[test]
    fn read_characteristic_success() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        f.device
            .set_read_value_response(GattResult::SUCCESS, Some(read_characteristic_value()));
        let value = f
            .client
            .read_characteristic(&gatt_characteristic(SERVICE_UUID_1, CHARACTERISTIC_UUID_1));
        assert_eq!(value, Some(read_characteristic_value()));
        assert_eq!(f.histograms.count(RESULT_HISTOGRAM, 1), 1);
        assert_eq!(f.histograms.total(DURATION_HISTOGRAM), 1);
    }

    /// The value is binary, and its bytes are not UTF-8. They must arrive
    /// unchanged, as the C++ `std::string` holds them.
    #[test]
    fn read_characteristic_keeps_non_utf8_bytes() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        let binary = vec![0xff, 0x00, 0x80, 0xc3];
        f.device
            .set_read_value_response(GattResult::SUCCESS, Some(binary.clone()));
        let value = f
            .client
            .read_characteristic(&gatt_characteristic(SERVICE_UUID_1, CHARACTERISTIC_UUID_1));
        assert_eq!(value, Some(binary));
    }

    #[test]
    fn read_characteristic_fails_if_no_service_uuid_discovered() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        let value = f
            .client
            .read_characteristic(&gatt_characteristic(SERVICE_UUID_2, CHARACTERISTIC_UUID_1));
        assert!(value.is_none());
        assert_eq!(f.histograms.count(RESULT_HISTOGRAM, 0), 1);
    }

    #[test]
    fn read_characteristic_fails_if_no_characteristic_uuid_discovered() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        let value = f
            .client
            .read_characteristic(&gatt_characteristic(SERVICE_UUID_1, CHARACTERISTIC_UUID_2));
        assert!(value.is_none());
        assert_eq!(f.histograms.count(RESULT_HISTOGRAM, 0), 1);
    }

    #[test]
    fn read_characteristic_fails_if_read_value_fails() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        f.device
            .set_read_value_response(GattResult::NOT_PAIRED, None);
        let value = f
            .client
            .read_characteristic(&gatt_characteristic(SERVICE_UUID_1, CHARACTERISTIC_UUID_1));
        assert!(value.is_none());
        assert_eq!(f.histograms.count(RESULT_HISTOGRAM, 0), 1);
        // NOT_PAIRED is 7 in the Mojo enum.
        assert_eq!(f.histograms.count(FAILURE_REASON_HISTOGRAM, 7), 1);
    }

    /// The C++ test checks that the GATT service is destroyed when the Mojo pipe
    /// closes. Here the device is dropped and the discovered services are
    /// forgotten: a `GattService` is a plain struct with no destructor hook.
    #[test]
    fn disconnect_handler_drops_device_and_services() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        assert_eq!(Rc::strong_count(&f.device), 2);

        f.client.on_mojo_disconnect();

        assert_eq!(Rc::strong_count(&f.device), 1);
        assert!(!f
            .client
            .discover_service_and_characteristics(&nearby_uuid(SERVICE_UUID_1), &[]));
    }

    #[test]
    fn disconnect_after_mojo_disconnect_returns_cleanly() {
        let mut f = fixture();
        successfully_discover(&mut f, SERVICE_UUID_1, CHARACTERISTIC_UUID_1);
        f.client.on_mojo_disconnect();
        f.client.disconnect();
        assert!(!f.device.disconnected.get());
    }

    #[test]
    fn disconnect_reaches_device_while_bound() {
        let f = fixture();
        f.client.disconnect();
        assert!(f.device.disconnected.get());
    }

    #[test]
    fn discover_succeeds_with_duplicate_services() {
        let mut f = fixture();
        f.device.set_services(vec![
            service_info(SERVICE_UUID_1, SERVICE_ID_1),
            service_info(SERVICE_UUID_1, SERVICE_ID_2),
        ]);
        f.device.set_characteristics(
            SERVICE_ID_2,
            Some(characteristic_infos(CHARACTERISTIC_UUID_2)),
        );
        f.device.set_characteristics(
            SERVICE_ID_1,
            Some(characteristic_infos(CHARACTERISTIC_UUID_1)),
        );
        assert!(f.client.discover_service_and_characteristics(
            &nearby_uuid(SERVICE_UUID_1),
            &[nearby_uuid(CHARACTERISTIC_UUID_1)],
        ));
        assert!(f
            .client
            .get_characteristic(
                &nearby_uuid(SERVICE_UUID_1),
                &nearby_uuid(CHARACTERISTIC_UUID_1)
            )
            .is_some());
    }
}
