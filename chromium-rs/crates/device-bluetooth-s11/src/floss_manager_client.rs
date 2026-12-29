// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/bluetooth/floss/floss_manager_client.h` and
//! `device/bluetooth/floss/floss_manager_client.cc`.
//!
//! The client observes the Floss manager, which lists the adapters and
//! reports when they appear, disappear or change their enabled state.
//!
//! The D-Bus calls that the client makes, and the object manager and the
//! exported callbacks that it uses, are the traits [`ManagerBus`],
//! [`ObjectManagerInterface`] and [`ExportedCallbacks`]. The caller implements
//! [`ManagerBus`] over the D-Bus bus. Each reply is passed to the callback
//! that the client gave with the call.
//!
//! The client runs on one thread. Its timers are posted to a
//! [`TaskQueue`], and the caller runs the queue.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering as AtomicOrdering;

use chromium_base::feature::FeatureList;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use components_update_client_s1::version::Version;
use dbus_s1::libdbus::LibDbus;
use dbus_s1::message::MessageReader;
use device_bluetooth_s1::bluez::features::LINK_LAYER_PRIVACY;
use device_bluetooth_s1::floss::features as floss_features;
use device_bluetooth_s1::floss::version as floss_version;
use device_bluetooth_s3::floss_dbus_client::{
    manager, DBusRead, DBusResult, DBusType, DBusTypeInfo, Error, FlossDBusClient,
    ResponseCallback, StructReader, Void, WeaklyOwnedCallback, WeaklyOwnedResponseCallback,
    ADAPTER_ENABLED_TIMEOUT_MS, MANAGER_INTERFACE, MANAGER_OBJECT,
};

/// `kExportedCallbacksPath`: the object path of the exported callbacks.
pub const EXPORTED_CALLBACKS_PATH: &str = "/org/chromium/bluetooth/manager/callback";

/// `kObjectManagerPath`: the Floss manager registers its object manager here.
pub const OBJECT_MANAGER_PATH: &str = "/";

/// `kSetFlossRetryCount`: how many times `SetFlossEnabled` is retried.
pub const SET_FLOSS_RETRY_COUNT: i32 = 3;

/// `kSetFlossRetryDelayMs`: the wait before a retry of a `GetFlossEnabled`
/// that did not match the target.
pub const SET_FLOSS_RETRY_DELAY_MS: i32 = 500;

/// `kSetFlossEnabledDBusTimeoutMs`: the D-Bus timeout of `SetFlossEnabled`.
/// The bus implementation of [`ManagerBus::set_floss_enabled`] uses it.
pub const SET_FLOSS_ENABLED_DBUS_TIMEOUT_MS: i32 = 10000;

/// The `ErrorCode`s of the exported callbacks, as `kErrorInvalidParameters` and
/// `kErrorDoesNotExist` of [`FlossDBusClient`].
const ERROR_INVALID_PARAMETERS: &str = FlossDBusClient::ERROR_INVALID_PARAMETERS;
const ERROR_DOES_NOT_EXIST: &str = FlossDBusClient::ERROR_DOES_NOT_EXIST;

/// The platform facts that the client reads. `BUILDFLAG(IS_CHROMEOS)`, the
/// global feature list and the hardware model name of
/// `base::SysInfo::HardwareModelName()` are passed in.
#[derive(Clone, Debug, Default)]
pub struct PlatformConfig {
    /// `BUILDFLAG(IS_CHROMEOS)`. Floss is set up in [`FlossManagerClient::init`]
    /// and the LL privacy setting is applied only on ChromeOS.
    pub is_chromeos: bool,
    /// The feature state that `floss::features` and `bluez::features` read.
    pub features: FeatureList,
    /// `base::SysInfo::HardwareModelName()`.
    pub hardware_model_name: String,
}

/// The adapter list entries and the callback interface of the client.
pub mod internal {
    /// `floss::internal::AdapterWithEnabled`: an adapter and whether it is
    /// enabled.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct AdapterWithEnabled {
        /// `hci_interface`.
        pub adapter: i32,
        /// `enabled`.
        pub enabled: bool,
    }

    /// `floss::internal::FlossManagerClientCallbacks`: the notifications that
    /// the Floss daemon sends to the client.
    pub trait FlossManagerClientCallbacks {
        /// An HCI interface appears or disappears.
        fn on_hci_device_changed(&self, adapter: i32, present: bool);

        /// An HCI interface is enabled or disabled.
        fn on_hci_enabled_changed(&self, adapter: i32, enabled: bool);

        /// The default adapter changes. This can happen because a new default
        /// adapter was chosen or the desired default adapter has its presence
        /// changed.
        fn on_default_adapter_changed(&self, adapter: i32);
    }
}

