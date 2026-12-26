// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/object_manager.h` and `dbus/object_manager.cc`.
//!
//! An [`ObjectManager`] follows the objects of one service, which implement
//! the `org.freedesktop.DBus.ObjectManager` interface. It creates the
//! property sets of the interfaces that a client registered, through the
//! [`Interface`] trait.
//!
//! The object manager holds the interfaces weakly, as the C++ code holds raw
//! pointers that the implementation unregisters before it is destroyed.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use dbus_s1::error::Error;
use dbus_s1::libdbus::{LibDbus, DBUS_MESSAGE_TYPE_SIGNAL};
use dbus_s1::message::{Message, MessageReader, MethodCall, Response, Signal};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::bus::{Bus, GetServiceOwnerOption};
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::{
    FilterKey, HandlerResult, ObjectManager as TransportObjectManager, Transport,
};

use crate::property::{PropertySetHolder, PROPERTIES_CHANGED, PROPERTIES_INTERFACE};

/// The D-Bus interface of the object manager, `kObjectManagerInterface`.
pub const OBJECT_MANAGER_INTERFACE: &str = "org.freedesktop.DBus.ObjectManager";
/// The method `GetManagedObjects`, `kObjectManagerGetManagedObjects`.
pub const OBJECT_MANAGER_GET_MANAGED_OBJECTS: &str = "GetManagedObjects";
/// The signal `InterfacesAdded`, `kObjectManagerInterfacesAdded`.
pub const OBJECT_MANAGER_INTERFACES_ADDED: &str = "InterfacesAdded";
/// The signal `InterfacesRemoved`, `kObjectManagerInterfacesRemoved`.
pub const OBJECT_MANAGER_INTERFACES_REMOVED: &str = "InterfacesRemoved";

/// The filter function of the bus, which is called for each message.
type MessageFilter<T> = Rc<dyn Fn(&<T as LibDbus>::Message) -> HandlerResult>;

/// The first part of the filter key of an object manager. The second part is
/// the address of the object manager.
const FILTER_OBJECT_MANAGER: usize = 3;

/// A client class that has its remote objects managed by an
/// [`ObjectManager`], `ObjectManager::Interface`.
pub trait Interface<T: Transport> {
    /// Creates the property set of the object `object_path` for the interface
    /// `interface_name`, which is reached through `object_proxy`. The object
    /// manager connects the signals and sets the values, so the client only
    /// makes the property set.
    fn create_properties(
        &self,
        object_proxy: Rc<ObjectProxy<T>>,
        object_path: &ObjectPath,
        interface_name: &str,
    ) -> Rc<dyn PropertySetHolder<T>>;

    /// Called when the object `object_path` gets the interface `interface_name`.
    fn object_added(&self, _object_path: &ObjectPath, _interface_name: &str) {}

    /// Called before the properties of the interface `interface_name` of the
    /// object `object_path` are removed. The properties can still be read
    /// through the object manager.
    fn object_removed(&self, _object_path: &ObjectPath, _interface_name: &str) {}
}

/// One managed object: its object proxy and the property sets of its
/// interfaces. `ObjectManager::Object` in C++.
struct Object<T: Transport> {
    object_proxy: Rc<ObjectProxy<T>>,
    properties_map: BTreeMap<String, Rc<dyn PropertySetHolder<T>>>,
}

impl<T: Transport> Object<T> {
    fn new(object_proxy: Rc<ObjectProxy<T>>) -> Self {
        Self {
            object_proxy,
            properties_map: BTreeMap::new(),
        }
    }
}

