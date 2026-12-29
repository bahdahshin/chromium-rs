// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `BluetoothAdapterFactory`, ported from `device/bluetooth/bluetooth_adapter_factory.{h,cc}`.
//!
//! The C++ factory is a process-wide singleton, `Get()`. [`BluetoothAdapterFactory::get`]
//! is its port: one factory for each platform and each thread, kept in a
//! thread-local. The state that C++ keeps in statics is in the factory. Each
//! callback that C++ passes to `Initialize()` reaches the factory through a weak
//! pointer, so a factory that is dropped before its adapter is ready does not
//! crash. [`BluetoothAdapterFactory::new`] makes a separate factory, for tests.
//!
//! The methods take `&self`, because a callback may call the factory again while
//! the factory runs its own callbacks. The state is shared by all clones.
//!
//! The Windows classic adapter is not ported (`bluetooth_adapter_win.h`). On
//! the Linux and ChromeOS side, `get_classic_adapter` is `get_adapter`, as in C++.
//! The macOS permission check is not ported. Its result is always
//! [`PermissionStatus::Allowed`], as on Linux and ChromeOS.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::adapter::{BluetoothAdapter, SharedAdapter, WeakAdapter};
use crate::platform::{PermissionStatus, Platform};

/// `kBluetoothSupportedByPlatform` on Linux and ChromeOS. The C++ value is
/// false only in builds with `NO_PLATFORM_BLUETOOTH`, which this crate does
/// not have.
pub const BLUETOOTH_SUPPORTED_BY_PLATFORM: bool = true;

/// `BluetoothAdapterFactory::AdapterCallback`: receives the adapter once it is
/// initialized.
pub type AdapterCallback<P> = Box<dyn FnOnce(SharedAdapter<P>)>;

/// `BluetoothAdapterFactory::GlobalOverrideValues`: values that tests set for
/// the factory, such as whether Low Energy is supported.
#[derive(Debug, Default)]
pub struct GlobalOverrideValues {
    le_supported: bool,
}

impl GlobalOverrideValues {
    /// `SetLESupported()`.
    pub fn set_le_supported(&mut self, supported: bool) {
        self.le_supported = supported;
    }

    /// `GetLESupported()`.
    pub fn get_le_supported(&self) -> bool {
        self.le_supported
    }

    /// `GetWeakPtr()`. The values are shared through an `Rc`, as returned by
    /// [`BluetoothAdapterFactory::init_global_override_values`], so the weak
    /// pointer is made from that handle.
    pub fn get_weak_ptr(this: &Rc<RefCell<Self>>) -> Weak<RefCell<Self>> {
        Rc::downgrade(this)
    }
}

/// The state that C++ keeps in the factory object.
struct FactoryState<P: Platform> {
    /// `override_values_`.
    override_values: Weak<RefCell<GlobalOverrideValues>>,
    /// `adapter_under_initialization_`: held until the adapter is initialized.
    adapter_under_initialization: Option<SharedAdapter<P>>,
    /// `adapter_callbacks_`: waiting for the adapter to be initialized.
    adapter_callbacks: Vec<AdapterCallback<P>>,
    /// `adapter_`: the adapter that the factory hands out, as a weak pointer.
    adapter: WeakAdapter<P>,
}

thread_local! {
    /// The factory of each platform on this thread, as `Get()` keeps one.
    static SHARED_FACTORIES: RefCell<HashMap<TypeId, Box<dyn Any>>> =
        RefCell::new(HashMap::new());
}

/// `BluetoothAdapterFactory`. A handle: clones share the same state.
pub struct BluetoothAdapterFactory<P: Platform> {
    state: Rc<RefCell<FactoryState<P>>>,
}

impl<P: Platform> Clone for BluetoothAdapterFactory<P> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }
}

impl<P: Platform + 'static> Default for BluetoothAdapterFactory<P> {
    fn default() -> Self {
        Self::new()
    }
}

