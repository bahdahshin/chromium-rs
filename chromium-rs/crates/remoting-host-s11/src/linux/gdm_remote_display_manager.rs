// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdm_remote_display_manager.h` and `.cc`.
//!
//! The C++ class is bound to one sequence. The Rust class is not `Send`, and
//! its state is shared with the D-Bus callbacks through `Rc` and `Weak`, so the
//! callbacks run only on the thread that owns the class.

use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use remoting_base_s1::from_here;
use remoting_base_s1::loggable::Loggable;
use remoting_host_s4::linux::gvariant_dict_builder::GVariantDictBuilder;
use remoting_host_s4::linux::gvariant_ref::{Boxed, GVariantRef, ObjectPath, ObjectPathCStr};
use remoting_host_s9::linux::gdbus_connection_ref::{
    CallOptions, GDBusConnectionRef, PropertySpec, SignalSubscription,
};

use crate::linux::dbus_specs::{
    CreateRemoteDisplay, CreateRemoteDisplayPreGnome50, GetManagedObjects, InterfacesAdded,
    InterfacesRemoved, ManagerVersion, PropertiesChanged, RemoteId, SessionId,
};
use crate::linux::gdm_dbus_constants::{
    GDM_BUS_NAME, GDM_DISPLAYS_PATH, GDM_MANAGER_PATH, GDM_REMOTE_DISPLAY_FACTORY_PATH,
};

/// The callback of [`GdmRemoteDisplayManager::init`] and
/// [`GdmRemoteDisplayManager::create_remote_display`].
pub type Callback = Box<dyn FnOnce(Result<(), Loggable>)>;

/// The state of a GDM remote display, from `org.gnome.DisplayManager.RemoteDisplay`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteDisplay {
    /// The remote ID provided when `create_remote_display()` is called.
    pub remote_id: ObjectPath,
    /// The current session ID. It is empty if no login session has been
    /// created for the remote display yet. Wait for
    /// `on_remote_display_changed()` in that case.
    pub session_id: String,
}

/// The remote displays, keyed by their `display_path`, which is a D-Bus object
/// path in `/org/gnome/DisplayManager/Displays`.
pub type RemoteDisplayMap = BTreeMap<ObjectPath, RemoteDisplay>;

/// Observes changes of the GDM remote displays.
pub trait Observer {
    /// Called when a new remote display has been created.
    fn on_remote_display_created(&mut self, _display_path: &ObjectPath, _display: &RemoteDisplay) {}

    /// Called when an existing remote display has been removed.
    fn on_remote_display_removed(&mut self, _display_path: &ObjectPath, _remote_id: &ObjectPath) {}

