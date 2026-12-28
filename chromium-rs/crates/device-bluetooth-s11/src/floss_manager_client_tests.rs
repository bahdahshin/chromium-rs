// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `device/bluetooth/floss/floss_manager_client_unittest.cc`.
//!
//! The C++ fixture mocks the D-Bus bus. [`FakeBus`] plays the same part: each
//! method call is answered by member name, as the mock's `ON_CALL` does, and
//! the exported callbacks are kept so the tests can send them.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use components_update_client_s1::version::Version;
use device_bluetooth_s1::floss::version as floss_version;
use device_bluetooth_s3::floss_dbus_client::{
    manager, DBusResult, Error, ResponseCallback, Void, MANAGER_INTERFACE, MANAGER_OBJECT,
};

use crate::floss_manager_client::internal::AdapterWithEnabled;
use crate::floss_manager_client::{
    ExportedArg, ExportedCallbacks, FlossManagerClient, ManagerBus, ObjectManagerInterface,
    Observer, PlatformConfig, EXPORTED_CALLBACKS_PATH, OBJECT_MANAGER_PATH,
};

/// `kMockAdaptersAvailable`.
const MOCK_ADAPTERS_AVAILABLE: [(i32, bool); 2] = [(0, false), (5, true)];

/// `GetCurrVersion()`: the maximal supported version.
fn get_curr_version() -> Version {
    floss_version::get_maximal_supported_version()
}

/// `TestManagerObserver`: records each notification.
#[derive(Default)]
struct TestManagerObserver {
    manager_present_count: Cell<i32>,
    manager_present: Cell<bool>,
    adapter_present_count: Cell<i32>,
    adapter_present: RefCell<BTreeMap<i32, bool>>,
    adapter_enabled_changed_count: Cell<i32>,
    adapter_enabled: RefCell<BTreeMap<i32, bool>>,
}

impl Observer for TestManagerObserver {
    fn manager_present(&self, present: bool) {
        self.manager_present_count
            .set(self.manager_present_count.get() + 1);
        self.manager_present.set(present);
    }

    fn adapter_present(&self, adapter: i32, present: bool) {
        self.adapter_present_count
            .set(self.adapter_present_count.get() + 1);
        self.adapter_present.borrow_mut().insert(adapter, present);
    }

    fn adapter_enabled_changed(&self, adapter: i32, enabled: bool) {
        self.adapter_enabled_changed_count
            .set(self.adapter_enabled_changed_count.get() + 1);
        self.adapter_enabled.borrow_mut().insert(adapter, enabled);
    }
}

/// The state that the fake bus and the tests share.
#[derive(Default)]
struct FakeState {
    /// `get_adapter_enabled_return_`.
    get_adapter_enabled_return: bool,
    /// `fail_setfloss_count_`.
    fail_setfloss_count: i32,
    /// `fail_getfloss_count_`.
    fail_getfloss_count: i32,
    /// `floss_enabled_target_`.
    floss_enabled_target: bool,
    /// `floss_api_version_`.
    floss_api_version: u32,
    /// `method_called_`: how often each member was called.
    method_called: BTreeMap<String, i32>,
    /// The exported callbacks, by object path.
    exported: BTreeMap<String, Weak<dyn ExportedCallbacks>>,
    /// The interfaces registered on the object manager.
    interfaces: BTreeSet<String>,
}

/// The fake bus: answers the calls of the client as the C++ mock does.
struct FakeBus {
    state: RefCell<FakeState>,
}

