// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/fwupd/fwupd_properties_dbus.h` and
//! `.cc`.
//!
//! The C++ class is a `dbus::PropertySet` that also implements
//! `FwupdProperties`. Here it holds a `PropertySet` and implements
//! [`FwupdProperties`], and it implements [`PropertySetHolder`] for the
//! `PropertiesChanged` handling.

use chromeos_ash_s2::fwupd_dbus_constants::FWUPD_SERVICE_INTERFACE;
use chromeos_ash_s2::fwupd_properties::FwupdProperties;
use dbus_s2::object_proxy::ObjectProxy;
use dbus_s2::transport::Transport;
use dbus_s3::property::{
    Property, PropertyBase, PropertyChangedCallback, PropertySet, PropertySetHolder,
};
use std::any::Any;
use std::rc::Rc;

/// `ash::FwupdDbusProperties`: the `Percentage` and `Status` properties of
/// the fwupd object.
pub struct FwupdDbusProperties<T: Transport> {
    /// The `dbus::PropertySet` base of the C++ class.
    property_set: Rc<PropertySet<T>>,
    /// `percentage`.
    percentage: Rc<Property<u32, T>>,
    /// `status`.
    status: Rc<Property<u32, T>>,
}

impl<T: Transport> FwupdDbusProperties<T> {
    /// The constructor. It registers the `Percentage` and `Status` properties
    /// of the fwupd service interface. The result is in an `Rc`, which the
    /// properties need to refer back to the set.
    pub fn new(
        object_proxy: Rc<ObjectProxy<T>>,
        callback: Option<PropertyChangedCallback>,
    ) -> Rc<Self> {
        let property_set = PropertySet::new(object_proxy, FWUPD_SERVICE_INTERFACE, callback);
        let percentage = Property::<u32, T>::new();
        let status = Property::<u32, T>::new();
        property_set.register_property("Percentage", percentage.clone());
        property_set.register_property("Status", status.clone());
        Rc::new(Self {
            property_set,
            percentage,
            status,
        })
    }
}

impl<T: Transport> PropertySetHolder<T> for FwupdDbusProperties<T> {
    fn property_set(&self) -> &Rc<PropertySet<T>> {
        &self.property_set
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Transport> FwupdProperties for FwupdDbusProperties<T> {
    /// `SetPercentage`.
    fn set_percentage(&mut self, new_percentage: u32) {
        // Set the valid flag by hand, because replace_value does not.
        self.percentage.set_valid(true);
        self.percentage.replace_value(new_percentage);
    }

    /// `SetStatus`.
    fn set_status(&mut self, new_status: u32) {
        // Set the valid flag by hand, because replace_value does not.
        self.status.set_valid(true);
        self.status.replace_value(new_status);
    }

    /// `GetPercentage`.
    ///
    /// # Panics
    ///
    /// Panics if the percentage is not valid, as the C++ `CHECK` does.
    fn get_percentage(&mut self) -> u32 {
        assert!(self.percentage.is_valid(), "the percentage is not valid");
        *self.percentage.value()
    }

    /// `GetStatus`.
    ///
    /// # Panics
    ///
    /// Panics if the status is not valid, as the C++ `CHECK` does.
    fn get_status(&mut self) -> u32 {
        assert!(self.status.is_valid(), "the status is not valid");
        *self.status.value()
    }

    /// `IsPercentageValid`.
    fn is_percentage_valid(&mut self) -> bool {
        self.percentage.is_valid()
    }

    /// `IsStatusValid`.
    fn is_status_valid(&mut self) -> bool {
        self.status.is_valid()
    }
}
