// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/property.h` and `dbus/property.cc`.
//!
//! A [`PropertySet`] groups the properties of one remote object and one
//! interface. Each property is a [`Property`], which holds a cached value and
//! a value to set. The C++ templates are generic over the value type, and in
//! Rust that is the [`PropertyValue`] trait, which is implemented for each
//! type that the C++ code specializes.
//!
//! C++ subclasses of `PropertySet` are structs in Rust. A struct that holds a
//! `Rc<PropertySet>` and its `Rc<Property>` fields implements
//! [`PropertySetHolder`], and the object manager calls it. The
//! [`Property`] fields hold a weak reference to their set, which is the
//! `raw_ptr` of the C++ code.

use std::any::Any;
use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use dbus_s1::message::{
    DataType, Message, MessageReader, MessageWriter, MethodCall, Response, Signal,
};
use dbus_s1::object_path::ObjectPath;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;

/// The D-Bus interface of the properties, `kPropertiesInterface`.
pub const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
/// The method `GetAll`, `kPropertiesGetAll`.
pub const PROPERTIES_GET_ALL: &str = "GetAll";
/// The method `Get`, `kPropertiesGet`.
pub const PROPERTIES_GET: &str = "Get";
/// The method `Set`, `kPropertiesSet`.
pub const PROPERTIES_SET: &str = "Set";
/// The signal `PropertiesChanged`, `kPropertiesChanged`.
pub const PROPERTIES_CHANGED: &str = "PropertiesChanged";

/// Called with the name of each property that changed, the
/// `PropertySet::PropertyChangedCallback` of the C++ code.
pub type PropertyChangedCallback = Rc<dyn Fn(&str)>;

/// Called with whether the value could be read, `PropertySet::GetCallback`.
pub type GetCallback = Box<dyn FnOnce(bool)>;

/// Called with whether the new value was accepted, `PropertySet::SetCallback`.
pub type SetCallback = Box<dyn FnOnce(bool)>;

/// The parts of a property that do not depend on its type, `PropertyBase`.
pub trait PropertyBase<T: Transport> {
    /// Sets the property set and the name. `PropertyBase::Init()`.
    /// [`PropertySet::register_property`] calls it.
    fn init(&self, property_set: Weak<PropertySet<T>>, name: &str);
    /// Returns the name of the property, as it is used in method calls and
    /// signals.
    fn name(&self) -> &str;
    /// Returns true if the property has a value that the remote object gave.
    fn is_valid(&self) -> bool;
    /// Sets whether the property has a valid value.
    fn set_valid(&self, is_valid: bool);
    /// Returns the property set, or None if the property is not registered.
    fn property_set(&self) -> Option<Rc<PropertySet<T>>>;
    /// Reads the value from a variant at the position of `reader`. Returns
    /// false if the type is not the one of the property.
    fn pop_value_from_reader(&self, reader: &mut MessageReader<T>) -> bool;
    /// Appends the value to set, as a variant.
    fn append_set_value_to_writer(&self, writer: &mut MessageWriter<T>);
    /// Replaces the cached value with the value to set, and notifies the
    /// property set. This is for test and stub implementations.
    fn replace_value_with_set_value(&self);
}

/// The type-specific part of a [`Property`]: how a value is read from and
/// written to a variant. This is the template specialization of the C++ code.
pub trait PropertyValue<T: Transport>: Clone + Default + 'static {
    /// Reads the value from a variant, `Property<V>::PopValueFromReader()`.
    /// On failure the value may have been cleared, as the C++ code does.
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool;
    /// Appends the value as a variant, `Property<V>::AppendSetValueToWriter()`.
    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self);
}

macro_rules! basic_property_value {
    ($ty:ty, $pop:ident, $append:ident) => {
        impl<T: Transport> PropertyValue<T> for $ty {
            fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
                reader.$pop(value)
            }

            fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
                writer.$append(*set_value);
            }
        }
    };
}

