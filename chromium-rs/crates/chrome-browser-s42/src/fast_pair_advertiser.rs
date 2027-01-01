// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/login/oobe_quick_start/connectivity/fast_pair_advertiser.{h,cc}.
//!
//! [`FastPairAdvertiser`] broadcasts a Bluetooth advertisement with the Fast
//! Pair service UUID, a model ID for the form factor of the device, and the
//! advertising ID. A remote device that sees it shows the Quick Start prompt.
//!
//! ## Differences from the C++
//!
//! - The Bluetooth adapter and the advertisement are the traits
//!   [`FastPairBluetoothAdapter`] and [`FastPairBluetoothAdvertisement`] of this
//!   module. The advertisement trait of `device-fido-s2` takes `&mut self` to
//!   unregister, and an advertisement that the advertiser shares through an `Rc`
//!   cannot give that. The traits here take `&self`. The data of an
//!   advertisement is the `BluetoothAdvertisementData` of `device-fido-s2`.
//! - `chromeos::GetDeviceType()` reads the form factor from the command line.
//!   Here the caller passes the device type to [`FastPairAdvertiser::new`]. The
//!   enum is [`DeviceType`] of `chromeos-printing-s1`, which ports
//!   `chromeos/constants/devicetype.h`.
//! - `QuickStartMetrics` is created from a `MetricsSink`, the sink that the
//!   metrics of `chromeos-ash-s19` record to.
//! - `FastPairAdvertiser::Factory` is a static in C++. Here the factory is a
//!   trait, and [`create`] takes the factory as a parameter. A static factory
//!   cannot hold the generic adapter type, and tests run on several threads.
//! - The `LOG(ERROR)` and `LOG(WARNING)` messages of the error paths are not
//!   ported. They do not change any result.
//! - The C++ `base::WeakPtr` of each callback is a `Weak` of the advertiser's
//!   state. A callback whose advertiser was dropped is dropped without running.
//!   A callback may drop the advertiser: the state is kept alive by the running
//!   callback until it returns.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chrome_browser_s23::advertising_id::AdvertisingId;
use chromeos_ash_s19::quick_start_metrics::{
    FastPairAdvertisingErrorCode, MetricsSink, QuickStartMetrics,
};
use device_fido_s2::bluetooth_advertisement::{
    AdvertisementType, BluetoothAdvertisementData, BluetoothAdvertisementErrorCode,
};

/// `kFastPairServiceUuid`.
const FAST_PAIR_SERVICE_UUID: &str = "0000fe2c-0000-1000-8000-00805f9b34fb";

/// `kFastPairModelIdChromebook`.
const FAST_PAIR_MODEL_ID_CHROMEBOOK: [u8; 3] = [0x30, 0x68, 0x46];
/// `kFastPairModelIdChromebase`.
const FAST_PAIR_MODEL_ID_CHROMEBASE: [u8; 3] = [0xe9, 0x31, 0x6c];
/// `kFastPairModelIdChromebox`.
const FAST_PAIR_MODEL_ID_CHROMEBOX: [u8; 3] = [0xda, 0xde, 0x43];

/// `kCompanyId`.
const COMPANY_ID: u16 = 0x00e0;

/// `chromeos::DeviceType`, the form factor of the device: the enum of
/// `chromeos/constants/devicetype.h`, ported in `chromeos-printing-s1`.
pub use chromeos_printing_s1::devicetype::DeviceType;

/// The calls of a Bluetooth advertisement that [`FastPairAdvertiser`] makes.
pub trait FastPairBluetoothAdvertisement {
    /// `AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn FastPairBluetoothAdvertisementObserver>);

    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn FastPairBluetoothAdvertisementObserver>);

    /// `Unregister(success_callback, error_callback)`.
    fn unregister(
        &self,
        success_callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
    );
}

/// `device::BluetoothAdvertisement::Observer`.
pub trait FastPairBluetoothAdvertisementObserver {
    /// `AdvertisementReleased(advertisement)`.
    fn advertisement_released(&self, advertisement: &dyn FastPairBluetoothAdvertisement);
}

/// The calls of a Bluetooth adapter that [`FastPairAdvertiser`] makes.
pub trait FastPairBluetoothAdapter {
    /// The advertisement that the adapter registers.
    type Advertisement: FastPairBluetoothAdvertisement;

    /// `IsPresent()`.
    fn is_present(&self) -> bool;