use internal::{AdapterWithEnabled, FlossManagerClientCallbacks};

/// `FlossManagerClient::Observer`. The defaults do nothing.
pub trait Observer {
    /// The presence of the manager daemon has changed.
    fn manager_present(&self, _present: bool) {}

    /// The presence of an adapter has changed.
    fn adapter_present(&self, _adapter: i32, _present: bool) {}

    /// An adapter is enabled or disabled.
    fn adapter_enabled_changed(&self, _adapter: i32, _enabled: bool) {}

    /// The default adapter has changed.
    fn default_adapter_changed(&self, _previous: i32, _adapter: i32) {}
}

/// One argument of a received call to an exported callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportedArg {
    /// An `int32`.
    Int32(i32),
    /// A `boolean`.
    Bool(bool),
}

/// The exported callback object: the methods that the Floss daemon calls.
pub trait ExportedCallbacks {
    /// Handles a call to `method_name` with the arguments that were read from
    /// the message. `Err` is the error reply to send back: the arguments do
    /// not match the method, or the method is not exported.
    fn handle_exported_call(&self, method_name: &str, args: &[ExportedArg]) -> Result<(), Error>;
}

/// The part of `dbus::ObjectManager::Interface` that the client implements.
pub trait ObjectManagerInterface {
    /// `CreateProperties`.
    fn create_properties(&self, object_path: &str, interface_name: &str) -> EmptyPropertySet;

    /// `ObjectAdded`: an object of the interface appears.
    fn object_added(&self, object_path: &str, interface_name: &str);

    /// `ObjectRemoved`: an object of the interface is gone.
    fn object_removed(&self, object_path: &str, interface_name: &str);
}

/// The `dbus::PropertySet` that `CreateProperties` returns. The client has no
/// properties and no changed callback, so the set only keeps the interface name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmptyPropertySet {
    /// The interface that the set is for.
    pub interface_name: String,
}

/// The D-Bus calls of the client and the registrations that it makes on the
/// bus. The caller implements it over the real bus.
///
/// Each method call takes the callback that gets the reply. A reply may come
/// before the method returns, and the client handles it like any other reply.
/// Each call that is not answered (for example a method the daemon does not
/// have) simply drops its callback, as the C++ does not run it either.
pub trait ManagerBus {
    /// `GetObjectProxy(service, path) != nullptr`.
    fn has_object_proxy(&self, service_name: &str, object_path: &str) -> bool;

    /// `ExportCallback`: exports `method_names` on `interface_name` at
    /// `object_path`. Calls to them go to `handler`. Returns false if the
    /// object could not be exported. When it returns true, all the methods are
    /// exported, and the client registers with the manager.
    fn export_callbacks(
        &self,
        object_path: &str,
        interface_name: &str,
        method_names: &[&str],
        handler: Weak<dyn ExportedCallbacks>,
    ) -> bool;

    /// `UnregisterExportedObject`.
    fn unregister_exported_object(&self, object_path: &str);

    /// `GetObjectManager(service, path)` and `RegisterInterface`.
    fn register_object_manager_interface(
        &self,
        service_name: &str,
        object_manager_path: &str,
        interface_name: &str,
        interface: Weak<dyn ObjectManagerInterface>,
    );

    /// `UnregisterInterface` of the object manager.
    fn unregister_object_manager_interface(&self, interface_name: &str);

    /// `GetFlossEnabled` on the manager.
    fn get_floss_enabled(&self, callback: ResponseCallback<bool>);

    /// `SetFlossEnabled` on the manager. The bus uses
    /// [`SET_FLOSS_ENABLED_DBUS_TIMEOUT_MS`].
    fn set_floss_enabled(&self, enable: bool, callback: ResponseCallback<Void>);

    /// `GetDefaultAdapter` on the manager.
    fn get_default_adapter(&self, callback: ResponseCallback<i32>);

    /// `GetAvailableAdapters` on the manager.
    fn get_available_adapters(&self, callback: ResponseCallback<Vec<AdapterWithEnabled>>);

    /// `GetAdapterEnabled` on the manager.
    fn get_adapter_enabled(&self, adapter: i32, callback: ResponseCallback<bool>);

    /// `RegisterCallback` on the manager, with the path of the exported callbacks.
    fn register_callback(&self, callback_path: &str, callback: ResponseCallback<Void>);