basic_property_value!(u8, pop_variant_of_byte, append_variant_of_byte);
basic_property_value!(bool, pop_variant_of_bool, append_variant_of_bool);
basic_property_value!(i16, pop_variant_of_int16, append_variant_of_int16);
basic_property_value!(u16, pop_variant_of_uint16, append_variant_of_uint16);
basic_property_value!(i32, pop_variant_of_int32, append_variant_of_int32);
basic_property_value!(u32, pop_variant_of_uint32, append_variant_of_uint32);
basic_property_value!(i64, pop_variant_of_int64, append_variant_of_int64);
basic_property_value!(u64, pop_variant_of_uint64, append_variant_of_uint64);
basic_property_value!(f64, pop_variant_of_double, append_variant_of_double);

impl<T: Transport> PropertyValue<T> for String {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        reader.pop_variant_of_string(value)
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        writer.append_variant_of_string(set_value);
    }
}

impl<T: Transport> PropertyValue<T> for ObjectPath {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        reader.pop_variant_of_object_path(value)
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        writer.append_variant_of_object_path(set_value);
    }
}

impl<T: Transport> PropertyValue<T> for Vec<String> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        let mut variant_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) {
            return false;
        }
        value.clear();
        variant_reader.pop_array_of_strings(value)
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        let mut variant_writer = MessageWriter::new(None);
        writer.open_variant("as", &mut variant_writer);
        variant_writer.append_array_of_strings(set_value);
        writer.close_container(&mut variant_writer);
    }
}

impl<T: Transport> PropertyValue<T> for Vec<ObjectPath> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        let mut variant_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) {
            return false;
        }
        value.clear();
        variant_reader.pop_array_of_object_paths(value)
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        let mut variant_writer = MessageWriter::new(None);
        writer.open_variant("ao", &mut variant_writer);
        variant_writer.append_array_of_object_paths(set_value);
        writer.close_container(&mut variant_writer);
    }
}

impl<T: Transport> PropertyValue<T> for Vec<u8> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        let mut variant_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) {
            return false;
        }
        value.clear();
        variant_reader.pop_array_of_bytes(value)
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        let mut variant_writer = MessageWriter::new(None);
        writer.open_variant("ay", &mut variant_writer);
        variant_writer.append_array_of_bytes(set_value);
        writer.close_container(&mut variant_writer);
    }
}

impl<T: Transport> PropertyValue<T> for BTreeMap<String, String> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        let mut variant_reader = MessageReader::new(None);
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) || !variant_reader.pop_array(&mut array_reader)
        {
            return false;
        }
        value.clear();
        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            if !array_reader.pop_dict_entry(&mut dict_entry_reader) {
                return false;
            }
            let mut key = String::new();
            let mut entry_value = String::new();
            if !dict_entry_reader.pop_string(&mut key)
                || !dict_entry_reader.pop_string(&mut entry_value)
            {
                return false;
            }
            value.insert(key, entry_value);
        }
        true
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        let mut variant_writer = MessageWriter::new(None);
        let mut dict_writer = MessageWriter::new(None);
        writer.open_variant("a{ss}", &mut variant_writer);
        variant_writer.open_array("{ss}", &mut dict_writer);
        for (key, entry_value) in set_value {
            let mut entry_writer = MessageWriter::new(None);
            dict_writer.open_dict_entry(&mut entry_writer);
            entry_writer.append_string(key);
            entry_writer.append_string(entry_value);
            dict_writer.close_container(&mut entry_writer);
        }
        variant_writer.close_container(&mut dict_writer);
        writer.close_container(&mut variant_writer);
    }
}