    /// Called when a remote display's session ID has changed, which usually
    /// happens when the user logs in from the GDM greeter session.
    fn on_remote_display_changed(&mut self, _display_path: &ObjectPath, _display: &RemoteDisplay) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitializationState {
    NotInitialized,
    Initializing,
    Initialized,
}

struct Inner {
    initialization_state: InitializationState,
    // `observer_` in C++. The `Rc` keeps the observer alive while this class
    // uses it.
    observer: Option<Rc<RefCell<dyn Observer>>>,
    connection: GDBusConnectionRef,
    version: String,
    remote_displays: RemoteDisplayMap,
    interfaces_added_subscription: Option<Box<SignalSubscription>>,
    interfaces_removed_subscription: Option<Box<SignalSubscription>>,
    remote_display_property_subscription: Option<Box<SignalSubscription>>,
}

/// Creates or observes GDM remote displays.
///
/// This class requires the current process to run as root.
pub struct GdmRemoteDisplayManager {
    inner: Rc<RefCell<Inner>>,
}

impl Default for GdmRemoteDisplayManager {
    fn default() -> Self {
        Self::new()
    }
}

impl GdmRemoteDisplayManager {
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                initialization_state: InitializationState::NotInitialized,
                observer: None,
                connection: GDBusConnectionRef::default(),
                version: String::new(),
                remote_displays: RemoteDisplayMap::new(),
                interfaces_added_subscription: None,
                interfaces_removed_subscription: None,
                remote_display_property_subscription: None,
            })),
        }
    }

    /// Initializes the manager, and calls `callback` once the initialization
    /// has succeeded or failed. All methods below this method must be called
    /// after `callback` has been called without an error.
    ///
    /// `observer` is kept alive by the manager. `connection` must be an
    /// initialized system bus connection.
    pub fn init(
        &mut self,
        connection: GDBusConnectionRef,
        observer: Rc<RefCell<dyn Observer>>,
        callback: Callback,
    ) {
        debug_assert_eq!(
            self.inner.borrow().initialization_state,
            InitializationState::NotInitialized
        );
        debug_assert!(connection.is_initialized());

        {
            let mut inner = self.inner.borrow_mut();
            inner.connection = connection.clone();
            inner.observer = Some(observer);
            inner.initialization_state = InitializationState::Initializing;
        }
        let weak = Rc::downgrade(&self.inner);
        if let Err(error) = subscribe_signals(&self.inner) {
            fail_init(&weak, callback, error);
            return;
        }

        // Get the GDM version first.
        let manager_path = match ObjectPathCStr::try_from(GDM_MANAGER_PATH) {
            Ok(path) => path,
            Err(error) => {
                fail_init(&weak, callback, error);
                return;
            }
        };
        connection.get_property_spec::<ManagerVersion, String>(
            Some(GDM_BUS_NAME),
            manager_path,
            Box::new(move |result| on_get_version_result(&weak, callback, result)),
            CallOptions::default(),
        );
    }

    /// Creates a new GDM remote display with the given `remote_id`. `remote_id`
    /// is only a unique identifier; no object is created at that path.
    ///
    /// Calls `callback` once the request has succeeded or failed. The success
    /// of the request does not mean that the remote display exists yet, which
    /// `Observer::on_remote_display_created()` reports.
    ///
    /// GDM creates several remote displays for the same `remote_id`. During
    /// session handover, a new remote display with the same `remote_id` and the
    /// login user's session ID is created, and the greeter's remote display
    /// stays active. The caller must terminate the greeter's remote display by
    /// terminating its login session through the systemd login API.
    pub fn create_remote_display(&mut self, remote_id: ObjectPath, callback: Callback) {
        debug_assert_eq!(
            self.inner.borrow().initialization_state,
            InitializationState::Initialized
        );

        let weak = Rc::downgrade(&self.inner);
        let connection = self.inner.borrow().connection.clone();
        let factory_path = match ObjectPathCStr::try_from(GDM_REMOTE_DISPLAY_FACTORY_PATH) {
            Ok(path) => path,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        let arguments = match remote_display_arguments(&remote_id) {
            Ok(arguments) => arguments,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        connection.call_method::<CreateRemoteDisplay, (GVariantRef,), ()>(
            Some(GDM_BUS_NAME),
            factory_path,
            &arguments,
            Box::new(move |result| {
                on_create_remote_display_result(weak, remote_id, callback, result);
            }),
            CallOptions::default(),
        );
    }

    /// Returns all GDM remote displays.
    pub fn remote_displays(&self) -> Ref<'_, RemoteDisplayMap> {
        Ref::map(self.inner.borrow(), |inner| &inner.remote_displays)
    }

    /// Returns the version of GDM. Must be called after this class is
    /// initialized.
    pub fn version(&self) -> String {
        debug_assert_eq!(
            self.inner.borrow().initialization_state,
            InitializationState::Initialized
        );
        self.inner.borrow().version.clone()
    }
}

/// The arguments of `CreateRemoteDisplay`: a dictionary with `remote-id`.
fn remote_display_arguments(remote_id: &ObjectPath) -> Result<(GVariantRef,), Loggable> {
    let mut builder = GVariantDictBuilder::new();
    builder.add("remote-id", remote_id)?;
    Ok((builder.build()?,))
}

/// Subscribes to the signals of the displays, as `SubscribeSignals()`.
fn subscribe_signals(inner: &Rc<RefCell<Inner>>) -> Result<(), Loggable> {
    let connection = inner.borrow().connection.clone();
    let displays_path = ObjectPathCStr::try_from(GDM_DISPLAYS_PATH)?;

    let weak = Rc::downgrade(inner);
    let added = connection.signal_subscribe_spec::<InterfacesAdded, (ObjectPath, GVariantRef)>(
        Some(GDM_BUS_NAME),
        Some(displays_path),
        Rc::new(move |args| {
            if let Some(inner) = weak.upgrade() {
                on_interfaces_added(&inner, args);
            }
        }),
    );

    let weak = Rc::downgrade(inner);
    let removed = connection.signal_subscribe_spec::<InterfacesRemoved, (ObjectPath, Vec<String>)>(
        Some(GDM_BUS_NAME),
        Some(displays_path),
        Rc::new(move |args| {
            if let Some(inner) = weak.upgrade() {
                on_interfaces_removed(&inner, args);
            }
        }),
    );

    let previous = {
        let mut state = inner.borrow_mut();
        state.interfaces_added_subscription.replace(added);
        state.interfaces_removed_subscription.replace(removed)
    };
    // Dropped after the borrow ends, since that can run code.
    drop(previous);
    Ok(())
}