    /// `Start` or `Stop` on the manager, with the adapter. `member` is
    /// [`manager::START`] or [`manager::STOP`].
    fn start_or_stop_adapter(&self, member: &str, adapter: i32, callback: ResponseCallback<Void>);

    /// `GetFlossApiVersion` on the manager.
    fn get_floss_api_version(&self, callback: ResponseCallback<u32>);

    /// `SetLLPrivacy` on the experimental interface of the manager.
    fn set_ll_privacy(&self, enable: bool, callback: ResponseCallback<bool>);
}

/// The Floss manager client. See the module documentation.
///
/// The C++ class is created with `Create()` and owned by a `unique_ptr`. Here
/// [`FlossManagerClient::create`] returns an `Rc`, because the callbacks hold
/// weak references to the client.
pub struct FlossManagerClient {
    weak_self: Weak<Self>,
    platform: PlatformConfig,
    task_queue: TaskQueue,
    /// `FlossDBusClient`: the base class, which holds `version_`.
    base: RefCell<FlossDBusClient>,
    /// `bus_`: set by `Init`.
    bus: RefCell<Option<Rc<dyn ManagerBus>>>,
    /// Whether `RegisterInterface` was done, so `object_manager_` is set.
    object_manager_registered: Cell<bool>,
    /// `manager_available_`.
    manager_available: Cell<bool>,
    /// `default_adapter_`.
    default_adapter: Cell<i32>,
    /// `adapter_to_enabled_`: the adapters that are present, and their state.
    adapter_to_enabled: RefCell<BTreeMap<i32, bool>>,
    /// `adapter_present_pending_`: adapters whose enabled state is unknown.
    adapter_present_pending: RefCell<BTreeSet<i32>>,
    /// `service_name_`.
    service_name: RefCell<String>,
    /// `observers_`.
    observers: ObserverList<dyn Observer>,
    /// `init_`.
    init: Cell<bool>,
    /// `adapter_enabled_callback_`.
    adapter_enabled_callback: RefCell<Option<Rc<WeaklyOwnedResponseCallback<Void>>>>,
    /// `set_floss_enabled_callback_`.
    set_floss_enabled_callback: RefCell<Option<Rc<WeaklyOwnedResponseCallback<bool>>>>,
    /// `on_ready_`.
    on_ready: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl FlossManagerClient {
    /// `Create()`: a client that is not initialized yet. `task_queue` runs the
    /// timers and the retries.
    pub fn create(platform: PlatformConfig, task_queue: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            platform,
            task_queue,
            base: RefCell::new(FlossDBusClient::new()),
            bus: RefCell::new(None),
            object_manager_registered: Cell::new(false),
            manager_available: Cell::new(false),
            default_adapter: Cell::new(0),
            adapter_to_enabled: RefCell::new(BTreeMap::new()),
            adapter_present_pending: RefCell::new(BTreeSet::new()),
            service_name: RefCell::new(String::new()),
            observers: ObserverList::default(),
            init: Cell::new(false),
            adapter_enabled_callback: RefCell::new(None),
            set_floss_enabled_callback: RefCell::new(None),
            on_ready: RefCell::new(None),
        })
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `GetAdapters`: the present adapters, in ascending order.
    pub fn get_adapters(&self) -> Vec<i32> {
        self.adapter_to_enabled.borrow().keys().copied().collect()
    }

    /// `GetDefaultAdapter`.
    pub fn get_default_adapter(&self) -> i32 {
        self.default_adapter.get()
    }

    /// `GetAdapterPresent`.
    pub fn get_adapter_present(&self, adapter: i32) -> bool {
        self.adapter_to_enabled.borrow().contains_key(&adapter)
    }

    /// `GetAdapterEnabled`: `false` for an adapter that is not present.
    pub fn get_adapter_enabled(&self, adapter: i32) -> bool {
        self.adapter_to_enabled
            .borrow()
            .get(&adapter)
            .copied()
            .unwrap_or(false)
    }

    /// `GetFlossApiVersion`.
    pub fn get_floss_api_version(&self) -> Version {
        self.base.borrow().version.clone()
    }

    /// `IsInitialized`.
    pub fn is_initialized(&self) -> bool {
        self.init.get()
    }