/// Keeps the objects of a remote service up to date, and their properties.
/// Held in an `Rc`, which [`ObjectManager::create`] returns.
pub struct ObjectManager<T: Transport> {
    self_weak: Weak<Self>,
    // Valid from the constructor until `clean_up()`. The bus is held weakly,
    // since the bus holds the object manager.
    bus: RefCell<Option<Weak<Bus<T>>>>,
    service_name: String,
    service_name_owner: RefCell<String>,
    match_rule: RefCell<String>,
    object_proxy: Rc<ObjectProxy<T>>,
    setup_success: Cell<bool>,
    cleanup_called: Cell<bool>,
    // Maps the name of an interface to the client that makes its properties.
    interface_map: RefCell<BTreeMap<String, Weak<dyn Interface<T>>>>,
    // Maps the object path to the managed object.
    object_map: RefCell<BTreeMap<ObjectPath, Object<T>>>,
}

impl<T: Transport> ObjectManager<T> {
    /// Makes an object manager for the object `object_path` of `service_name`,
    /// and starts setting it up on the D-Bus task runner. Clients get it from
    /// the bus, which keeps one for each service and path.
    pub fn create(bus: &Rc<Bus<T>>, service_name: &str, object_path: &ObjectPath) -> Rc<Self> {
        let object_manager = Rc::new_cyclic(|weak| Self::new(weak, bus, service_name, object_path));

        let weak = Rc::downgrade(&object_manager);
        object_manager
            .object_proxy
            .set_name_owner_changed_callback(Rc::new(move |old_owner: &str, new_owner: &str| {
                if let Some(this) = weak.upgrade() {
                    this.name_owner_changed(old_owner, new_owner);
                }
            }));

        // Set up a match rule and a filter function for the PropertiesChanged
        // signals of the service. This is done before the managed objects are
        // requested, so that no change is missed.
        if let Some(dbus_task_runner) = bus.get_dbus_task_runner() {
            let setup_manager = object_manager.clone();
            let origin_task_runner = bus.get_origin_task_runner();
            let _ = dbus_task_runner.post(move || {
                let success = setup_manager.setup_match_rule_and_filter();
                if let Some(origin_task_runner) = origin_task_runner {
                    let _ = origin_task_runner.post(move || {
                        setup_manager.on_setup_match_rule_and_filter_complete(success)
                    });
                }
            });
        }
        object_manager
    }

    fn new(
        self_weak: &Weak<Self>,
        bus: &Rc<Bus<T>>,
        service_name: &str,
        object_path: &ObjectPath,
    ) -> Self {
        Self {
            self_weak: self_weak.clone(),
            bus: RefCell::new(Some(Rc::downgrade(bus))),
            service_name: service_name.to_string(),
            service_name_owner: RefCell::new(String::new()),
            match_rule: RefCell::new(String::new()),
            object_proxy: bus.get_object_proxy(service_name, object_path),
            setup_success: Cell::new(false),
            cleanup_called: Cell::new(false),
            interface_map: RefCell::new(BTreeMap::new()),
            object_map: RefCell::new(BTreeMap::new()),
        }
    }

    /// Registers `interface` for the D-Bus interface `interface_name`. Its
    /// `create_properties()` makes the property sets of the interface.
    pub fn register_interface(&self, interface_name: &str, interface: Weak<dyn Interface<T>>) {
        self.interface_map
            .borrow_mut()
            .insert(interface_name.to_string(), interface);
    }

    /// Removes the client of the D-Bus interface `interface_name`. Its objects
    /// and properties are ignored from then on.
    pub fn unregister_interface(&self, interface_name: &str) {
        self.interface_map.borrow_mut().remove(interface_name);
    }

    /// Returns true if an interface is registered under `interface_name`.
    pub fn is_interface_registered_for_testing(&self, interface_name: &str) -> bool {
        self.interface_map.borrow().contains_key(interface_name)
    }

    /// Returns the paths of the known objects, in no particular order.
    pub fn get_objects(&self) -> Vec<ObjectPath> {
        self.object_map.borrow().keys().cloned().collect()
    }

    /// Returns the paths of the known objects that have the interface
    /// `interface_name`, in no particular order.
    pub fn get_objects_with_interface(&self, interface_name: &str) -> Vec<ObjectPath> {
        self.object_map
            .borrow()
            .iter()
            .filter(|(_, object)| object.properties_map.contains_key(interface_name))
            .map(|(object_path, _)| object_path.clone())
            .collect()
    }