impl FakeBus {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(FakeState {
                floss_enabled_target: true,
                floss_api_version: 0x1234_abcd,
                ..FakeState::default()
            }),
        })
    }

    /// Counts a call to `member`.
    fn count(&self, member: &str) {
        let mut state = self.state.borrow_mut();
        *state.method_called.entry(member.to_string()).or_insert(0) += 1;
    }

    fn method_called(&self, member: &str) -> i32 {
        self.state
            .borrow()
            .method_called
            .get(member)
            .copied()
            .unwrap_or(0)
    }

    fn clear_method_called(&self) {
        self.state.borrow_mut().method_called.clear();
    }

    /// Sends a call to an exported callback, as the daemon does.
    fn send(&self, member: &str, args: &[ExportedArg]) -> Result<(), Error> {
        // The handler is taken out of the borrow before it runs.
        let handler = self
            .state
            .borrow()
            .exported
            .get(EXPORTED_CALLBACKS_PATH)
            .cloned();
        match handler.and_then(|weak| weak.upgrade()) {
            Some(handler) => handler.handle_exported_call(member, args),
            None => Err(Error::new("org.chromium.Error.DoesNotExist", "no handler")),
        }
    }

    fn send_hci_device(&self, adapter: i32, present: bool) -> Result<(), Error> {
        self.send(
            manager::ON_HCI_DEVICE_CHANGED,
            &[ExportedArg::Int32(adapter), ExportedArg::Bool(present)],
        )
    }

    fn send_hci_enabled(&self, adapter: i32, enabled: bool) -> Result<(), Error> {
        self.send(
            manager::ON_HCI_ENABLED_CHANGED,
            &[ExportedArg::Int32(adapter), ExportedArg::Bool(enabled)],
        )
    }

    fn is_interface_registered(&self, interface: &str) -> bool {
        self.state.borrow().interfaces.contains(interface)
    }
}

impl ManagerBus for FakeBus {
    fn has_object_proxy(&self, _service_name: &str, object_path: &str) -> bool {
        object_path == MANAGER_OBJECT
    }

    fn export_callbacks(
        &self,
        object_path: &str,
        _interface_name: &str,
        _method_names: &[&str],
        handler: Weak<dyn ExportedCallbacks>,
    ) -> bool {
        // Every method is exported successfully.
        self.state
            .borrow_mut()
            .exported
            .insert(object_path.to_string(), handler);
        true
    }

    fn unregister_exported_object(&self, object_path: &str) {
        self.state.borrow_mut().exported.remove(object_path);
    }

    fn register_object_manager_interface(
        &self,
        _service_name: &str,
        object_manager_path: &str,
        interface_name: &str,
        _interface: Weak<dyn ObjectManagerInterface>,
    ) {
        assert_eq!(object_manager_path, OBJECT_MANAGER_PATH);
        self.state
            .borrow_mut()
            .interfaces
            .insert(interface_name.to_string());
    }

    fn unregister_object_manager_interface(&self, interface_name: &str) {
        self.state.borrow_mut().interfaces.remove(interface_name);
    }

    fn get_floss_enabled(&self, callback: ResponseCallback<bool>) {
        self.count(manager::GET_FLOSS_ENABLED);
        let result = {
            let mut state = self.state.borrow_mut();
            if state.fail_getfloss_count > 0 {
                state.fail_getfloss_count -= 1;
                Err(Error::new("org.foo.bar", "GetFlossEnabled failed"))
            } else {
                Ok(state.floss_enabled_target)
            }
        };
        callback(result);
    }

    fn set_floss_enabled(&self, _enable: bool, callback: ResponseCallback<Void>) {
        self.count(manager::SET_FLOSS_ENABLED);
        let result = {
            let mut state = self.state.borrow_mut();
            if state.fail_setfloss_count > 0 {
                state.fail_setfloss_count -= 1;
                Err(Error::new("org.foo.bar", "SetFlossEnabled failed"))
            } else {
                Ok(Void)
            }
        };
        callback(result);
    }

    fn get_default_adapter(&self, _callback: ResponseCallback<i32>) {
        // The C++ mock has no reply for this method, so the callback is dropped.
        self.count(manager::GET_DEFAULT_ADAPTER);
    }

    fn get_available_adapters(&self, callback: ResponseCallback<Vec<AdapterWithEnabled>>) {
        self.count(manager::GET_AVAILABLE_ADAPTERS);
        let adapters = MOCK_ADAPTERS_AVAILABLE
            .iter()
            .map(|(adapter, enabled)| AdapterWithEnabled {
                adapter: *adapter,
                enabled: *enabled,
            })
            .collect();
        callback(Ok(adapters));
    }