    /// `SetAdapterEnabled`. Only the default adapter is switched; for another
    /// adapter the callback is dropped unanswered, as in C++. If the adapter
    /// does not change state within the adapter timeout, the callback gets
    /// `ERROR_NO_RESPONSE`.
    pub fn set_adapter_enabled(
        &self,
        adapter: i32,
        enabled: bool,
        callback: ResponseCallback<Void>,
    ) {
        if adapter != self.get_default_adapter() {
            return;
        }

        let timeout_ms = ADAPTER_ENABLED_TIMEOUT_MS.load(AtomicOrdering::Relaxed);
        let pending = WeaklyOwnedCallback::create_with_timeout(
            callback,
            timeout_ms,
            Err(Error::new(FlossDBusClient::ERROR_NO_RESPONSE, "")),
            &self.task_queue,
        );
        // The old callback, if any, is dropped without running.
        *self.adapter_enabled_callback.borrow_mut() = Some(pending);

        let command = if enabled {
            manager::START
        } else {
            manager::STOP
        };
        let reply = self.weak_callback(|this, result: DBusResult<Void>| {
            this.on_set_adapter_enabled(result);
        });
        self.with_bus(reply, |bus, reply| {
            bus.start_or_stop_adapter(command, adapter, reply);
        });
    }

    /// `SetLLPrivacy`.
    pub fn set_ll_privacy(&self, callback: ResponseCallback<bool>, enable: bool) {
        self.with_bus(callback, |bus, callback| {
            bus.set_ll_privacy(enable, callback)
        });
    }

    /// `Init`: connects the client to the manager on `bus`. `service_name` is
    /// the name of the manager on the bus. `adapter_index` is not used: the
    /// manager handles all adapters. `version` is not used, as in C++.
    /// `on_ready` runs once the registration reply arrives, or at once when the
    /// client cannot be set up.
    pub fn init(
        &self,
        bus: Rc<dyn ManagerBus>,
        service_name: &str,
        _adapter_index: i32,
        _version: Version,
        on_ready: Box<dyn FnOnce()>,
    ) {
        self.init.set(false);
        *self.bus.borrow_mut() = Some(Rc::clone(&bus));
        *self.service_name.borrow_mut() = service_name.to_string();
        *self.on_ready.borrow_mut() = Some(on_ready);

        // The manager object proxy must exist, since the object manager is
        // only set up once the manager interface is available.
        if !bus.has_object_proxy(service_name, MANAGER_OBJECT) {
            self.run_on_ready();
            return;
        }

        let handler: Weak<dyn ExportedCallbacks> = self.weak_self.clone();
        let exported = bus.export_callbacks(
            EXPORTED_CALLBACKS_PATH,
            manager::CALLBACK_INTERFACE,
            &[
                manager::ON_HCI_DEVICE_CHANGED,
                manager::ON_HCI_ENABLED_CHANGED,
                manager::ON_DEFAULT_ADAPTER_CHANGED,
            ],
            handler,
        );
        if !exported {
            self.run_on_ready();
            return;
        }
        // The export is complete, so the client registers with the manager.
        self.register_with_manager();

        let interface: Weak<dyn ObjectManagerInterface> = self.weak_self.clone();
        bus.register_object_manager_interface(
            service_name,
            OBJECT_MANAGER_PATH,
            MANAGER_INTERFACE,
            interface,
        );
        self.object_manager_registered.set(true);

        if self.platform.is_chromeos {
            // Enable Floss, and retry a few times until the setting sticks.
            let target = floss_features::is_floss_enabled(
                &self.platform.features,
                &self.platform.hardware_model_name,
                true,
            );
            let complete = self.weak_callback(|this, result: DBusResult<bool>| {
                this.complete_set_floss_enabled(result);
            });
            self.set_floss_enabled(
                target,
                SET_FLOSS_RETRY_COUNT,
                SET_FLOSS_RETRY_DELAY_MS,
                Some(complete),
            );
        }
    }

    /// `GetFlossEnabledWithTarget`: asks whether Floss is enabled. If the reply
    /// matches `target`, the pending `SetFlossEnabled` callback gets it.
    /// Otherwise the enabled state is set again, with retries left.
    pub(crate) fn get_floss_enabled_with_target(
        &self,
        target: bool,
        retry: i32,
        retry_wait_ms: i32,
    ) {
        let reply = self.weak_callback(move |this, result: DBusResult<bool>| {
            this.handle_get_floss_enabled(target, retry, retry_wait_ms, result);
        });
        self.with_bus(reply, |bus, reply| bus.get_floss_enabled(reply));
    }