impl<T: Transport> PropertyValue<T> for Vec<(Vec<u8>, u16)> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        let mut variant_reader = MessageReader::new(None);
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_variant(&mut variant_reader) || !variant_reader.pop_array(&mut array_reader)
        {
            return false;
        }
        value.clear();
        while array_reader.has_more_data() {
            let mut struct_reader = MessageReader::new(None);
            if !array_reader.pop_struct(&mut struct_reader) {
                return false;
            }
            let mut bytes = Vec::new();
            if !struct_reader.pop_array_of_bytes(&mut bytes) {
                return false;
            }
            let mut second = 0u16;
            if !struct_reader.pop_uint16(&mut second) {
                return false;
            }
            value.push((bytes, second));
        }
        true
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        let mut variant_writer = MessageWriter::new(None);
        let mut array_writer = MessageWriter::new(None);
        writer.open_variant("a(ayq)", &mut variant_writer);
        variant_writer.open_array("(ayq)", &mut array_writer);
        for (bytes, second) in set_value {
            let mut struct_writer = MessageWriter::new(None);
            array_writer.open_struct(&mut struct_writer);
            struct_writer.append_array_of_bytes(bytes);
            struct_writer.append_uint16(*second);
            array_writer.close_container(&mut struct_writer);
        }
        variant_writer.close_container(&mut array_writer);
        writer.close_container(&mut variant_writer);
    }
}

/// Reads a `a{kv}` map of byte arrays, where each value may be wrapped in a
/// variant. The variant wrapping is what BlueZ sends.
fn pop_bytes_map<T: Transport, K: Ord + Default>(
    reader: &mut MessageReader<T>,
    value: &mut BTreeMap<K, Vec<u8>>,
    pop_key: fn(&mut MessageReader<T>, &mut K) -> bool,
) -> bool {
    let mut variant_reader = MessageReader::new(None);
    let mut dict_reader = MessageReader::new(None);
    if !reader.pop_variant(&mut variant_reader) || !variant_reader.pop_array(&mut dict_reader) {
        return false;
    }
    value.clear();
    while dict_reader.has_more_data() {
        let mut entry_reader = MessageReader::new(None);
        if !dict_reader.pop_dict_entry(&mut entry_reader) {
            return false;
        }
        let mut key = K::default();
        if !pop_key(&mut entry_reader, &mut key) {
            return false;
        }
        let mut bytes = Vec::new();
        if entry_reader.get_data_type() == DataType::Variant {
            // Make BlueZ happy since it wraps the array of bytes with a variant.
            let mut value_variant_reader = MessageReader::new(None);
            if !entry_reader.pop_variant(&mut value_variant_reader) {
                return false;
            }
            if !value_variant_reader.pop_array_of_bytes(&mut bytes) {
                return false;
            }
        } else if !entry_reader.pop_array_of_bytes(&mut bytes) {
            return false;
        }
        value.insert(key, bytes);
    }
    true
}

/// Appends a map of byte arrays, each value wrapped in a variant of type `ay`.
fn append_bytes_map<T: Transport, K>(
    writer: &mut MessageWriter<T>,
    set_value: &BTreeMap<K, Vec<u8>>,
    map_signature: &str,
    entry_signature: &str,
    append_key: fn(&mut MessageWriter<T>, &K),
) {
    let mut variant_writer = MessageWriter::new(None);
    let mut dict_writer = MessageWriter::new(None);
    writer.open_variant(map_signature, &mut variant_writer);
    variant_writer.open_array(entry_signature, &mut dict_writer);
    for (key, bytes) in set_value {
        let mut entry_writer = MessageWriter::new(None);
        dict_writer.open_dict_entry(&mut entry_writer);
        append_key(&mut entry_writer, key);
        let mut value_variant_writer = MessageWriter::new(None);
        entry_writer.open_variant("ay", &mut value_variant_writer);
        value_variant_writer.append_array_of_bytes(bytes);
        entry_writer.close_container(&mut value_variant_writer);
        dict_writer.close_container(&mut entry_writer);
    }
    variant_writer.close_container(&mut dict_writer);
    writer.close_container(&mut variant_writer);
}

impl<T: Transport> PropertyValue<T> for BTreeMap<String, Vec<u8>> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        pop_bytes_map(reader, value, |entry, key| entry.pop_string(key))
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        append_bytes_map(writer, set_value, "a{sv}", "{sv}", |entry, key| {
            entry.append_string(key)
        });
    }
}