    fn get_adapter_enabled(&self, _adapter: i32, callback: ResponseCallback<bool>) {
        self.count(manager::GET_ADAPTER_ENABLED);
        let enabled = self.state.borrow().get_adapter_enabled_return;
        callback(Ok(enabled));
    }

    fn register_callback(&self, _callback_path: &str, _callback: ResponseCallback<Void>) {
        // No reply in the C++ mock either.
        self.count(manager::REGISTER_CALLBACK);
    }

    fn start_or_stop_adapter(
        &self,
        member: &str,
        _adapter: i32,
        _callback: ResponseCallback<Void>,
    ) {
        self.count(member);
    }

    fn get_floss_api_version(&self, callback: ResponseCallback<u32>) {
        self.count(manager::GET_FLOSS_API_VERSION);
        let version = self.state.borrow().floss_api_version;
        callback(Ok(version));
    }

    fn set_ll_privacy(&self, _enable: bool, _callback: ResponseCallback<bool>) {
        self.count(device_bluetooth_s3::floss_dbus_client::experimental::SET_LL_PRIVACY);
    }
}

/// The fixture: a fake bus, a client on it, and the task queue of its timers.
struct Fixture {
    bus: Rc<FakeBus>,
    client: Rc<FlossManagerClient>,
    queue: TaskQueue,
}

impl Fixture {
    fn new(platform: PlatformConfig) -> Self {
        let queue = TaskQueue::default();
        let client = FlossManagerClient::create(platform, queue.clone());
        Self {
            bus: FakeBus::new(),
            client,
            queue,
        }
    }

    /// `client_->Init(bus_, kManagerInterface, -1, GetCurrVersion(), DoNothing)`.
    fn init(&self) {
        self.client.init(
            Rc::clone(&self.bus) as Rc<dyn ManagerBus>,
            MANAGER_INTERFACE,
            -1,
            get_curr_version(),
            Box::new(|| {}),
        );
    }

    fn add_observer(&self) -> Rc<TestManagerObserver> {
        let observer = Rc::new(TestManagerObserver::default());
        let as_observer: Rc<dyn Observer> = Rc::clone(&observer) as Rc<dyn Observer>;
        self.client.add_observer(&as_observer);
        observer
    }
}

/// `ExpectErrorResponse` of a reply.
fn expect_error_response(result: &Result<(), Error>) {
    assert!(result.is_err(), "expected an error reply");
}

/// `ExpectNormalResponse` of a reply.
fn expect_normal_response(result: &Result<(), Error>) {
    assert!(result.is_ok(), "expected a normal reply");
}

/// Make sure adapter presence is updated on init.
#[test]
fn queries_adapter_presence_on_init() {
    let f = Fixture::new(PlatformConfig::default());
    let observer = f.add_observer();
    f.init();
    assert_eq!(observer.manager_present_count.get(), 1);
    assert!(observer.manager_present.get());

    assert_eq!(f.client.get_adapters(), vec![0, 5]);
    assert!(f.client.get_adapter_present(0));
    assert!(f.client.get_adapter_present(5));
    assert!(!f.client.get_adapter_present(1));

    assert_eq!(observer.adapter_present_count.get(), 2);
    assert_eq!(observer.adapter_present.borrow().get(&0), Some(&true));
    assert_eq!(observer.adapter_present.borrow().get(&5), Some(&true));
}

/// Make sure adapter presence is plumbed through callbacks.
#[test]
fn verify_adapter_present() {
    let f = Fixture::new(PlatformConfig::default());
    let observer = f.add_observer();
    f.init();
    assert_eq!(observer.adapter_present_count.get(), 2);
    assert_eq!(observer.adapter_enabled_changed_count.get(), 2);
    assert_eq!(observer.adapter_present.borrow().get(&0), Some(&true));

    expect_error_response(&f.bus.send(manager::ON_HCI_DEVICE_CHANGED, &[]));

    expect_normal_response(&f.bus.send_hci_device(0, false));

    assert_eq!(f.client.get_adapters(), vec![5]);
    assert!(f.client.get_adapter_present(5));
    assert!(!f.client.get_adapter_present(0));
    assert!(!f.client.get_adapter_enabled(0));

    // 2 to start and 1 to remove "0".
    assert_eq!(observer.adapter_present_count.get(), 3);
    assert_eq!(observer.adapter_present.borrow().get(&0), Some(&false));

    // On present = false, the client may not be sent an additional enabled
    // = false. It is implied and the client must act accordingly.
    assert_eq!(observer.adapter_enabled_changed_count.get(), 2);
}