    /// `SetFlossEnabled`: sets Floss on or off at the platform level. `cb`, if
    /// given, is run once the state matches `enable`, or when the retries are
    /// used up.
    pub(crate) fn set_floss_enabled(
        &self,
        enable: bool,
        retry: i32,
        retry_wait_ms: i32,
        callback: Option<ResponseCallback<bool>>,
    ) {
        if let Some(callback) = callback {
            *self.set_floss_enabled_callback.borrow_mut() =
                Some(WeaklyOwnedCallback::create(callback));
        }

        let reply = self.weak_callback(move |this, result: DBusResult<Void>| {
            this.handle_set_floss_enabled(enable, retry, retry_wait_ms, result);
        });
        self.with_bus(reply, |bus, reply| bus.set_floss_enabled(enable, reply));
    }

    /// `DoGetFlossApiVersion`: asks the daemon for its Floss API version.
    pub(crate) fn do_get_floss_api_version(&self) {
        let reply = self.weak_callback(|this, result: DBusResult<u32>| {
            this.handle_get_floss_api_version(result);
        });
        self.with_bus(reply, |bus, reply| bus.get_floss_api_version(reply));
    }

    /// `IsCompatibleFlossApi`: whether the version is in the supported range.
    pub(crate) fn is_compatible_floss_api(&self) -> bool {
        let version = self.base.borrow().version.clone();
        version.compare(&floss_version::get_minimal_supported_version()) != Ordering::Less
            && version.compare(&floss_version::get_maximal_supported_version()) != Ordering::Greater
    }

    /// `OnSetAdapterEnabled`: only errors are handled here. A success is
    /// handled by `on_hci_enabled_changed`.
    pub(crate) fn on_set_adapter_enabled(&self, response: DBusResult<Void>) {
        if response.is_err() {
            let pending = self.adapter_enabled_callback.borrow_mut().take();
            if let Some(pending) = pending {
                pending.run(Err(Error::new(FlossDBusClient::ERROR_NO_RESPONSE, "")));
            }
        }
    }

    /// `RegisterWithManager`: registers the client with the manager, which
    /// reads the adapters and the default adapter.
    pub(crate) fn register_with_manager(&self) {
        // Get the Floss API version of the daemon.
        self.do_get_floss_api_version();

        // Register for the callbacks before the Get calls, so no change is missed.
        let reply = self.weak_callback(|this, result: DBusResult<Void>| {
            this.handle_register_callback(result);
        });
        self.with_bus(reply, |bus, reply| {
            bus.register_callback(EXPORTED_CALLBACKS_PATH, reply);
        });

        // Get the default adapter.
        let reply = self.weak_callback(|this, result: DBusResult<i32>| {
            this.handle_get_default_adapter(result);
        });
        self.with_bus(reply, |bus, reply| bus.get_default_adapter(reply));

        // Get the list of available adapters.
        let reply = self.weak_callback(|this, result: DBusResult<Vec<AdapterWithEnabled>>| {
            this.handle_get_available_adapters(result);
        });
        self.with_bus(reply, |bus, reply| bus.get_available_adapters(reply));

        self.manager_available.set(true);
        self.observers
            .notify(|observer| observer.manager_present(true));
    }

    /// `RemoveManager`: the manager is gone, so its adapters are gone too.
    pub(crate) fn remove_manager(&self) {
        // Keep the old adapters, then clear the current ones.
        let previous = std::mem::take(&mut *self.adapter_to_enabled.borrow_mut());
        self.adapter_present_pending.borrow_mut().clear();

        // Every old adapter gets a `present = false` notification.
        for adapter in previous.keys() {
            self.observers
                .notify(|observer| observer.adapter_present(*adapter, false));
        }

        self.manager_available.set(false);
        self.observers
            .notify(|observer| observer.manager_present(false));
    }

    /// `HandleGetDefaultAdapter`.
    pub(crate) fn handle_get_default_adapter(&self, response: DBusResult<i32>) {
        if let Ok(adapter) = response {
            self.on_default_adapter_changed(adapter);
        }
    }