impl<T: Transport> PropertyValue<T> for BTreeMap<u16, Vec<u8>> {
    fn pop_value_from_reader(reader: &mut MessageReader<T>, value: &mut Self) -> bool {
        pop_bytes_map(reader, value, |entry, key| entry.pop_uint16(key))
    }

    fn append_set_value_to_writer(writer: &mut MessageWriter<T>, set_value: &Self) {
        append_bytes_map(writer, set_value, "a{qv}", "{qv}", |entry, key| {
            entry.append_uint16(*key)
        });
    }
}

/// A property with a cached value and a value to set. Held in an `Rc`, which
/// [`Property::new`] returns. The property set holds the property, and the
/// property holds the set weakly.
pub struct Property<V, T: Transport> {
    self_weak: Weak<Self>,
    name: OnceCell<String>,
    is_valid: Cell<bool>,
    property_set: RefCell<Weak<PropertySet<T>>>,
    value: RefCell<V>,
    set_value: RefCell<V>,
}

impl<V: PropertyValue<T>, T: Transport> Property<V, T> {
    /// Makes a property with default values. The C++ constructors give the
    /// same values, since each type has a default.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            name: OnceCell::new(),
            is_valid: Cell::new(false),
            property_set: RefCell::new(Weak::new()),
            value: RefCell::new(V::default()),
            set_value: RefCell::new(V::default()),
        })
    }

    /// Returns the cached value.
    pub fn value(&self) -> Ref<'_, V> {
        self.value.borrow()
    }

    /// Requests the value from the remote object, which takes a round trip.
    /// `callback` is called once the new value is there. It is not called if
    /// the property is not registered, where the C++ code would fail.
    pub fn get(&self, callback: GetCallback) {
        if let (Some(property_set), Some(this)) = (self.property_set(), self.self_weak.upgrade()) {
            property_set.get(this, callback);
        }
    }

    /// The synchronous version of [`Property::get`]. Returns false if the
    /// property is not registered, or the call failed.
    pub fn get_and_block(&self) -> bool {
        match self.property_set() {
            Some(property_set) => property_set.get_and_block(self),
            None => false,
        }
    }

    /// Asks the remote object to change the value to `value`. `callback` gets
    /// whether the request was accepted.
    pub fn set(&self, value: V, callback: SetCallback) {
        *self.set_value.borrow_mut() = value;
        if let (Some(property_set), Some(this)) = (self.property_set(), self.self_weak.upgrade()) {
            property_set.set(this, callback);
        }
    }

    /// The synchronous version of [`Property::set`]. Returns true if the
    /// remote object accepted the value.
    pub fn set_and_block(&self, value: V) -> bool {
        *self.set_value.borrow_mut() = value;
        match self.property_set() {
            Some(property_set) => property_set.set_and_block(self),
            None => false,
        }
    }

    /// Replaces the cached value and notifies the property set.
    pub fn replace_value(&self, value: V) {
        *self.value.borrow_mut() = value;
        self.notify_changed();
    }

    /// Replaces the value to set, for tests and stubs.
    pub fn replace_set_value_for_testing(&self, value: V) {
        *self.set_value.borrow_mut() = value;
    }

    /// Returns the value to set, for tests and stubs.
    pub fn get_set_value_for_testing(&self) -> Ref<'_, V> {
        self.set_value.borrow()
    }

    fn notify_changed(&self) {
        if let Some(property_set) = self.property_set() {
            property_set.notify_property_changed(self.name());
        }
    }
}

impl<V: PropertyValue<T>, T: Transport> PropertyBase<T> for Property<V, T> {
    fn init(&self, property_set: Weak<PropertySet<T>>, name: &str) {
        debug_assert!(self.property_set.borrow().upgrade().is_none());
        *self.property_set.borrow_mut() = property_set;
        self.is_valid.set(false);
        // The name is set once. A second call would fail the C++ DCHECK above.
        let _ = self.name.set(name.to_string());
    }