    /// `IsPowered()`.
    fn is_powered(&self) -> bool;

    /// `RegisterAdvertisement(data, callback, error_callback)`.
    fn register_advertisement(
        &self,
        advertisement_data: BluetoothAdvertisementData,
        callback: Box<dyn FnOnce(Rc<Self::Advertisement>)>,
        error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
    );
}

/// `FastPairAdvertiser::Factory`, with the `CreateInstance` of the C++ class.
pub trait FastPairAdvertiserFactory<A: FastPairBluetoothAdapter + 'static> {
    /// `CreateInstance(adapter)`.
    fn create_instance(
        &self,
        adapter: Rc<A>,
        device_type: DeviceType,
        sink: MetricsSink,
    ) -> FastPairAdvertiser<A>;
}

/// `FastPairAdvertiser::Factory::Create`. Uses `factory` if there is one, and
/// otherwise makes a [`FastPairAdvertiser`].
pub fn create<A: FastPairBluetoothAdapter + 'static>(
    factory: Option<&dyn FastPairAdvertiserFactory<A>>,
    adapter: Rc<A>,
    device_type: DeviceType,
    sink: MetricsSink,
) -> FastPairAdvertiser<A> {
    match factory {
        Some(factory) => factory.create_instance(adapter, device_type, sink),
        None => FastPairAdvertiser::new(adapter, device_type, sink),
    }
}

/// `GetFastPairModelId()`. The model ID for the form factor; Chromebit and an
/// unknown form factor use the Chromebook ID.
pub fn get_fast_pair_model_id(device_type: DeviceType) -> Vec<u8> {
    match device_type {
        DeviceType::Chromebook => FAST_PAIR_MODEL_ID_CHROMEBOOK.to_vec(),
        DeviceType::Chromebase => FAST_PAIR_MODEL_ID_CHROMEBASE.to_vec(),
        DeviceType::Chromebox => FAST_PAIR_MODEL_ID_CHROMEBOX.to_vec(),
        DeviceType::Chromebit | DeviceType::Unknown => FAST_PAIR_MODEL_ID_CHROMEBOOK.to_vec(),
    }
}

/// `MapBluetoothAdvertisementErrorCode()`.
pub fn map_bluetooth_advertisement_error_code(
    error_code: BluetoothAdvertisementErrorCode,
) -> FastPairAdvertisingErrorCode {
    match error_code {
        BluetoothAdvertisementErrorCode::UnsupportedPlatform => {
            FastPairAdvertisingErrorCode::UnsupportedPlatform
        }
        BluetoothAdvertisementErrorCode::AdvertisementAlreadyExists => {
            FastPairAdvertisingErrorCode::AdvertisementAlreadyExists
        }
        BluetoothAdvertisementErrorCode::AdvertisementDoesNotExist => {
            FastPairAdvertisingErrorCode::AdvertisementDoesNotExist
        }
        BluetoothAdvertisementErrorCode::AdvertisementInvalidLength => {
            FastPairAdvertisingErrorCode::AdvertisementInvalidLength
        }
        BluetoothAdvertisementErrorCode::StartingAdvertisement => {
            FastPairAdvertisingErrorCode::StartingAdvertisement
        }
        BluetoothAdvertisementErrorCode::ResetAdvertising => {
            FastPairAdvertisingErrorCode::ResetAdvertising
        }
        BluetoothAdvertisementErrorCode::AdapterPoweredOff => {
            FastPairAdvertisingErrorCode::AdapterPoweredOff
        }
        BluetoothAdvertisementErrorCode::InvalidAdvertisementInterval => {
            FastPairAdvertisingErrorCode::InvalidAdvertisementInterval
        }
        BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode => {
            FastPairAdvertisingErrorCode::InvalidAdvertisementErrorCode
        }
    }
}

/// The observer of the advertisement. It holds the advertiser weakly, so that
/// the advertisement does not keep the advertiser alive.
struct ObserverTarget<A: FastPairBluetoothAdapter + 'static> {
    inner: Weak<Inner<A>>,
}

impl<A: FastPairBluetoothAdapter + 'static> FastPairBluetoothAdvertisementObserver
    for ObserverTarget<A>
{
    fn advertisement_released(&self, _advertisement: &dyn FastPairBluetoothAdvertisement) {
        if let Some(inner) = self.inner.upgrade() {
            inner.stop_advertising(Box::new(|| {}));
        }
    }
}