    /// `HandleGetAvailableAdapters`: replaces the adapter list, and notifies
    /// the observers of the adapters that appeared or disappeared.
    pub(crate) fn handle_get_available_adapters(
        &self,
        adapters: DBusResult<Vec<AdapterWithEnabled>>,
    ) {
        let Ok(adapters) = adapters else {
            return;
        };

        let previous = std::mem::take(&mut *self.adapter_to_enabled.borrow_mut());

        // Clear the pending adapters. The first entry of an adapter wins, as
        // with `flat_map::insert`.
        self.adapter_present_pending.borrow_mut().clear();
        let mut current: BTreeMap<i32, bool> = BTreeMap::new();
        for entry in adapters {
            current.entry(entry.adapter).or_insert(entry.enabled);
        }
        *self.adapter_to_enabled.borrow_mut() = current.clone();

        // Each observer hears about the new adapters, and then about the
        // adapters that are gone.
        self.observers.notify(|observer| {
            for (adapter, enabled) in &current {
                if !previous.contains_key(adapter) {
                    observer.adapter_present(*adapter, true);
                    observer.adapter_enabled_changed(*adapter, *enabled);
                }
            }
            for adapter in previous.keys() {
                if !current.contains_key(adapter) {
                    observer.adapter_present(*adapter, false);
                }
            }
        });
    }

    /// `HandleRegisterCallback`: `init_` is set when the daemon's API is
    /// compatible. `on_ready` runs in either case.
    pub(crate) fn handle_register_callback(&self, result: DBusResult<Void>) {
        match result {
            Err(_) => self.init.set(false),
            Ok(_) => self.init.set(self.is_compatible_floss_api()),
        }
        self.run_on_ready();
    }

    /// `HandleGetAdapterEnabledAfterPresent`: the enabled state of a newly
    /// present adapter. Its presence is announced now.
    pub(crate) fn handle_get_adapter_enabled_after_present(
        &self,
        adapter: i32,
        response: DBusResult<bool>,
    ) {
        if !self.adapter_present_pending.borrow().contains(&adapter) {
            // The pending entry was cleared by `on_hci_enabled_changed`.
            return;
        }
        self.adapter_present_pending.borrow_mut().remove(&adapter);

        // Disabled, if the call failed.
        let enabled = response.unwrap_or(false);
        self.adapter_to_enabled
            .borrow_mut()
            .insert(adapter, enabled);

        // The enabled state is not sent here: the adapter queries it itself.
        self.observers
            .notify(|observer| observer.adapter_present(adapter, true));
    }

    /// `HandleSetFlossEnabled`: on an error, retries after `retry_wait_ms`
    /// while retries are left. On success, checks the state.
    pub(crate) fn handle_set_floss_enabled(
        &self,
        target: bool,
        retry: i32,
        retry_wait_ms: i32,
        response: DBusResult<Void>,
    ) {
        match response {
            Err(error) => {
                if retry > 0 {
                    self.post_delayed(retry_wait_ms, move |this| {
                        this.set_floss_enabled(target, retry - 1, retry_wait_ms, None);
                    });
                } else {
                    let callback = self.set_floss_enabled_callback.borrow_mut().take();
                    if let Some(callback) = callback {
                        callback.run(Err(error));
                    }
                }
            }
            Ok(_) => self.get_floss_enabled_with_target(target, retry, retry_wait_ms),
        }
    }

    /// `HandleGetFlossEnabled`: on an error, asks again after `retry_wait_ms`
    /// while retries are left. If the state does not match `target`, sets it
    /// again after [`SET_FLOSS_RETRY_DELAY_MS`]. Otherwise completes the
    /// pending `SetFlossEnabled` callback.
    pub(crate) fn handle_get_floss_enabled(
        &self,
        target: bool,
        retry: i32,
        retry_wait_ms: i32,
        response: DBusResult<bool>,
    ) {
        match response {
            Err(error) => {
                if retry > 0 {
                    self.post_delayed(retry_wait_ms, move |this| {
                        this.get_floss_enabled_with_target(target, retry - 1, retry_wait_ms);
                    });
                } else {
                    let callback = self.set_floss_enabled_callback.borrow_mut().take();
                    if let Some(callback) = callback {
                        callback.run(Err(error));
                    }
                }
            }
            Ok(floss_enabled) => {
                // The target does not match the state. Set it again.
                if floss_enabled != target && retry > 0 {
                    self.post_delayed(SET_FLOSS_RETRY_DELAY_MS, move |this| {
                        this.set_floss_enabled(target, retry - 1, retry_wait_ms, None);
                    });
                } else {
                    let callback = self.set_floss_enabled_callback.borrow_mut().take();
                    if let Some(callback) = callback {
                        callback.run(Ok(floss_enabled));
                    }
                }
            }
        }
    }