    fn name(&self) -> &str {
        self.name.get().map_or("", String::as_str)
    }

    fn is_valid(&self) -> bool {
        self.is_valid.get()
    }

    fn set_valid(&self, is_valid: bool) {
        self.is_valid.set(is_valid);
    }

    fn property_set(&self) -> Option<Rc<PropertySet<T>>> {
        self.property_set.borrow().upgrade()
    }

    fn pop_value_from_reader(&self, reader: &mut MessageReader<T>) -> bool {
        V::pop_value_from_reader(reader, &mut self.value.borrow_mut())
    }

    fn append_set_value_to_writer(&self, writer: &mut MessageWriter<T>) {
        V::append_set_value_to_writer(writer, &self.set_value.borrow());
    }

    fn replace_value_with_set_value(&self) {
        let new_value = (*self.set_value.borrow()).clone();
        *self.value.borrow_mut() = new_value;
        self.notify_changed();
    }
}

/// A client class that holds a [`PropertySet`], and its properties. This is
/// the C++ subclass of `dbus::PropertySet`, which the object manager creates
/// through [`crate::object_manager::Interface::create_properties`].
pub trait PropertySetHolder<T: Transport> {
    /// Returns the property set.
    fn property_set(&self) -> &Rc<PropertySet<T>>;

    /// Returns the holder as `Any`, so that the client can get its own type
    /// back with `downcast_ref`.
    fn as_any(&self) -> &dyn Any;

    /// Handles a `PropertiesChanged` signal, `PropertySet::ChangedReceived()`.
    /// The object manager calls this. A client may override it.
    fn changed_received(&self, signal: &Signal<T>) {
        self.property_set().changed_received(signal);
    }
}

/// Groups the properties of one remote object and one interface,
/// `dbus::PropertySet`. Held in an `Rc`, which [`PropertySet::new`] returns.
pub struct PropertySet<T: Transport> {
    object_proxy: Rc<ObjectProxy<T>>,
    interface: String,
    property_changed_callback: Option<PropertyChangedCallback>,
    properties_map: RefCell<BTreeMap<String, Rc<dyn PropertyBase<T>>>>,
}