/// The state of the advertiser. Its callbacks hold it weakly.
struct Inner<A: FastPairBluetoothAdapter + 'static> {
    adapter: Rc<A>,
    device_type: DeviceType,
    /// `advertisement_`.
    advertisement: RefCell<Option<Rc<A::Advertisement>>>,
    /// `stop_callback_`.
    stop_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    /// `quick_start_metrics_`.
    quick_start_metrics: RefCell<QuickStartMetrics>,
    /// The observer that is added to the advertisement.
    observer: Rc<dyn FastPairBluetoothAdvertisementObserver>,
}

/// `FastPairAdvertiser`.
pub struct FastPairAdvertiser<A: FastPairBluetoothAdapter + 'static> {
    inner: Rc<Inner<A>>,
}

impl<A: FastPairBluetoothAdapter + 'static> FastPairAdvertiser<A> {
    /// `FastPairAdvertiser(adapter)`. The adapter must be present and powered.
    ///
    /// # Panics
    ///
    /// Panics if the adapter is not present or not powered (CHECK).
    pub fn new(adapter: Rc<A>, device_type: DeviceType, sink: MetricsSink) -> Self {
        assert!(
            adapter.is_present() && adapter.is_powered(),
            "the adapter must be present and powered"
        );
        let inner = Rc::new_cyclic(|weak: &Weak<Inner<A>>| Inner {
            adapter,
            device_type,
            advertisement: RefCell::new(None),
            stop_callback: RefCell::new(None),
            quick_start_metrics: RefCell::new(QuickStartMetrics::new(sink)),
            observer: Rc::new(ObserverTarget {
                inner: weak.clone(),
            }),
        });
        Self { inner }
    }

    /// `StartAdvertising(callback, error_callback, advertising_id)`.
    ///
    /// # Panics
    ///
    /// Panics if the adapter is not present or not powered, or if an
    /// advertisement is already registered (CHECK).
    pub fn start_advertising(
        &self,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
        advertising_id: &AdvertisingId,
    ) {
        assert!(
            self.inner.adapter.is_present() && self.inner.adapter.is_powered(),
            "the adapter must be present and powered"
        );
        assert!(
            self.inner.advertisement.borrow().is_none(),
            "an advertisement is already registered"
        );
        self.inner
            .register_advertisement(callback, error_callback, advertising_id);
    }

    /// `StopAdvertising(callback)`.
    pub fn stop_advertising(&self, callback: Box<dyn FnOnce()>) {
        self.inner.stop_advertising(callback);
    }

    /// `GenerateManufacturerMetadata(advertising_id)`: the bytes of the ID.
    pub fn generate_manufacturer_metadata(advertising_id: &AdvertisingId) -> Vec<u8> {
        advertising_id.as_bytes().to_vec()
    }
}

impl<A: FastPairBluetoothAdapter + 'static> Drop for FastPairAdvertiser<A> {
    /// `~FastPairAdvertiser()`: `StopAdvertising(base::DoNothing())`.
    fn drop(&mut self) {
        self.inner.stop_advertising(Box::new(|| {}));
    }
}