/// Make sure we query the enabled state when an adapter presents.
#[test]
fn verify_adapter_present_enabled() {
    let f = Fixture::new(PlatformConfig::default());
    let observer = f.add_observer();
    f.init();

    assert_eq!(f.bus.method_called(manager::GET_ADAPTER_ENABLED), 0);
    assert_eq!(observer.adapter_present_count.get(), 2);

    // A disabled adapter presents.
    expect_normal_response(&f.bus.send_hci_device(1, true));

    assert_eq!(f.bus.method_called(manager::GET_ADAPTER_ENABLED), 1);
    assert_eq!(observer.adapter_present_count.get(), 3);
    assert!(!f.client.get_adapter_enabled(1));

    // An enabled adapter presents.
    f.bus.state.borrow_mut().get_adapter_enabled_return = true;
    expect_normal_response(&f.bus.send_hci_device(2, true));

    assert_eq!(f.bus.method_called(manager::GET_ADAPTER_ENABLED), 2);
    assert_eq!(observer.adapter_present_count.get(), 4);
    assert!(f.client.get_adapter_enabled(2));

    // Presenting twice is a no-op.
    expect_normal_response(&f.bus.send_hci_device(2, true));

    assert_eq!(f.bus.method_called(manager::GET_ADAPTER_ENABLED), 2);
    assert_eq!(observer.adapter_present_count.get(), 4);
    assert!(f.client.get_adapter_enabled(2));
}

/// Make sure adapter powered is plumbed through callbacks.
#[test]
fn verify_adapter_enabled() {
    let f = Fixture::new(PlatformConfig::default());
    let observer = f.add_observer();
    f.init();

    // Pre-conditions.
    assert!(!f.client.get_adapter_enabled(0));
    assert!(f.client.get_adapter_enabled(5));
    assert_eq!(observer.adapter_enabled_changed_count.get(), 2);

    // Adapter 1 is not present at the beginning.
    assert!(!f.client.get_adapter_enabled(1));
    assert!(!f.client.get_adapter_present(1));

    expect_error_response(&f.bus.send(manager::ON_HCI_ENABLED_CHANGED, &[]));

    expect_normal_response(&f.bus.send_hci_enabled(0, true));

    assert!(f.client.get_adapter_enabled(0));
    assert_eq!(observer.adapter_enabled_changed_count.get(), 3);
    assert_eq!(observer.adapter_enabled.borrow().get(&0), Some(&true));

    // Enabled implies presence too.
    expect_normal_response(&f.bus.send_hci_enabled(1, true));
    assert!(f.client.get_adapter_present(1));
    assert!(f.client.get_adapter_enabled(1));

    assert_eq!(observer.adapter_enabled_changed_count.get(), 4);
    assert_eq!(observer.adapter_enabled.borrow().get(&1), Some(&true));
    // On enabled = true, present = true is implied. The platform should emit
    // both, but the client does not depend on it.
    assert_ne!(observer.adapter_present.borrow().get(&1), Some(&true));

    // 5 was unchanged.
    assert!(f.client.get_adapter_enabled(5));
    assert_eq!(observer.adapter_enabled.borrow().get(&5), Some(&true));
}