    /// `CompleteSetFlossEnabled`: applies LL privacy when Floss is on and the
    /// feature is available. The reply of the LL privacy call is not used.
    pub(crate) fn complete_set_floss_enabled(&self, result: DBusResult<bool>) {
        let Ok(enabled) = result else {
            return;
        };
        if floss_features::is_ll_privacy_available(
            &self.platform.features,
            self.platform.is_chromeos,
        ) && enabled
        {
            let link_layer_privacy = self.platform.features.is_enabled(&LINK_LAYER_PRIVACY);
            self.set_ll_privacy(Box::new(|_result: DBusResult<bool>| {}), link_layer_privacy);
        }
    }

    /// `HandleGetFlossApiVersion`: the version of the daemon. An error gives
    /// the version `0.0`.
    pub(crate) fn handle_get_floss_api_version(&self, response: DBusResult<u32>) {
        let version = match response {
            Err(_) => Version::parse("0.0"),
            Ok(value) => floss_version::into_version(value),
        };
        self.base.borrow_mut().version = version;
    }

    /// `OnHciDeviceChanged`. An adapter that appears is queried, and its
    /// presence is announced when the reply arrives.
    pub(crate) fn on_hci_device_changed_impl(&self, adapter: i32, present: bool) {
        let was_present = self.adapter_to_enabled.borrow().contains_key(&adapter);

        if !was_present && present {
            // Newly present. Its presence is announced once its state is known.
            let newly_pending = self.adapter_present_pending.borrow_mut().insert(adapter);
            if newly_pending {
                let reply = self.weak_callback(move |this, result: DBusResult<bool>| {
                    this.handle_get_adapter_enabled_after_present(adapter, result);
                });
                self.with_bus(reply, |bus, reply| bus.get_adapter_enabled(adapter, reply));
            }
        } else if was_present && !present {
            // The adapter is gone.
            self.adapter_to_enabled.borrow_mut().remove(&adapter);
            self.observers
                .notify(|observer| observer.adapter_present(adapter, present));
        } else if !was_present && !present {
            // Gone while pending: only the pending entry is cleared.
            self.adapter_present_pending.borrow_mut().remove(&adapter);
        }
        // Already present: nothing to do.
    }

    /// `OnHciEnabledChanged`.
    pub(crate) fn on_hci_enabled_changed_impl(&self, adapter: i32, enabled: bool) {
        self.adapter_to_enabled
            .borrow_mut()
            .insert(adapter, enabled);

        // The presence was not announced yet, so announce it now.
        let was_pending = self.adapter_present_pending.borrow_mut().remove(&adapter);
        if was_pending {
            self.observers
                .notify(|observer| observer.adapter_present(adapter, true));
        }

        self.observers
            .notify(|observer| observer.adapter_enabled_changed(adapter, enabled));

        if adapter == self.get_default_adapter() {
            let pending = self.adapter_enabled_callback.borrow_mut().take();
            if let Some(pending) = pending {
                pending.run(Ok(Void));
            }
        }
    }

    /// `OnDefaultAdapterChanged`.
    pub(crate) fn on_default_adapter_changed_impl(&self, adapter: i32) {
        let previous = self.default_adapter.get();
        self.default_adapter.set(adapter);
        self.observers
            .notify(|observer| observer.default_adapter_changed(previous, adapter));
    }

    /// Creates a weak reply: the closure runs only while the client is alive,
    /// as a `base::WeakPtr` does in C++.
    fn weak_callback<R: 'static>(
        &self,
        run: impl FnOnce(Rc<Self>, DBusResult<R>) + 'static,
    ) -> ResponseCallback<R> {
        let weak = self.weak_self.clone();
        Box::new(move |result: DBusResult<R>| {
            if let Some(this) = weak.upgrade() {
                run(this, result);
            }
        })
    }

    /// Posts `task` to run after `delay_ms`, while the client is alive.
    fn post_delayed(&self, delay_ms: i32, task: impl FnOnce(Rc<Self>) + 'static) {
        let weak = self.weak_self.clone();
        let _ =
            self.task_queue
                .post_delayed(TimeDelta::from_millis(i64::from(delay_ms)), move || {
                    if let Some(this) = weak.upgrade() {
                        task(this);
                    }
                });
    }

    /// Runs the `on_ready` callback, once.
    fn run_on_ready(&self) {
        let on_ready = self.on_ready.borrow_mut().take();
        if let Some(on_ready) = on_ready {
            on_ready();
        }
    }

    /// Calls the bus with `callback`. Without a bus, the callback gets the
    /// "DBus not initialized" error, as `FlossDBusClient::CallMethod` does.
    fn with_bus<R: 'static>(
        &self,
        callback: ResponseCallback<R>,
        call: impl FnOnce(&dyn ManagerBus, ResponseCallback<R>),
    ) {
        let bus = self.bus.borrow().clone();
        match bus {
            Some(bus) => call(bus.as_ref(), callback),
            None => callback(Err(Error::new(
                FlossDBusClient::ERROR_DBUS,
                "DBus not initialized",
            ))),
        }
    }
}