impl<A: FastPairBluetoothAdapter + 'static> Inner<A> {
    /// `StopAdvertising(callback)`.
    fn stop_advertising(self: &Rc<Self>, callback: Box<dyn FnOnce()>) {
        let advertisement = self.advertisement.borrow().clone();
        match advertisement {
            None => callback(),
            Some(advertisement) => self.unregister_advertisement(advertisement, callback),
        }
    }

    /// `RegisterAdvertisement(callback, error_callback, advertising_id)`.
    fn register_advertisement(
        self: &Rc<Self>,
        callback: Box<dyn FnOnce()>,
        error_callback: Box<dyn FnOnce()>,
        advertising_id: &AdvertisingId,
    ) {
        let mut advertisement_data = BluetoothAdvertisementData::new(AdvertisementType::Broadcast);
        advertisement_data.set_service_uuids(Some(vec![FAST_PAIR_SERVICE_UUID.to_string()]));

        let mut service_data = BTreeMap::new();
        service_data.insert(
            FAST_PAIR_SERVICE_UUID.to_string(),
            get_fast_pair_model_id(self.device_type),
        );
        advertisement_data.set_service_data(Some(service_data));

        let mut manufacturer_data = BTreeMap::new();
        manufacturer_data.insert(
            COMPANY_ID,
            FastPairAdvertiser::<A>::generate_manufacturer_metadata(advertising_id),
        );
        advertisement_data.set_manufacturer_data(Some(manufacturer_data));

        let weak_success = Rc::downgrade(self);
        let weak_error = Rc::downgrade(self);
        self.adapter.register_advertisement(
            advertisement_data,
            Box::new(move |advertisement| {
                if let Some(inner) = weak_success.upgrade() {
                    inner.on_register_advertisement(callback, advertisement);
                }
            }),
            Box::new(move |error_code| {
                if let Some(inner) = weak_error.upgrade() {
                    inner.on_register_advertisement_error(error_callback, error_code);
                }
            }),
        );
    }

    /// `OnRegisterAdvertisement(callback, advertisement)`.
    fn on_register_advertisement(
        self: &Rc<Self>,
        callback: Box<dyn FnOnce()>,
        advertisement: Rc<A::Advertisement>,
    ) {
        self.quick_start_metrics
            .borrow_mut()
            .record_fast_pair_advertisement_started(true, None);
        advertisement.add_observer(&self.observer);
        *self.advertisement.borrow_mut() = Some(advertisement);
        callback();
    }

    /// `OnRegisterAdvertisementError(error_callback, error_code)`.
    fn on_register_advertisement_error(
        self: &Rc<Self>,
        error_callback: Box<dyn FnOnce()>,
        error_code: BluetoothAdvertisementErrorCode,
    ) {
        self.quick_start_metrics
            .borrow_mut()
            .record_fast_pair_advertisement_started(
                false,
                Some(map_bluetooth_advertisement_error_code(error_code)),
            );
        error_callback();
    }

    /// `UnregisterAdvertisement(callback)`.
    fn unregister_advertisement(
        self: &Rc<Self>,
        advertisement: Rc<A::Advertisement>,
        callback: Box<dyn FnOnce()>,
    ) {
        *self.stop_callback.borrow_mut() = Some(callback);
        advertisement.remove_observer(&self.observer);
        let weak_success = Rc::downgrade(self);
        let weak_error = Rc::downgrade(self);
        advertisement.unregister(
            Box::new(move || {
                if let Some(inner) = weak_success.upgrade() {
                    inner.on_unregister_advertisement();
                }
            }),
            Box::new(move |error_code| {
                if let Some(inner) = weak_error.upgrade() {
                    inner.on_unregister_advertisement_error(error_code);
                }
            }),
        );
    }

    /// Runs the stop callback, after the borrows of the state are released.
    fn run_stop_callback(&self) {
        let callback = self.stop_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// `OnUnregisterAdvertisement()`.
    fn on_unregister_advertisement(self: &Rc<Self>) {
        *self.advertisement.borrow_mut() = None;
        self.quick_start_metrics
            .borrow_mut()
            .record_fast_pair_advertisement_ended(true, None);
        self.run_stop_callback();
    }

    /// `OnUnregisterAdvertisementError(error_code)`.
    fn on_unregister_advertisement_error(
        self: &Rc<Self>,
        error_code: BluetoothAdvertisementErrorCode,
    ) {
        *self.advertisement.borrow_mut() = None;
        self.quick_start_metrics
            .borrow_mut()
            .record_fast_pair_advertisement_ended(
                false,
                Some(map_bluetooth_advertisement_error_code(error_code)),
            );
        self.run_stop_callback();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chrome_browser_s23::advertising_id::AdvertisingId;
    use chromeos_ash_s19::quick_start_metrics::MetricsSink;
    use chromium_base::metrics::Histograms;
    use chromium_base::observers::ObserverList;
    use device_fido_s2::bluetooth_advertisement::{
        BluetoothAdvertisementData, BluetoothAdvertisementErrorCode,
    };

    use super::{
        get_fast_pair_model_id, DeviceType, FastPairAdvertiser, FastPairBluetoothAdapter,
        FastPairBluetoothAdvertisement, FastPairBluetoothAdvertisementObserver,
    };

    const FAST_PAIR_SERVICE_UUID: &str = "0000fe2c-0000-1000-8000-00805f9b34fb";
    const START_SUCCEEDED: &str = "QuickStart.FastPairAdvertisementStarted.Succeeded";
    const START_ERROR_CODE: &str = "QuickStart.FastPairAdvertisementStarted.ErrorCode";
    const END_SUCCEEDED: &str = "QuickStart.FastPairAdvertisementEnded.Succeeded";
    const END_ERROR_CODE: &str = "QuickStart.FastPairAdvertisementEnded.ErrorCode";
    const END_DURATION: &str = "QuickStart.FastPairAdvertisementEnded.Duration";

    type Advertiser = FastPairAdvertiser<MockBluetoothAdapterWithAdvertisements>;

    /// What the mock adapter got from `RegisterAdvertisement`.
    struct RegisterAdvertisementArgs {
        data: BluetoothAdvertisementData,
        callback: Box<dyn FnOnce(Rc<FakeBluetoothAdvertisement>)>,
        error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
    }

    /// A present, powered adapter that keeps the arguments of the last
    /// registration.
    #[derive(Default)]
    struct MockBluetoothAdapterWithAdvertisements {
        register_args: RefCell<Option<RegisterAdvertisementArgs>>,
    }

    impl FastPairBluetoothAdapter for MockBluetoothAdapterWithAdvertisements {
        type Advertisement = FakeBluetoothAdvertisement;

        fn is_present(&self) -> bool {
            true
        }

        fn is_powered(&self) -> bool {
            true
        }

        fn register_advertisement(
            &self,
            advertisement_data: BluetoothAdvertisementData,
            callback: Box<dyn FnOnce(Rc<FakeBluetoothAdvertisement>)>,
            error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
        ) {
            *self.register_args.borrow_mut() = Some(RegisterAdvertisementArgs {
                data: advertisement_data,
                callback,
                error_callback,
            });
        }
    }

    /// A fake advertisement. Its observers are told when it is released.
    struct FakeBluetoothAdvertisement {
        observers: ObserverList<dyn FastPairBluetoothAdvertisementObserver>,
        should_unregister_succeed: Cell<bool>,
        called_unregister_success_callback: Cell<bool>,
        called_unregister_error_callback: Cell<bool>,
    }

    impl Default for FakeBluetoothAdvertisement {
        fn default() -> Self {
            Self {
                observers: ObserverList::default(),
                should_unregister_succeed: Cell::new(true),
                called_unregister_success_callback: Cell::new(false),
                called_unregister_error_callback: Cell::new(false),
            }
        }
    }

    impl FastPairBluetoothAdvertisement for FakeBluetoothAdvertisement {
        fn add_observer(&self, observer: &Rc<dyn FastPairBluetoothAdvertisementObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn FastPairBluetoothAdvertisementObserver>) {
            self.observers.remove(observer);
        }

        fn unregister(
            &self,
            success_callback: Box<dyn FnOnce()>,
            error_callback: Box<dyn FnOnce(BluetoothAdvertisementErrorCode)>,
        ) {
            // The flags are set before the callbacks run, as in the C++ fake,
            // because a callback may destroy the advertisement.
            if self.should_unregister_succeed.get() {
                self.called_unregister_success_callback.set(true);
                success_callback();
                return;
            }
            self.called_unregister_error_callback.set(true);
            error_callback(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode);
        }
    }

    impl FakeBluetoothAdvertisement {
        fn has_observer(&self, observer: &Rc<dyn FastPairBluetoothAdvertisementObserver>) -> bool {
            self.observers.has(observer)
        }

        /// `ReleaseAdvertisement()`: tells the observers that it is released.
        fn release_advertisement(&self) {
            self.observers
                .notify(|observer| observer.advertisement_released(self));
        }
    }

    /// The fixture of `FastPairAdvertiserTest`, with the expected counts of its
    /// histograms. The histograms are read from the advertiser's metrics.
    struct Fixture {
        adapter: Rc<MockBluetoothAdapterWithAdvertisements>,
        advertiser: Option<Rc<Advertiser>>,
        histograms: Histograms,
        called_on_start_advertising: Rc<Cell<bool>>,
        called_on_start_advertising_error: Rc<Cell<bool>>,
        called_on_stop_advertising: Rc<Cell<bool>>,
        expected_start_success_count: usize,
        expected_start_failure_count: usize,
        expected_start_error_bucket_count: usize,
        expected_end_success_count: usize,
        expected_end_failure_count: usize,
    }

    impl Fixture {
        fn new(device_type: DeviceType) -> Self {
            let adapter = Rc::new(MockBluetoothAdapterWithAdvertisements::default());
            let sink = MetricsSink::default();
            let histograms = sink.histograms().clone();
            let advertiser = Rc::new(FastPairAdvertiser::new(
                Rc::clone(&adapter),
                device_type,
                sink,
            ));
            Self {
                adapter,
                advertiser: Some(advertiser),
                histograms,
                called_on_start_advertising: Rc::new(Cell::new(false)),
                called_on_start_advertising_error: Rc::new(Cell::new(false)),
                called_on_stop_advertising: Rc::new(Cell::new(false)),
                expected_start_success_count: 0,
                expected_start_failure_count: 0,
                expected_start_error_bucket_count: 0,
                expected_end_success_count: 0,
                expected_end_failure_count: 0,
            }
        }

        /// The advertiser. Panics if the test has taken it.
        fn advertiser(&self) -> &Rc<Advertiser> {
            self.advertiser
                .as_ref()
                .unwrap_or_else(|| panic!("the advertiser was taken"))
        }

        fn start_advertising(&self) {
            let started = Rc::clone(&self.called_on_start_advertising);
            let errored = Rc::clone(&self.called_on_start_advertising_error);
            self.advertiser().start_advertising(
                Box::new(move || started.set(true)),
                Box::new(move || errored.set(true)),
                &AdvertisingId::from_bytes([1, 2, 3, 4, 5, 6]),
            );
            let uuids = self
                .register_args()
                .data
                .service_uuids()
                .unwrap_or_default();
            assert_eq!(uuids, vec![FAST_PAIR_SERVICE_UUID.to_string()]);
        }

        /// The arguments of the last registration. The borrow is kept only
        /// while the returned guard is alive.
        fn register_args(&self) -> std::cell::RefMut<'_, RegisterAdvertisementArgs> {
            std::cell::RefMut::map(self.adapter.register_args.borrow_mut(), |args| {
                args.as_mut().unwrap_or_else(|| panic!("no registration"))
            })
        }

        /// The service data of the last registration.
        fn registered_service_data(&self) -> BTreeMap<String, Vec<u8>> {
            self.register_args().data.service_data().unwrap_or_default()
        }

        /// Completes the registration with `advertisement`.
        fn complete_register(&self, advertisement: Rc<FakeBluetoothAdvertisement>) {
            let args = self.adapter.register_args.borrow_mut().take();
            if let Some(args) = args {
                (args.callback)(advertisement);
            }
        }

        /// Fails the registration with `error_code`.
        fn fail_register(&self, error_code: BluetoothAdvertisementErrorCode) {
            let args = self.adapter.register_args.borrow_mut().take();
            if let Some(args) = args {
                (args.error_callback)(error_code);
            }
        }

        fn stop_advertising(&self) {
            let stopped = Rc::clone(&self.called_on_stop_advertising);
            self.advertiser()
                .stop_advertising(Box::new(move || stopped.set(true)));
        }

        /// `TestExpectedStartMetrics`.
        fn expect_start_metrics(
            &mut self,
            should_succeed: bool,
            error_code: Option<BluetoothAdvertisementErrorCode>,
        ) {
            if should_succeed {
                self.expected_start_success_count += 1;
                assert_eq!(
                    self.histograms.count(START_SUCCEEDED, 1),
                    self.expected_start_success_count
                );
                return;
            }
            self.expected_start_failure_count += 1;
            self.expected_start_error_bucket_count += 1;
            assert_eq!(
                self.histograms.count(START_SUCCEEDED, 0),
                self.expected_start_failure_count
            );
            let code = error_code.map_or(0, |code| {
                super::map_bluetooth_advertisement_error_code(code) as i64
            });
            assert_eq!(
                self.histograms.count(START_ERROR_CODE, code),
                self.expected_start_error_bucket_count
            );
        }

        /// `TestExpectedStopMetrics`.
        fn expect_stop_metrics(
            &mut self,
            should_succeed: bool,
            error_code: Option<BluetoothAdvertisementErrorCode>,
        ) {
            if should_succeed {
                self.expected_end_success_count += 1;
                assert_eq!(
                    self.histograms.count(END_SUCCEEDED, 1),
                    self.expected_end_success_count
                );
                assert_eq!(
                    self.histograms.total(END_DURATION),
                    self.expected_end_success_count
                );
                return;
            }
            self.expected_end_failure_count += 1;
            assert_eq!(
                self.histograms.count(END_SUCCEEDED, 0),
                self.expected_end_failure_count
            );
            let code = error_code.map_or(0, |code| {
                super::map_bluetooth_advertisement_error_code(code) as i64
            });
            assert_eq!(
                self.histograms.count(END_ERROR_CODE, code),
                self.expected_end_failure_count
            );
        }
    }

    #[test]
    fn test_start_advertising_success() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        let observer = Rc::clone(&fx.advertiser().inner.observer);
        fx.complete_register(Rc::clone(&fake));

        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(!fx.called_on_stop_advertising.get());
        assert!(fake.has_observer(&observer));
        fx.expect_start_metrics(true, None);
    }

    #[test]
    fn test_start_advertising_error() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        fx.fail_register(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode);

        assert!(!fx.called_on_start_advertising.get());
        assert!(fx.called_on_start_advertising_error.get());
        assert!(!fx.called_on_stop_advertising.get());
        fx.expect_start_metrics(
            false,
            Some(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode),
        );
    }

    #[test]
    fn test_stop_advertising_success() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        fx.complete_register(Rc::clone(&fake));
        fake.should_unregister_succeed.set(true);
        fx.stop_advertising();

        assert!(fake.called_unregister_success_callback.get());
        assert!(!fake.called_unregister_error_callback.get());
        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(fx.called_on_stop_advertising.get());
        fx.expect_start_metrics(true, None);
        fx.expect_stop_metrics(true, None);
    }

    #[test]
    fn test_stop_advertising_error() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        fx.complete_register(Rc::clone(&fake));
        fake.should_unregister_succeed.set(false);
        fx.stop_advertising();

        assert!(!fake.called_unregister_success_callback.get());
        assert!(fake.called_unregister_error_callback.get());
        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(fx.called_on_stop_advertising.get());
        fx.expect_start_metrics(true, None);
        fx.expect_stop_metrics(
            false,
            Some(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode),
        );
    }

    #[test]
    fn test_advertisement_released() {
        let fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        let observer = Rc::clone(&fx.advertiser().inner.observer);
        fx.complete_register(Rc::clone(&fake));
        assert!(fake.has_observer(&observer));

        fake.release_advertisement();

        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(!fx.called_on_stop_advertising.get());
        assert!(!fake.has_observer(&observer));
    }

    #[test]
    fn test_generate_manufacturer_metadata() {
        let advertising_id = AdvertisingId::from_bytes([9, 8, 7, 6, 5, 4]);
        let metadata = Advertiser::generate_manufacturer_metadata(&advertising_id);
        let id_bytes = advertising_id.as_bytes();
        assert_eq!(id_bytes.len(), metadata.len());
        for (i, byte) in id_bytes.iter().enumerate() {
            assert_eq!(metadata.get(i), Some(byte));
        }
    }

    #[test]
    fn test_fast_pair_advertising_registering_errors() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        let errors = [
            BluetoothAdvertisementErrorCode::UnsupportedPlatform,
            BluetoothAdvertisementErrorCode::AdvertisementAlreadyExists,
            BluetoothAdvertisementErrorCode::AdvertisementDoesNotExist,
            BluetoothAdvertisementErrorCode::AdvertisementInvalidLength,
            BluetoothAdvertisementErrorCode::StartingAdvertisement,
            BluetoothAdvertisementErrorCode::ResetAdvertising,
            BluetoothAdvertisementErrorCode::AdapterPoweredOff,
            BluetoothAdvertisementErrorCode::InvalidAdvertisementInterval,
            BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode,
        ];
        for error_code in errors {
            fx.start_advertising();
            fx.fail_register(error_code);
            assert!(!fx.called_on_start_advertising.get());
            assert!(fx.called_on_start_advertising_error.get());
            fx.expect_start_metrics(false, Some(error_code));
            // Each error code has its own bucket, so the count of the bucket
            // starts again, as in the C++ test.
            fx.expected_start_error_bucket_count = 0;
            fx.called_on_start_advertising_error.set(false);
        }
    }

    #[test]
    fn test_start_advertising_delete_in_error_callback() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        // The test owns the advertiser, and the error callback deletes it.
        let advertiser = fx
            .advertiser
            .take()
            .unwrap_or_else(|| panic!("no advertiser"));
        let weak = Rc::downgrade(&advertiser);
        let slot: Rc<RefCell<Option<Rc<Advertiser>>>> = Rc::new(RefCell::new(Some(advertiser)));
        let deleter = Rc::clone(&slot);
        let owner = slot.borrow().clone().unwrap_or_else(|| panic!("no owner"));
        owner.start_advertising(
            Box::new(|| {}),
            Box::new(move || {
                deleter.borrow_mut().take();
            }),
            &AdvertisingId::from_bytes([1, 2, 3, 4, 5, 6]),
        );
        drop(owner);
        fx.fail_register(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode);

        assert!(slot.borrow().is_none());
        assert!(weak.upgrade().is_none());
        fx.expect_start_metrics(
            false,
            Some(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode),
        );
    }

    #[test]
    fn test_stop_advertising_success_delete_in_callback() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        fx.complete_register(Rc::clone(&fake));
        fake.should_unregister_succeed.set(true);

        let advertiser = fx
            .advertiser
            .take()
            .unwrap_or_else(|| panic!("no advertiser"));
        let weak = Rc::downgrade(&advertiser);
        let slot: Rc<RefCell<Option<Rc<Advertiser>>>> = Rc::new(RefCell::new(Some(advertiser)));
        let deleter = Rc::clone(&slot);
        let owner = slot.borrow().clone().unwrap_or_else(|| panic!("no owner"));
        owner.stop_advertising(Box::new(move || {
            deleter.borrow_mut().take();
        }));
        drop(owner);

        assert!(fake.called_unregister_success_callback.get());
        assert!(!fake.called_unregister_error_callback.get());
        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(slot.borrow().is_none());
        assert!(weak.upgrade().is_none());
        fx.expect_start_metrics(true, None);
        fx.expect_stop_metrics(true, None);
    }

    #[test]
    fn test_stop_advertising_error_delete_in_callback() {
        let mut fx = Fixture::new(DeviceType::Chromebook);
        fx.start_advertising();
        let fake = Rc::new(FakeBluetoothAdvertisement::default());
        fx.complete_register(Rc::clone(&fake));
        fake.should_unregister_succeed.set(false);

        let advertiser = fx
            .advertiser
            .take()
            .unwrap_or_else(|| panic!("no advertiser"));
        let weak = Rc::downgrade(&advertiser);
        let slot: Rc<RefCell<Option<Rc<Advertiser>>>> = Rc::new(RefCell::new(Some(advertiser)));
        let deleter = Rc::clone(&slot);
        let owner = slot.borrow().clone().unwrap_or_else(|| panic!("no owner"));
        owner.stop_advertising(Box::new(move || {
            deleter.borrow_mut().take();
        }));
        drop(owner);

        assert!(!fake.called_unregister_success_callback.get());
        assert!(fake.called_unregister_error_callback.get());
        assert!(fx.called_on_start_advertising.get());
        assert!(!fx.called_on_start_advertising_error.get());
        assert!(slot.borrow().is_none());
        assert!(weak.upgrade().is_none());
        fx.expect_start_metrics(true, None);
        fx.expect_stop_metrics(
            false,
            Some(BluetoothAdvertisementErrorCode::InvalidAdvertisementErrorCode),
        );
    }

    /// `FastPairAdvertiserModelIdsTest.ModelIds`, for the five cases of its
    /// `kModelIdsTestCases`.
    #[test]
    fn model_ids() {
        let cases = [
            (DeviceType::Chromebook, [0x30, 0x68, 0x46]),
            (DeviceType::Chromebox, [0xda, 0xde, 0x43]),
            (DeviceType::Chromebit, [0x30, 0x68, 0x46]),
            (DeviceType::Chromebase, [0xe9, 0x31, 0x6c]),
            (DeviceType::Unknown, [0x30, 0x68, 0x46]),
        ];
        for (device_type, model_id) in cases {
            let fx = Fixture::new(device_type);
            fx.start_advertising();
            let service_data = fx.registered_service_data();
            fx.complete_register(Rc::new(FakeBluetoothAdvertisement::default()));
            assert_eq!(
                service_data.get(FAST_PAIR_SERVICE_UUID),
                Some(&model_id.to_vec())
            );
            assert_eq!(get_fast_pair_model_id(device_type), model_id.to_vec());
        }
    }
}