    /// Returns the object proxy of a known object, or None if the object is
    /// not known. Unlike the bus, this does not make a new one.
    pub fn get_object_proxy(&self, object_path: &ObjectPath) -> Option<Rc<ObjectProxy<T>>> {
        self.object_map
            .borrow()
            .get(object_path)
            .map(|object| object.object_proxy.clone())
    }

    /// Returns the property set of the interface `interface_name` of a known
    /// object, or None if there is none. Use [`PropertySetHolder::as_any`] to get
    /// the client's own type back.
    pub fn get_properties(
        &self,
        object_path: &ObjectPath,
        interface_name: &str,
    ) -> Option<Rc<dyn PropertySetHolder<T>>> {
        self.object_map
            .borrow()
            .get(object_path)?
            .properties_map
            .get(interface_name)
            .cloned()
    }

    /// Requests the managed objects from the service. This is done for the
    /// first time by the object manager itself.
    pub fn get_managed_objects(&self) {
        let mut method_call =
            MethodCall::<T>::new(OBJECT_MANAGER_INTERFACE, OBJECT_MANAGER_GET_MANAGED_OBJECTS);
        let weak = self.self_weak.clone();
        self.object_proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_managed_objects(response);
                }
            }),
        );
    }

    /// Removes the match rule and the filter function. The bus does this when
    /// it shuts down, so clients do not need to. It must be called on the
    /// D-Bus task runner.
    pub fn clean_up(&self) {
        debug_assert!(!self.cleanup_called.get());
        self.cleanup_called.set(true);

        if !self.setup_success.get() {
            return;
        }
        if let Some(bus) = self.bus() {
            bus.remove_filter_function(self.filter_key());
            let mut error = Error::default();
            bus.remove_match(&self.match_rule.borrow(), &mut error);
        }
        self.match_rule.borrow_mut().clear();
        // After this, the bus does not own the object manager any more.
        *self.bus.borrow_mut() = None;
    }

    fn bus(&self) -> Option<Rc<Bus<T>>> {
        self.bus.borrow().as_ref().and_then(Weak::upgrade)
    }

    fn filter_key(&self) -> FilterKey {
        (FILTER_OBJECT_MANAGER, self as *const Self as usize)
    }

    /// Adds the match rule and the filter function. Returns false if that
    /// failed. Called on the D-Bus task runner.
    fn setup_match_rule_and_filter(&self) -> bool {
        debug_assert!(!self.setup_success.get());
        if self.cleanup_called.get() {
            return false;
        }
        let Some(bus) = self.bus() else {
            return false;
        };
        if !bus.connect() || !bus.set_up_async_operations() {
            return false;
        }

        // Get the owner of the service if no NameOwnerChanged signal came yet.
        if self.service_name_owner.borrow().is_empty() {
            let owner = bus.get_service_owner_and_block(
                &self.service_name,
                GetServiceOwnerOption::SuppressErrors,
            );
            *self.service_name_owner.borrow_mut() = owner;
        }

        let match_rule = format!(
            "type='signal', sender='{}', interface='{}', member='{}'",
            self.service_name, PROPERTIES_INTERFACE, PROPERTIES_CHANGED
        );
        bus.add_filter_function(self.filter_key(), self.filter());

        let mut error = Error::default();
        bus.add_match(&match_rule, &mut error);
        if error.is_valid() {
            bus.remove_filter_function(self.filter_key());
            return false;
        }

        *self.match_rule.borrow_mut() = match_rule;
        self.setup_success.set(true);
        true
    }

    /// The filter function that the bus calls for each message. It holds the
    /// object manager weakly.
    fn filter(&self) -> MessageFilter<T> {
        let weak = self.self_weak.clone();
        Rc::new(move |raw_message: &T::Message| Self::handle_message_thunk(&weak, raw_message))
    }

    fn handle_message_thunk(weak: &Weak<Self>, raw_message: &T::Message) -> HandlerResult {
        match weak.upgrade() {
            Some(this) => this.handle_message(raw_message),
            None => HandlerResult::NotYetHandled,
        }
    }

    /// Handles a message from the bus. Only `PropertiesChanged` signals from
    /// the owner of the service are used. Called on the D-Bus task runner.
    fn handle_message(&self, raw_message: &T::Message) -> HandlerResult {
        let Some(bus) = self.bus() else {
            return HandlerResult::NotYetHandled;
        };
        if T::message_type(raw_message) != DBUS_MESSAGE_TYPE_SIGNAL {
            return HandlerResult::NotYetHandled;
        }

        let signal = Signal::<T>::from_raw_message(T::message_ref(raw_message));
        let interface = signal.get_interface();
        let member = signal.get_member();
        // The statistics of received signals are left out.
        if absolute_member_name(&interface, &member)
            != absolute_member_name(PROPERTIES_INTERFACE, PROPERTIES_CHANGED)
        {
            return HandlerResult::NotYetHandled;
        }

        // The sender is checked here, as the service name in the match rule
        // does not filter reliably.
        let sender = signal.get_sender();
        if *self.service_name_owner.borrow() != sender {
            return HandlerResult::NotYetHandled;
        }

        let path = signal.get_path();
        if bus.has_dbus_thread() {
            if let Some(origin_task_runner) = bus.get_origin_task_runner() {
                let weak = self.self_weak.clone();
                let _ = origin_task_runner.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.notify_properties_changed(&path, &signal);
                    }
                });
            }
        } else {
            self.notify_properties_changed(&path, &signal);
        }

        // Other objects may want the signals too, so the message is not handled.
        HandlerResult::NotYetHandled
    }

    /// Passes a `PropertiesChanged` signal to the property set of its object.
    /// The C++ code deletes the signal on the D-Bus task runner afterwards,
    /// which here is the drop of `signal`.
    fn notify_properties_changed(&self, object_path: &ObjectPath, signal: &Signal<T>) {
        self.notify_properties_changed_helper(object_path, signal);
    }

    fn notify_properties_changed_helper(&self, object_path: &ObjectPath, signal: &Signal<T>) {
        let message: &Message<T> = signal;
        let mut reader = MessageReader::new(Some(message));
        let mut interface = String::new();
        if !reader.pop_string(&mut interface) {
            // The C++ code logs a warning here.
            return;
        }
        if let Some(properties) = self.get_properties(object_path, &interface) {
            properties.changed_received(signal);
        }
    }

    /// Handles the reply to `GetManagedObjects`.
    fn on_get_managed_objects(&self, response: Option<&Response<T>>) {
        let Some(response) = response else {
            // The C++ code logs a warning here.
            return;
        };
        let message: &Message<T> = response;
        let mut reader = MessageReader::new(Some(message));
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return;
        }
        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            let mut object_path = ObjectPath::default();
            if !array_reader.pop_dict_entry(&mut dict_entry_reader)
                || !dict_entry_reader.pop_object_path(&mut object_path)
            {
                continue;
            }
            self.update_object(&object_path, &mut dict_entry_reader);
        }
    }

    /// Handles an `InterfacesAdded` signal.
    fn interfaces_added_received(&self, signal: &Signal<T>) {
        let message: &Message<T> = signal;
        let mut reader = MessageReader::new(Some(message));
        let mut object_path = ObjectPath::default();
        if !reader.pop_object_path(&mut object_path) {
            // The C++ code logs a warning here.
            return;
        }
        self.update_object(&object_path, &mut reader);
    }

    /// Called when the `InterfacesAdded` signal is connected. The C++ code
    /// logs a warning if that failed, and logging is left out.
    fn interfaces_added_connected(
        &self,
        _interface_name: &str,
        _signal_name: &str,
        _success: bool,
    ) {
    }

    /// Handles an `InterfacesRemoved` signal.
    fn interfaces_removed_received(&self, signal: &Signal<T>) {
        let message: &Message<T> = signal;
        let mut reader = MessageReader::new(Some(message));
        let mut object_path = ObjectPath::default();
        let mut interface_names = Vec::new();
        if !reader.pop_object_path(&mut object_path)
            || !reader.pop_array_of_strings(&mut interface_names)
        {
            // The C++ code logs a warning here.
            return;
        }
        for interface_name in &interface_names {
            self.remove_interface(&object_path, interface_name);
        }
    }

    /// Called when the `InterfacesRemoved` signal is connected. The C++ code
    /// logs a warning if that failed, and logging is left out.
    fn interfaces_removed_connected(
        &self,
        _interface_name: &str,
        _signal_name: &str,
        _success: bool,
    ) {
    }

    /// Updates the object `object_path` from a dictionary of interface names
    /// to property dictionaries.
    fn update_object(&self, object_path: &ObjectPath, reader: &mut MessageReader<T>) {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return;
        }
        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            let mut interface_name = String::new();
            if !array_reader.pop_dict_entry(&mut dict_entry_reader)
                || !dict_entry_reader.pop_string(&mut interface_name)
            {
                continue;
            }
            self.add_interface(object_path, &interface_name, &mut dict_entry_reader);
        }
    }

    /// Updates the property set of one interface of an object, and makes it if
    /// the object did not have it.
    fn add_interface(
        &self,
        object_path: &ObjectPath,
        interface_name: &str,
        reader: &mut MessageReader<T>,
    ) {
        let interface = self
            .interface_map
            .borrow()
            .get(interface_name)
            .and_then(Weak::upgrade);
        let Some(interface) = interface else {
            return;
        };

        let existing_proxy = self
            .object_map
            .borrow()
            .get(object_path)
            .map(|object| object.object_proxy.clone());
        let object_proxy = match existing_proxy {
            Some(object_proxy) => object_proxy,
            None => {
                let Some(bus) = self.bus() else {
                    return;
                };
                let object_proxy = bus.get_object_proxy(&self.service_name, object_path);
                self.object_map
                    .borrow_mut()
                    .insert(object_path.clone(), Object::new(object_proxy.clone()));
                object_proxy
            }
        };

        // The client makes the property set without any borrow of the map held,
        // since it may call back into the object manager.
        let existing = self
            .object_map
            .borrow()
            .get(object_path)
            .and_then(|object| object.properties_map.get(interface_name).cloned());
        let (property_set, interface_added) = match existing {
            Some(property_set) => (property_set, false),
            None => {
                let property_set =
                    interface.create_properties(object_proxy, object_path, interface_name);
                if let Some(object) = self.object_map.borrow_mut().get_mut(object_path) {
                    object
                        .properties_map
                        .insert(interface_name.to_string(), property_set.clone());
                }
                (property_set, true)
            }
        };

        property_set
            .property_set()
            .update_properties_from_reader(reader);

        if interface_added {
            interface.object_added(object_path, interface_name);
        }
    }

    /// Removes the property set of one interface of an object. The object is
    /// removed too, if it has no interface left.
    fn remove_interface(&self, object_path: &ObjectPath, interface_name: &str) {
        let has_property_set = self
            .object_map
            .borrow()
            .get(object_path)
            .is_some_and(|object| object.properties_map.contains_key(interface_name));
        if !has_property_set {
            return;
        }

        // The client is told before the property set is removed, so that it can
        // still read the properties.
        let interface = self
            .interface_map
            .borrow()
            .get(interface_name)
            .and_then(Weak::upgrade);
        if let Some(interface) = interface {
            interface.object_removed(object_path, interface_name);
        }

        let mut object_map = self.object_map.borrow_mut();
        if let Some(object) = object_map.get_mut(object_path) {
            object.properties_map.remove(interface_name);
            if object.properties_map.is_empty() {
                object_map.remove(object_path);
            }
        }
    }

    /// Writes the owner of the service. Called on the D-Bus task runner.
    fn update_service_name_owner(&self, new_owner: &str) {
        *self.service_name_owner.borrow_mut() = new_owner.to_string();
    }

    /// Handles the change of the owner of the service. The objects are removed
    /// when the old owner goes, and requested again when there is a new one.
    fn name_owner_changed(&self, old_owner: &str, new_owner: &str) {
        if let Some(bus) = self.bus() {
            if let Some(dbus_task_runner) = bus.get_dbus_task_runner() {
                let weak = self.self_weak.clone();
                let new_owner = new_owner.to_string();
                let _ = dbus_task_runner.post(move || {
                    if let Some(this) = weak.upgrade() {
                        this.update_service_name_owner(&new_owner);
                    }
                });
            }
        }

        if !old_owner.is_empty() {
            let object_paths: Vec<ObjectPath> = self.object_map.borrow().keys().cloned().collect();
            for object_path in object_paths {
                // The interfaces are collected first, since removing one changes
                // the map.
                let interfaces: Vec<String> = match self.object_map.borrow().get(&object_path) {
                    Some(object) => object.properties_map.keys().cloned().collect(),
                    None => continue,
                };
                for interface_name in interfaces {
                    self.remove_interface(&object_path, &interface_name);
                }
            }
        }

        if !new_owner.is_empty() {
            self.get_managed_objects();
        }
    }

    /// Finishes the set up, on the origin task runner. Connects the
    /// `InterfacesAdded` and `InterfacesRemoved` signals, and requests the
    /// managed objects if the service has an owner.
    fn on_setup_match_rule_and_filter_complete(&self, success: bool) {
        if !success {
            // The C++ code logs a warning here.
            return;
        }
        // The object proxy may be gone if the bus was shut down meanwhile.
        if self.cleanup_called.get() {
            return;
        }

        let added_weak = self.self_weak.clone();
        let added_connected_weak = self.self_weak.clone();
        self.object_proxy.connect_to_signal(
            OBJECT_MANAGER_INTERFACE,
            OBJECT_MANAGER_INTERFACES_ADDED,
            Rc::new(move |signal: &Signal<T>| {
                if let Some(this) = added_weak.upgrade() {
                    this.interfaces_added_received(signal);
                }
            }),
            Box::new(
                move |interface_name: &str, signal_name: &str, success: bool| {
                    if let Some(this) = added_connected_weak.upgrade() {
                        this.interfaces_added_connected(interface_name, signal_name, success);
                    }
                },
            ),
        );

        let removed_weak = self.self_weak.clone();
        let removed_connected_weak = self.self_weak.clone();
        self.object_proxy.connect_to_signal(
            OBJECT_MANAGER_INTERFACE,
            OBJECT_MANAGER_INTERFACES_REMOVED,
            Rc::new(move |signal: &Signal<T>| {
                if let Some(this) = removed_weak.upgrade() {
                    this.interfaces_removed_received(signal);
                }
            }),
            Box::new(
                move |interface_name: &str, signal_name: &str, success: bool| {
                    if let Some(this) = removed_connected_weak.upgrade() {
                        this.interfaces_removed_connected(interface_name, signal_name, success);
                    }
                },
            ),
        );

        let has_owner = !self.service_name_owner.borrow().is_empty();
        if has_owner {
            self.get_managed_objects();
        }
    }
}

impl<T: Transport> TransportObjectManager for ObjectManager<T> {
    fn clean_up(&self) {
        ObjectManager::clean_up(self);
    }
}

/// Returns `interface.member`, as `dbus::GetAbsoluteMemberName()` does.
fn absolute_member_name(interface: &str, member: &str) -> String {
    format!("{interface}.{member}")
}