/// Handles the result of `GetProperty(Version)`.
fn on_get_version_result(
    weak: &Weak<RefCell<Inner>>,
    init_callback: Callback,
    result: Result<String, Loggable>,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let version = match result {
        Ok(version) => version,
        Err(error) => {
            fail_init(weak, init_callback, error);
            return;
        }
    };
    let (connection, displays_path) = {
        let mut state = inner.borrow_mut();
        state.version = version;
        (
            state.connection.clone(),
            ObjectPathCStr::try_from(GDM_DISPLAYS_PATH),
        )
    };
    let displays_path = match displays_path {
        Ok(path) => path,
        Err(error) => {
            fail_init(weak, init_callback, error);
            return;
        }
    };

    // Get all the remote displays that were created before the initialization.
    let weak = weak.clone();
    connection.call_method::<GetManagedObjects, (), (GVariantRef,)>(
        Some(GDM_BUS_NAME),
        displays_path,
        &(),
        Box::new(move |result| on_get_all_remote_displays_result(&weak, init_callback, result)),
        CallOptions::default(),
    );
}

/// Ends the initialization with an error, and calls `init_callback`.
fn fail_init(weak: &Weak<RefCell<Inner>>, init_callback: Callback, error: Loggable) {
    if let Some(inner) = weak.upgrade() {
        inner.borrow_mut().initialization_state = InitializationState::NotInitialized;
    }
    init_callback(Err(error));
}

/// Handles the result of `GetManagedObjects`.
fn on_get_all_remote_displays_result(
    weak: &Weak<RefCell<Inner>>,
    init_callback: Callback,
    result: Result<(GVariantRef,), Loggable>,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let interfaces = match result {
        Ok((interfaces,)) => interfaces,
        Err(error) => {
            fail_init(weak, init_callback, error);
            return;
        }
    };

    inner.borrow_mut().initialization_state = InitializationState::Initialized;

    for entry in interfaces.children() {
        let (Some(display_path), Some(interfaces_and_properties)) = (entry.get(0), entry.get(1))
        else {
            fail_init(
                weak,
                init_callback,
                Loggable::new(from_here!(), "Malformed managed object entry".to_string()),
            );
            return;
        };
        let display_path = match display_path.into_value::<ObjectPath>() {
            Ok(path) => path,
            Err(error) => {
                fail_init(weak, init_callback, error);
                return;
            }
        };
        // Don't notify observers of the pre-existing remote displays.
        on_interfaces_added_internal(&inner, &display_path, &interfaces_and_properties, false);
    }

    init_callback(Ok(()));
}

/// Handles the result of `CreateRemoteDisplay`. If it failed, the pre-GNOME 50
/// method with a plain object path is tried.
fn on_create_remote_display_result(
    weak: Weak<RefCell<Inner>>,
    remote_id: ObjectPath,
    callback: Callback,
    result: Result<(), Loggable>,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let previous_error = match result {
        Ok(()) => {
            callback(Ok(()));
            return;
        }
        Err(error) => error,
    };

    // GNOME 50 changed the D-Bus interface of CreateRemoteDisplay to use a
    // properties dictionary. If the call failed, the system may be older than
    // GNOME 50, so fall back to the old interface.
    let connection = inner.borrow().connection.clone();
    let factory_path = match ObjectPathCStr::try_from(GDM_REMOTE_DISPLAY_FACTORY_PATH) {
        Ok(path) => path,
        Err(error) => {
            callback(Err(error));
            return;
        }
    };
    connection.call_method::<CreateRemoteDisplayPreGnome50, (ObjectPath,), ()>(
        Some(GDM_BUS_NAME),
        factory_path,
        &(remote_id,),
        Box::new(move |result| {
            // If the manager was destroyed, `callback` is dropped unrun.
            if weak.upgrade().is_none() {
                return;
            }
            match result {
                Ok(()) => callback(Ok(())),
                Err(error) => {
                    // If both fail, the first error is kept as context of the second.
                    let mut combined_error = error;
                    combined_error.add_context(from_here!(), previous_error.to_string());
                    callback(Err(combined_error));
                }
            }
        }),
        CallOptions::default(),
    );
}