impl<P: Platform + 'static> BluetoothAdapterFactory<P> {
    /// Creates a factory with no adapter, separate from every other factory.
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(FactoryState {
                override_values: Weak::new(),
                adapter_under_initialization: None,
                adapter_callbacks: Vec::new(),
                adapter: Weak::new(),
            })),
        }
    }

    /// `BluetoothAdapterFactory::Get()`: the factory of this thread for platform
    /// `P`. It is created the first time it is asked for. A thread has one
    /// factory for each platform, so all callers on a thread share its adapter.
    pub fn get() -> Self {
        SHARED_FACTORIES.with(|factories| {
            let mut factories = factories.borrow_mut();
            let existing = factories
                .get(&TypeId::of::<P>())
                .and_then(|factory| factory.downcast_ref::<Self>())
                .cloned();
            if let Some(factory) = existing {
                return factory;
            }
            let factory = Self::new();
            factories.insert(TypeId::of::<P>(), Box::new(factory.clone()));
            factory
        })
    }

    /// `IsBluetoothSupported()`. An adapter that was set for testing makes
    /// Bluetooth supported, on any platform.
    pub fn is_bluetooth_supported(&self) -> bool {
        if self.state.borrow().adapter.upgrade().is_some() {
            return true;
        }
        BLUETOOTH_SUPPORTED_BY_PLATFORM
    }

    /// `GetOsPermissionStatus()`. Only macOS asks the OS, and this port is not
    /// for macOS, so the status is always allowed.
    pub fn get_os_permission_status() -> PermissionStatus {
        PermissionStatus::Allowed
    }

    /// `IsLowEnergySupported()`. The override values win when they are set.
    pub fn is_low_energy_supported(&self) -> bool {
        let overrides = self.state.borrow().override_values.upgrade();
        match overrides {
            Some(values) => values.borrow().get_le_supported(),
            None => BLUETOOTH_SUPPORTED_BY_PLATFORM,
        }
    }

    /// `GetAdapter()`. Runs `callback` with the adapter once it is initialized.
    /// `create_adapter` is `BluetoothAdapter::CreateAdapter()`, which the
    /// platform supplies. It is called only when no adapter exists.
    ///
    /// # Panics
    ///
    /// Panics when Bluetooth is not supported, as the C++ `DCHECK` does in a
    /// debug build.
    pub fn get_adapter(
        &self,
        create_adapter: impl FnOnce() -> SharedAdapter<P>,
        callback: AdapterCallback<P>,
    ) {
        debug_assert!(
            self.is_bluetooth_supported(),
            "GetAdapter() needs Bluetooth support"
        );
        let existing = self.state.borrow().adapter.upgrade();
        let Some(adapter) = existing else {
            self.state.borrow_mut().adapter_callbacks.push(callback);
            let new_adapter = create_adapter();
            {
                let mut state = self.state.borrow_mut();
                state.adapter = BluetoothAdapter::get_weak_ptr(&new_adapter);
                state.adapter_under_initialization = Some(new_adapter.clone());
            }
            Self::initialize_adapter(&self.state, &new_adapter);
            return;
        };
        if !adapter.borrow().is_initialized() {
            self.state.borrow_mut().adapter_callbacks.push(callback);
            return;
        }
        callback(adapter);
    }

    /// `GetClassicAdapter()`. Only Windows has a separate classic adapter, so
    /// this is [`BluetoothAdapterFactory::get_adapter`].
    pub fn get_classic_adapter(
        &self,
        create_adapter: impl FnOnce() -> SharedAdapter<P>,
        callback: AdapterCallback<P>,
    ) {
        self.get_adapter(create_adapter, callback);
    }

    /// `BluetoothAdapterFactory::Shutdown()`, for Linux and ChromeOS.
    pub fn shutdown(&self) {
        let adapter = self.state.borrow().adapter.upgrade();
        if let Some(adapter) = adapter {
            adapter.borrow_mut().shutdown();
        }
    }

    /// `SetAdapterForTesting()`. Makes `adapter` the adapter that the factory
    /// hands out. If it is not initialized yet, the factory initializes it.
    pub fn set_adapter_for_testing(&self, adapter: SharedAdapter<P>) {
        self.state.borrow_mut().adapter = BluetoothAdapter::get_weak_ptr_for_testing(&adapter);
        let initialized = adapter.borrow().is_initialized();
        if !initialized {
            self.state.borrow_mut().adapter_under_initialization = Some(adapter.clone());
            Self::initialize_adapter(&self.state, &adapter);
        }
    }

    /// `HasSharedInstanceForTesting()`.
    pub fn has_shared_instance_for_testing(&self) -> bool {
        self.state.borrow().adapter.upgrade().is_some()
    }

    /// `InitGlobalOverrideValues()`. The returned values are owned by the
    /// caller. The factory keeps a weak pointer to them.
    pub fn init_global_override_values(&self) -> Rc<RefCell<GlobalOverrideValues>> {
        let values = Rc::new(RefCell::new(GlobalOverrideValues::default()));
        self.state.borrow_mut().override_values = GlobalOverrideValues::get_weak_ptr(&values);
        values
    }

    /// Calls `Initialize()` on `adapter`, and runs the waiting callbacks when the
    /// adapter is ready. An adapter that is already initialized is ready at once,
    /// and then no borrow of the adapter is held while the callbacks run. A
    /// platform that calls back inside `initialize()` does so while the adapter
    /// is borrowed, so the callbacks must not borrow the adapter then. The
    /// factory's own state is never borrowed while a callback runs, so a callback
    /// may call the factory again.
    fn initialize_adapter(state: &Rc<RefCell<FactoryState<P>>>, adapter: &SharedAdapter<P>) {
        let weak_state = Rc::downgrade(state);
        let already_initialized = adapter.borrow().is_initialized();
        if already_initialized {
            Self::adapter_initialized(&weak_state);
            return;
        }
        adapter
            .borrow_mut()
            .initialize(Box::new(move || Self::adapter_initialized(&weak_state)));
    }

    /// `AdapterInitialized()`: hands the adapter to the callbacks that waited for
    /// it. The state is taken out first, so a callback may start a new request.
    fn adapter_initialized(weak_state: &Weak<RefCell<FactoryState<P>>>) {
        let Some(state) = weak_state.upgrade() else {
            return;
        };
        let (adapter, callbacks) = {
            let mut state = state.borrow_mut();
            (
                state.adapter_under_initialization.take(),
                std::mem::take(&mut state.adapter_callbacks),
            )
        };
        // C++ DCHECKs that an adapter is under initialization here. The
        // invariant holds for the usual sequences, since the factory keeps the
        // adapter until it is initialized. Should it fail, the adapter the
        // factory still points at is used, as C++ would use its weak pointer.
        debug_assert!(
            adapter.is_some(),
            "an adapter is under initialization when it is initialized"
        );
        let adapter = adapter.or_else(|| state.borrow().adapter.upgrade());
        let Some(adapter) = adapter else {
            // No adapter is left to hand out, so the callbacks wait for the next
            // initialization, rather than being dropped.
            let mut state = state.borrow_mut();
            let later = std::mem::replace(&mut state.adapter_callbacks, callbacks);
            state.adapter_callbacks.extend(later);
            return;
        };
        for callback in callbacks {
            callback(adapter.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Clock, TestClock};

    use super::*;
    use crate::adapter::{BluetoothAdapter, SharedAdapter};
    use crate::testing::{FakePlatform, ModelPlatform};

    use crate::testing::PendingInitialize as Pending;
    type Received = Rc<RefCell<Vec<SharedAdapter<FakePlatform>>>>;

    /// An adapter over the fake platform, shared as the factory needs it. The
    /// platform is not initialized when `not_initialized` is set, and its
    /// initialization callbacks are returned as `pending`.
    fn shared_adapter(not_initialized: bool) -> (SharedAdapter<FakePlatform>, Pending) {
        let platform = FakePlatform {
            present: true,
            set_powered_accepts: true,
            not_initialized,
            ..FakePlatform::default()
        };
        let pending = platform.pending_initialize.clone();
        let adapter = BluetoothAdapter::new(
            platform,
            Rc::new(TestClock::default()) as Rc<dyn Clock>,
            TaskQueue::default(),
        );
        (Rc::new(RefCell::new(adapter)), pending)
    }

    /// Runs the first initialization callback that the platform holds. Returns
    /// false when there is none.
    fn finish_initialize(pending: &Pending) -> bool {
        let next = pending.borrow_mut().pop();
        match next {
            Some(callback) => {
                callback();
                true
            }
            None => false,
        }
    }

    /// A callback that records the adapter it gets.
    fn recorder(received: &Received) -> AdapterCallback<FakePlatform> {
        let received = received.clone();
        Box::new(move |adapter| received.borrow_mut().push(adapter))
    }

    #[test]
    fn get_adapter_creates_one_adapter_and_waits_for_initialize() {
        // GetAdapter() creates the adapter once. Callbacks wait until it is
        // initialized, and then all run with the same adapter.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, pending) = shared_adapter(true);
        let created = Rc::new(Cell::new(0));
        let received: Received = Rc::default();

        let c = created.clone();
        let s = shared.clone();
        factory.get_adapter(
            move || {
                c.set(c.get() + 1);
                s
            },
            recorder(&received),
        );
        assert_eq!(created.get(), 1);
        assert!(received.borrow().is_empty());
        assert!(factory.has_shared_instance_for_testing());

        factory.get_adapter(
            || -> SharedAdapter<FakePlatform> { panic!("the adapter is created once") },
            recorder(&received),
        );
        assert!(received.borrow().is_empty());

        // The platform becomes initialized before it calls back.
        shared.borrow_mut().platform_mut().not_initialized = false;
        assert!(finish_initialize(&pending));
        assert_eq!(received.borrow().len(), 2);
        assert!(Rc::ptr_eq(&received.borrow()[0], &shared));
        assert!(Rc::ptr_eq(&received.borrow()[1], &shared));

        // The adapter is ready, so a later request runs its callback at once.
        factory.get_adapter(
            || -> SharedAdapter<FakePlatform> { panic!("the adapter is created once") },
            recorder(&received),
        );
        assert_eq!(received.borrow().len(), 3);
        assert!(!finish_initialize(&pending));
    }

    #[test]
    fn get_adapter_with_an_initialized_adapter_runs_the_callback_at_once() {
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, _pending) = shared_adapter(false);
        let received: Received = Rc::default();
        let s = shared.clone();
        factory.get_adapter(move || s, recorder(&received));
        assert_eq!(received.borrow().len(), 1);
        assert!(Rc::ptr_eq(&received.borrow()[0], &shared));
    }

    #[test]
    fn get_classic_adapter_is_get_adapter_off_windows() {
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, _pending) = shared_adapter(false);
        let received: Received = Rc::default();
        let s = shared.clone();
        factory.get_classic_adapter(move || s, recorder(&received));
        assert_eq!(received.borrow().len(), 1);
        assert!(Rc::ptr_eq(&received.borrow()[0], &shared));
    }

    #[test]
    fn bluetooth_is_supported_and_all_permissions_are_allowed() {
        // Linux and ChromeOS support Bluetooth, and need no OS permission.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        assert!(factory.is_bluetooth_supported());
        assert_eq!(
            BluetoothAdapterFactory::<FakePlatform>::get_os_permission_status(),
            PermissionStatus::Allowed
        );
        assert!(!factory.has_shared_instance_for_testing());
    }

    #[test]
    fn low_energy_support_follows_the_override_values() {
        // With no override values the platform decides. Once they exist, their
        // default is false, which is `le_supported_ = false` in C++. Dropping them
        // gives the platform value back.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        assert!(factory.is_low_energy_supported());

        let values = factory.init_global_override_values();
        assert!(!factory.is_low_energy_supported());

        values.borrow_mut().set_le_supported(true);
        assert!(factory.is_low_energy_supported());

        values.borrow_mut().set_le_supported(false);
        drop(values);
        assert!(factory.is_low_energy_supported());
    }

    #[test]
    fn set_adapter_for_testing_hands_out_an_initialized_adapter() {
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, _pending) = shared_adapter(false);
        factory.set_adapter_for_testing(shared.clone());
        assert!(factory.has_shared_instance_for_testing());
        assert!(factory.is_bluetooth_supported());

        let received: Received = Rc::default();
        factory.get_adapter(
            || -> SharedAdapter<FakePlatform> { panic!("the test adapter is used") },
            recorder(&received),
        );
        assert_eq!(received.borrow().len(), 1);

        // The factory holds only a weak pointer, so it forgets the adapter when
        // the last strong pointer goes.
        received.borrow_mut().clear();
        drop(shared);
        assert!(!factory.has_shared_instance_for_testing());
    }

    #[test]
    fn set_adapter_for_testing_initializes_the_adapter_first() {
        // An adapter that is not initialized is initialized by the factory, and
        // the requests wait for it.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, pending) = shared_adapter(true);
        factory.set_adapter_for_testing(shared.clone());
        assert_eq!(pending.borrow().len(), 1);

        let received: Received = Rc::default();
        factory.get_adapter(
            || -> SharedAdapter<FakePlatform> { panic!("the test adapter is used") },
            recorder(&received),
        );
        assert!(received.borrow().is_empty());

        shared.borrow_mut().platform_mut().not_initialized = false;
        assert!(finish_initialize(&pending));
        assert_eq!(received.borrow().len(), 1);
        assert!(Rc::ptr_eq(&received.borrow()[0], &shared));
    }

    #[test]
    fn a_factory_dropped_before_initialization_runs_no_callback() {
        // The initialization callback holds only a weak pointer to the factory,
        // so it does nothing once the factory is gone.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, pending) = shared_adapter(true);
        let received: Received = Rc::default();
        let s = shared.clone();
        factory.get_adapter(move || s, recorder(&received));
        drop(factory);

        assert!(finish_initialize(&pending));
        assert!(received.borrow().is_empty());
    }

    #[test]
    fn get_returns_the_factory_of_this_thread() {
        // Get() gives the same factory to every caller on a thread: a clone of
        // the handle shares the adapter that was set.
        let (shared, _pending) = shared_adapter(false);
        BluetoothAdapterFactory::<FakePlatform>::get().set_adapter_for_testing(shared.clone());
        assert!(BluetoothAdapterFactory::<FakePlatform>::get().has_shared_instance_for_testing());
        assert!(!BluetoothAdapterFactory::<ModelPlatform>::get().has_shared_instance_for_testing());

        // Each thread has its own factory, so another thread starts with none.
        let other_thread = std::thread::spawn(|| {
            BluetoothAdapterFactory::<FakePlatform>::get().has_shared_instance_for_testing()
        });
        assert_eq!(other_thread.join().ok(), Some(false));

        drop(shared);
        assert!(!BluetoothAdapterFactory::<FakePlatform>::get().has_shared_instance_for_testing());
    }

    #[test]
    fn callbacks_may_call_the_factory_again() {
        // A callback that waits for the adapter may ask the factory for the
        // adapter again. The factory state is not borrowed while the callbacks
        // run, so this does not panic.
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        let (shared, pending) = shared_adapter(true);
        let again = Rc::new(RefCell::new(Vec::new()));
        let inner = factory.clone();
        let again_in_callback = again.clone();
        let s = shared.clone();
        factory.get_adapter(
            move || s,
            Box::new(move |_adapter: SharedAdapter<FakePlatform>| {
                let received: Received = Rc::default();
                inner.get_adapter(
                    || -> SharedAdapter<FakePlatform> { panic!("the adapter is reused") },
                    recorder(&received),
                );
                again_in_callback.borrow_mut().push(received.borrow().len());
            }),
        );

        shared.borrow_mut().platform_mut().not_initialized = false;
        assert!(finish_initialize(&pending));
        assert_eq!(*again.borrow(), vec![1]);
    }

    #[test]
    fn shutdown_without_an_adapter_does_nothing() {
        let factory = BluetoothAdapterFactory::<FakePlatform>::new();
        factory.shutdown();
        assert!(!factory.has_shared_instance_for_testing());
    }
}