/// Make sure manager presence is correctly detected.
#[test]
fn handle_manager_presence() {
    let f = Fixture::new(PlatformConfig::default());
    let observer = f.add_observer();
    f.init();
    assert_eq!(observer.manager_present_count.get(), 1);

    // The client registered against the object manager.
    assert!(f.bus.is_interface_registered(MANAGER_INTERFACE));

    // By default, the manager is available.
    assert!(observer.manager_present.get());

    // Removing the object clears all present adapters.
    f.client.object_removed(MANAGER_OBJECT, MANAGER_INTERFACE);
    assert!(f.client.get_adapters().is_empty());
    assert!(!observer.manager_present.get());

    // Removing it again, while already unavailable, does nothing.
    f.client.object_removed(MANAGER_OBJECT, MANAGER_INTERFACE);
    assert!(f.client.get_adapters().is_empty());
    assert!(!observer.manager_present.get());

    f.bus.clear_method_called();
    // Adding the object refills the adapters and registers the callbacks.
    f.client.object_added(MANAGER_OBJECT, MANAGER_INTERFACE);
    assert!(f.bus.method_called(manager::GET_AVAILABLE_ADAPTERS) > 0);
    assert!(f.bus.method_called(manager::REGISTER_CALLBACK) > 0);
    assert!(observer.manager_present.get());

    // Adding an object that is already added does nothing.
    observer.manager_present_count.set(0);
    f.bus.clear_method_called();
    expect_normal_response(&f.bus.send_hci_device(1, true));
    assert!(f.bus.method_called(manager::GET_ADAPTER_ENABLED) > 0);
    assert!(f.client.get_adapter_present(1));
    f.client.object_added(MANAGER_OBJECT, MANAGER_INTERFACE);
    assert_eq!(observer.manager_present_count.get(), 0);
    assert!(f.client.get_adapter_present(1));
    assert_eq!(f.bus.method_called(manager::GET_AVAILABLE_ADAPTERS), 0);
    assert_eq!(f.bus.method_called(manager::REGISTER_CALLBACK), 0);
}

/// `SetFlossEnabledRetries`: compiled only for ChromeOS.
#[test]
fn set_floss_enabled_retries() {
    let platform = PlatformConfig {
        is_chromeos: true,
        ..PlatformConfig::default()
    };
    let f = Fixture::new(platform);
    let observer = f.add_observer();
    f.bus.state.borrow_mut().floss_enabled_target = false;
    f.init();

    // First confirm that it was set to false.
    assert_eq!(f.bus.method_called(manager::SET_FLOSS_ENABLED), 1);
    assert_eq!(f.bus.method_called(manager::GET_FLOSS_ENABLED), 1);
    assert!(observer.manager_present.get());

    f.bus.clear_method_called();

    // Retries up to 3 times across both Get and Set.
    {
        let mut state = f.bus.state.borrow_mut();
        state.fail_setfloss_count = 1;
        state.fail_getfloss_count = 1;
        state.floss_enabled_target = true;
    }
    let done = Rc::new(Cell::new(false));
    let done_flag = Rc::clone(&done);
    let quit: ResponseCallback<bool> = Box::new(move |_result: DBusResult<bool>| {
        done_flag.set(true);
    });
    f.client.set_floss_enabled(true, 3, 0, Some(quit));
    f.queue.run_until_idle();
    assert!(done.get());

    assert_eq!(f.bus.method_called(manager::SET_FLOSS_ENABLED), 2);
    assert_eq!(f.bus.method_called(manager::GET_FLOSS_ENABLED), 2);
}

#[test]
fn get_floss_api_version() {
    let version = floss_version::into_version(0x1234_abcd);

    let f = Fixture::new(PlatformConfig::default());
    let _observer = f.add_observer();
    f.init();

    f.bus.clear_method_called();
    f.client.do_get_floss_api_version();

    assert_eq!(f.bus.method_called(manager::GET_FLOSS_API_VERSION), 1);
    assert_eq!(f.client.get_floss_api_version(), version);
}

#[test]
fn new_floss_daemon_is_not_compatible() {
    // Given the Floss daemon's Floss API version is a newer one.
    let f = Fixture::new(PlatformConfig::default());
    f.bus.state.borrow_mut().floss_api_version = 0xffff_ffff;

    // When the client gets the Floss API version at init.
    let _observer = f.add_observer();
    f.init();

    // Then the Floss API exported by the daemon is not compatible.
    assert!(!f.client.is_compatible_floss_api());
}