/// Adds the display at `display_path`, and subscribes to its property changes.
fn on_interfaces_added_internal(
    inner: &Rc<RefCell<Inner>>,
    display_path: &ObjectPath,
    interfaces_and_properties: &GVariantRef,
    notify_observer: bool,
) {
    let Some(properties) = interfaces_and_properties.look_up(&RemoteId::INTERFACE_NAME.to_string())
    else {
        return;
    };

    let Some(remote_id_variant) = properties.look_up(&RemoteId::PROPERTY_NAME.to_string()) else {
        // The C++ logs an error here.
        return;
    };
    let remote_id = match remote_id_variant.into_value::<Boxed<ObjectPath>>() {
        Ok(boxed) => boxed.value,
        // The C++ logs an error here.
        Err(_) => return,
    };

    // A session ID that cannot be read is logged in C++, and stays empty.
    let session_id = match properties.look_up(&SessionId::PROPERTY_NAME.to_string()) {
        Some(variant) => match variant.into_value::<Boxed<String>>() {
            Ok(boxed) => boxed.value,
            Err(_) => String::new(),
        },
        None => String::new(),
    };

    let (display, observer, connection) = {
        let mut state = inner.borrow_mut();
        let display = state
            .remote_displays
            .entry(display_path.clone())
            .or_default();
        display.remote_id = remote_id;
        display.session_id = session_id;
        let snapshot = display.clone();
        (snapshot, state.observer.clone(), state.connection.clone())
    };
    if notify_observer {
        if let Some(observer) = observer {
            observer
                .borrow_mut()
                .on_remote_display_created(display_path, &display);
        }
    }

    // Subscribe to the property changes of this remote display. Like the C++,
    // this replaces the subscription of the previous display.
    let Ok(path) = ObjectPathCStr::try_from(display_path.value()) else {
        return;
    };
    let weak = Rc::downgrade(inner);
    let display_path_for_callback = display_path.clone();
    let subscription = connection
        .signal_subscribe_spec::<PropertiesChanged, (String, GVariantRef, Vec<String>)>(
            Some(GDM_BUS_NAME),
            Some(path),
            Rc::new(move |args| {
                if let Some(inner) = weak.upgrade() {
                    on_remote_display_property_changed(&inner, &display_path_for_callback, args);
                }
            }),
        );
    let previous = inner
        .borrow_mut()
        .remote_display_property_subscription
        .replace(subscription);
    drop(previous);
}

/// Handles `InterfacesAdded`, for a display that is new.
fn on_interfaces_added(inner: &Rc<RefCell<Inner>>, args: (ObjectPath, GVariantRef)) {
    let (display_path, interfaces_and_properties) = args;
    on_interfaces_added_internal(inner, &display_path, &interfaces_and_properties, true);
}

/// Handles `InterfacesRemoved`.
fn on_interfaces_removed(inner: &Rc<RefCell<Inner>>, args: (ObjectPath, Vec<String>)) {
    let (object_path, _interfaces) = args;
    let (removed, observer) = {
        let mut state = inner.borrow_mut();
        (
            state.remote_displays.remove(&object_path),
            state.observer.clone(),
        )
    };
    if let Some(display) = removed {
        if let Some(observer) = observer {
            observer
                .borrow_mut()
                .on_remote_display_removed(&object_path, &display.remote_id);
        }
    }
}

/// Handles `PropertiesChanged` of a display.
fn on_remote_display_property_changed(
    inner: &Rc<RefCell<Inner>>,
    display_path: &ObjectPath,
    args: (String, GVariantRef, Vec<String>),
) {
    let (interface_name, changed_properties, invalidated_properties) = args;
    if interface_name != SessionId::INTERFACE_NAME {
        return;
    }

    if !inner.borrow().remote_displays.contains_key(display_path) {
        // The C++ logs an error here.
        return;
    }

    let observer = inner.borrow().observer.clone();
    let changed =
        if let Some(variant) = changed_properties.look_up(&SessionId::PROPERTY_NAME.to_string()) {
            let session_id = match variant.into_value::<Boxed<String>>() {
                Ok(boxed) => boxed.value,
                // The C++ logs an error here, and does not notify the observer.
                Err(_) => return,
            };
            set_session_id(inner, display_path, session_id)
        } else if invalidated_properties
            .iter()
            .any(|name| name == SessionId::PROPERTY_NAME)
        {
            // The display is no longer associated with a login session.
            set_session_id(inner, display_path, String::new())
        } else {
            None
        };

    if let (Some(display), Some(observer)) = (changed, observer) {
        observer
            .borrow_mut()
            .on_remote_display_changed(display_path, &display);
    }
}

/// Sets the session ID of the display at `display_path`, and returns a copy of
/// the display if it exists.
fn set_session_id(
    inner: &Rc<RefCell<Inner>>,
    display_path: &ObjectPath,
    session_id: String,
) -> Option<RemoteDisplay> {
    let mut state = inner.borrow_mut();
    let display = state.remote_displays.get_mut(display_path)?;
    display.session_id = session_id;
    Some(display.clone())
}