impl<T: Transport> PropertySet<T> {
    /// Makes a property set for the object of `object_proxy` and the D-Bus
    /// `interface`. `property_changed_callback` may be None.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        interface: &str,
        property_changed_callback: Option<PropertyChangedCallback>,
    ) -> Rc<Self> {
        Rc::new(Self {
            object_proxy,
            interface: interface.to_string(),
            property_changed_callback,
            properties_map: RefCell::new(BTreeMap::new()),
        })
    }

    /// Returns the object proxy of the remote object.
    pub fn object_proxy(&self) -> &Rc<ObjectProxy<T>> {
        &self.object_proxy
    }

    /// Returns the D-Bus interface of the properties.
    pub fn interface(&self) -> &str {
        &self.interface
    }

    /// Returns a weak reference to this property set.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// Registers `property` under `name`, which is the name used in D-Bus
    /// method calls and signals.
    pub fn register_property(self: &Rc<Self>, name: &str, property: Rc<dyn PropertyBase<T>>) {
        property.init(Rc::downgrade(self), name);
        self.properties_map
            .borrow_mut()
            .insert(name.to_string(), property);
    }

    /// Connects to the `PropertiesChanged` signal of the object.
    pub fn connect_signals(self: &Rc<Self>) {
        let changed_weak = Rc::downgrade(self);
        let connected_weak = Rc::downgrade(self);
        self.object_proxy.connect_to_signal(
            PROPERTIES_INTERFACE,
            PROPERTIES_CHANGED,
            Rc::new(move |signal: &Signal<T>| {
                if let Some(this) = changed_weak.upgrade() {
                    this.changed_received(signal);
                }
            }),
            Box::new(
                move |interface_name: &str, signal_name: &str, success: bool| {
                    if let Some(this) = connected_weak.upgrade() {
                        this.changed_connected(interface_name, signal_name, success);
                    }
                },
            ),
        );
    }

    /// Handles a `PropertiesChanged` signal. It is ignored if the signal is for
    /// another interface. The signal is read in the order of the D-Bus
    /// arguments: interface, changed properties, invalidated properties.
    pub fn changed_received(&self, signal: &Signal<T>) {
        let message: &Message<T> = signal;
        let mut reader = MessageReader::new(Some(message));
        let mut interface = String::new();
        if !reader.pop_string(&mut interface) {
            // The C++ code logs a warning here.
            return;
        }
        if interface != self.interface {
            return;
        }
        self.update_properties_from_reader(&mut reader);
        self.invalidate_properties_from_reader(&mut reader);
    }

    /// Called when the connection to the signal is made. The C++ code logs a
    /// warning if it failed, and logging is left out.
    pub fn changed_connected(&self, _interface_name: &str, _signal_name: &str, _success: bool) {}

    /// Requests the value of `property` from the remote object. `callback` is
    /// called with whether the value could be read. It is not called if the
    /// property set is dropped before the reply comes.
    pub fn get(self: &Rc<Self>, property: Rc<dyn PropertyBase<T>>, callback: GetCallback) {
        let mut method_call = MethodCall::<T>::new(PROPERTIES_INTERFACE, PROPERTIES_GET);
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        writer.append_string(&self.interface);
        writer.append_string(property.name());

        let weak = Rc::downgrade(self);
        self.object_proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get(&*property, callback, response);
                }
            }),
        );
    }

    /// Handles the reply to [`PropertySet::get`]. If there is no reply, the
    /// callback is not called.
    pub fn on_get(
        &self,
        property: &dyn PropertyBase<T>,
        callback: GetCallback,
        response: Option<&Response<T>>,
    ) {
        let Some(response) = response else {
            // The C++ code logs a warning here.
            return;
        };
        let message: &Message<T> = response;
        let mut reader = MessageReader::new(Some(message));
        self.pop_property_value(property, &mut reader);
        // The C++ code passes the response, which converts to true.
        callback(true);
    }

    /// The synchronous version of [`PropertySet::get`]. Returns false if the
    /// call failed.
    pub fn get_and_block(&self, property: &dyn PropertyBase<T>) -> bool {
        let mut method_call = MethodCall::<T>::new(PROPERTIES_INTERFACE, PROPERTIES_GET);
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        writer.append_string(&self.interface);
        writer.append_string(property.name());

        let response = match self
            .object_proxy
            .call_method_and_block(&mut method_call, ObjectProxy::<T>::TIMEOUT_USE_DEFAULT)
        {
            Ok(response) => response,
            // The C++ code logs a warning here.
            Err(_) => return false,
        };
        let message: &Message<T> = &response;
        let mut reader = MessageReader::new(Some(message));
        self.pop_property_value(property, &mut reader);
        true
    }

    /// Requests the values of all properties of the interface. The reply
    /// updates the cached values.
    pub fn get_all(self: &Rc<Self>) {
        let mut method_call = MethodCall::<T>::new(PROPERTIES_INTERFACE, PROPERTIES_GET_ALL);
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        writer.append_string(&self.interface);

        let weak = Rc::downgrade(self);
        self.object_proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_get_all(response);
                }
            }),
        );
    }

    /// Handles the reply to [`PropertySet::get_all`].
    pub fn on_get_all(&self, response: Option<&Response<T>>) {
        let Some(response) = response else {
            // The C++ code logs a warning here.
            return;
        };
        let message: &Message<T> = response;
        let mut reader = MessageReader::new(Some(message));
        self.update_properties_from_reader(&mut reader);
    }

    /// Asks the remote object to set `property` to its value to set.
    /// `callback` gets whether the request was accepted.
    pub fn set(self: &Rc<Self>, property: Rc<dyn PropertyBase<T>>, callback: SetCallback) {
        let mut method_call = MethodCall::<T>::new(PROPERTIES_INTERFACE, PROPERTIES_SET);
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        writer.append_string(&self.interface);
        writer.append_string(property.name());
        property.append_set_value_to_writer(&mut writer);

        let weak = Rc::downgrade(self);
        self.object_proxy.call_method(
            &mut method_call,
            ObjectProxy::<T>::TIMEOUT_USE_DEFAULT,
            Box::new(move |response: Option<&Response<T>>| {
                if let Some(this) = weak.upgrade() {
                    this.on_set(&*property, callback, response);
                }
            }),
        );
    }

    /// Handles the reply to [`PropertySet::set`]. `callback` gets whether
    /// there was a reply.
    pub fn on_set(
        &self,
        _property: &dyn PropertyBase<T>,
        callback: SetCallback,
        response: Option<&Response<T>>,
    ) {
        // The C++ code logs a warning if there is no reply.
        callback(response.is_some());
    }

    /// The synchronous version of [`PropertySet::set`]. Returns true if the
    /// call succeeded.
    pub fn set_and_block(&self, property: &dyn PropertyBase<T>) -> bool {
        let mut method_call = MethodCall::<T>::new(PROPERTIES_INTERFACE, PROPERTIES_SET);
        let mut writer = MessageWriter::new(Some(&mut *method_call));
        writer.append_string(&self.interface);
        writer.append_string(property.name());
        property.append_set_value_to_writer(&mut writer);

        self.object_proxy
            .call_method_and_block(&mut method_call, ObjectProxy::<T>::TIMEOUT_USE_DEFAULT)
            .is_ok()
    }

    /// Updates the properties from an array of dictionary entries, each with
    /// a name and a variant. Returns false if the message is not in that form.
    pub fn update_properties_from_reader(&self, reader: &mut MessageReader<T>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return false;
        }
        while array_reader.has_more_data() {
            let mut dict_entry_reader = MessageReader::new(None);
            if array_reader.pop_dict_entry(&mut dict_entry_reader) {
                self.update_property_from_reader(&mut dict_entry_reader);
            }
        }
        true
    }

    /// Updates one property from a name and a variant. Returns false if the
    /// name is not registered, or the type of the value is wrong.
    pub fn update_property_from_reader(&self, reader: &mut MessageReader<T>) -> bool {
        let mut name = String::new();
        if !reader.pop_string(&mut name) {
            return false;
        }
        let property = self.properties_map.borrow().get(&name).cloned();
        match property {
            Some(property) => self.pop_property_value(&*property, reader),
            None => false,
        }
    }

    /// Calls the property changed callback with the name of a property.
    pub fn notify_property_changed(&self, name: &str) {
        if let Some(callback) = &self.property_changed_callback {
            callback(name);
        }
    }

    /// Reads the value of `property`. If it reads, the property is valid and
    /// its change is notified. If it does not and the property was valid, it
    /// is now invalid and that is notified.
    fn pop_property_value(
        &self,
        property: &dyn PropertyBase<T>,
        reader: &mut MessageReader<T>,
    ) -> bool {
        if property.pop_value_from_reader(reader) {
            property.set_valid(true);
            self.notify_property_changed(property.name());
            true
        } else {
            if property.is_valid() {
                property.set_valid(false);
                self.notify_property_changed(property.name());
            }
            false
        }
    }

    /// Marks the properties in an array of names as invalid. Names that are not
    /// registered are skipped.
    fn invalidate_properties_from_reader(&self, reader: &mut MessageReader<T>) -> bool {
        let mut array_reader = MessageReader::new(None);
        if !reader.pop_array(&mut array_reader) {
            return false;
        }
        while array_reader.has_more_data() {
            let mut name = String::new();
            if !array_reader.pop_string(&mut name) {
                return false;
            }
            let property = self.properties_map.borrow().get(&name).cloned();
            let Some(property) = property else {
                continue;
            };
            if property.is_valid() {
                property.set_valid(false);
                self.notify_property_changed(property.name());
            }
        }
        true
    }
}