impl FlossManagerClientCallbacks for FlossManagerClient {
    fn on_hci_device_changed(&self, adapter: i32, present: bool) {
        self.on_hci_device_changed_impl(adapter, present);
    }

    fn on_hci_enabled_changed(&self, adapter: i32, enabled: bool) {
        self.on_hci_enabled_changed_impl(adapter, enabled);
    }

    fn on_default_adapter_changed(&self, adapter: i32) {
        self.on_default_adapter_changed_impl(adapter);
    }
}

impl ExportedCallbacks for FlossManagerClient {
    /// The argument parsing and the dispatch of `ExportedCallbackManager`. The
    /// arguments must have the types of the method, in order.
    fn handle_exported_call(&self, method_name: &str, args: &[ExportedArg]) -> Result<(), Error> {
        match (method_name, args) {
            (
                manager::ON_HCI_DEVICE_CHANGED,
                [ExportedArg::Int32(adapter), ExportedArg::Bool(present)],
            ) => {
                self.on_hci_device_changed(*adapter, *present);
                Ok(())
            }
            (
                manager::ON_HCI_ENABLED_CHANGED,
                [ExportedArg::Int32(adapter), ExportedArg::Bool(enabled)],
            ) => {
                self.on_hci_enabled_changed(*adapter, *enabled);
                Ok(())
            }
            (manager::ON_DEFAULT_ADAPTER_CHANGED, [ExportedArg::Int32(adapter)]) => {
                self.on_default_adapter_changed(*adapter);
                Ok(())
            }
            (
                manager::ON_HCI_DEVICE_CHANGED
                | manager::ON_HCI_ENABLED_CHANGED
                | manager::ON_DEFAULT_ADAPTER_CHANGED,
                _,
            ) => Err(Error::new(
                ERROR_INVALID_PARAMETERS,
                format!("Cannot parse the parameters of {method_name}"),
            )),
            _ => Err(Error::new(ERROR_DOES_NOT_EXIST, "Callback does not exist")),
        }
    }
}

impl ObjectManagerInterface for FlossManagerClient {
    /// `CreateProperties`: a property set with no properties.
    fn create_properties(&self, _object_path: &str, interface_name: &str) -> EmptyPropertySet {
        EmptyPropertySet {
            interface_name: interface_name.to_string(),
        }
    }

    /// `ObjectAdded`: when the manager interface appears, the client registers.
    fn object_added(&self, _object_path: &str, _interface_name: &str) {
        if self.manager_available.get() {
            return;
        }
        self.register_with_manager();
    }

    /// `ObjectRemoved`: when the manager interface is gone, its adapters go too.
    fn object_removed(&self, _object_path: &str, _interface_name: &str) {
        if !self.manager_available.get() {
            return;
        }
        self.remove_manager();
    }
}

impl Drop for FlossManagerClient {
    /// Unregisters from the object manager and unexports the callbacks.
    fn drop(&mut self) {
        let bus = self.bus.get_mut().take();
        if let Some(bus) = bus {
            if self.object_manager_registered.get() {
                bus.unregister_object_manager_interface(MANAGER_INTERFACE);
            }
            bus.unregister_exported_object(EXPORTED_CALLBACKS_PATH);
        }
    }
}

/// `GetDBusTypeInfo<AdapterWithEnabled>`: a `a{sv}` dictionary.
impl DBusType for AdapterWithEnabled {
    fn dbus_type_info() -> DBusTypeInfo {
        DBusTypeInfo {
            dbus_signature: "a{sv}".to_string(),
            type_name: "AdapterWithEnabled".to_string(),
        }
    }
}

/// `FlossDBusClient::ReadDBusParam<AdapterWithEnabled>`: reads the two fields,
/// both required.
impl DBusRead for AdapterWithEnabled {
    fn read<L: LibDbus>(reader: &mut MessageReader<L>, value: &mut Self) -> bool {
        let struct_reader = StructReader::<L, Self>::new(vec![
            (
                "hci_interface".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.adapter),
            ),
            (
                "enabled".to_string(),
                FlossDBusClient::create_field_reader(|v: &mut Self| &mut v.enabled),
            ),
        ]);
        struct_reader.read_dbus_param(reader, value)
    }
}
