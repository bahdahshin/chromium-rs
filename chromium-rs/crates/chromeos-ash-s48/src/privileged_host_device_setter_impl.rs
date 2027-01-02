// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/multidevice_setup/privileged_host_device_setter_impl.{h,cc}`.
//!
//! The implementation of `mojom::PrivilegedHostDeviceSetter`. Its calls go to
//! `MultiDeviceSetupBase::SetHostDeviceWithoutAuthToken`.
//!
//! Differences from the C++: the C++ raw pointer to the multidevice setup is a
//! `Weak` here, and the C++ base class is the [`PrivilegedHostDeviceSetterBase`]
//! struct, which the implementation holds as a field. The factory returns an
//! `Rc` of the implementation, since the C++ `unique_ptr` to the base has no
//! equivalent. A call made after the multidevice setup is gone drops its
//! callback, which is how a closed pipe looks to the caller.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s41::multidevice_setup_base::SetHostDeviceWithoutAuthTokenImpl;
use chromeos_ash_s46::privileged_host_device_setter_base::PrivilegedHostDeviceSetterBase;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::PrivilegedHostDeviceSetter;

/// `PrivilegedHostDeviceSetterImpl`.
pub struct PrivilegedHostDeviceSetterImpl {
    base: PrivilegedHostDeviceSetterBase,
    multidevice_setup: Weak<dyn SetHostDeviceWithoutAuthTokenImpl>,
}

impl PrivilegedHostDeviceSetterImpl {
    /// The constructor, which is private in C++. [`Factory::create`] makes the
    /// implementations.
    fn new(multidevice_setup: Weak<dyn SetHostDeviceWithoutAuthTokenImpl>) -> Self {
        Self {
            base: PrivilegedHostDeviceSetterBase::new(),
            multidevice_setup,
        }
    }

    /// The base, which holds the receivers bound to this implementation.
    pub fn base(&self) -> &PrivilegedHostDeviceSetterBase {
        &self.base
    }
}

impl PrivilegedHostDeviceSetter for PrivilegedHostDeviceSetterImpl {
    /// `SetHostDevice`: forwards to `SetHostDeviceWithoutAuthToken`.
    fn set_host_device(
        &self,
        host_instance_id_or_legacy_device_id: String,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        match self.multidevice_setup.upgrade() {
            Some(multidevice_setup) => multidevice_setup.set_host_device_without_auth_token(
                &host_instance_id_or_legacy_device_id,
                callback,
            ),
            None => drop(callback),
        }
    }
}

/// `PrivilegedHostDeviceSetterImpl::Factory::CreateInstance`: the test factory
/// replaces [`Factory::create`] with it.
pub trait CreateInstance {
    /// Makes the setter that [`Factory::create`] returns.
    fn create_instance(
        &self,
        multidevice_setup: Weak<dyn SetHostDeviceWithoutAuthTokenImpl>,
    ) -> Rc<dyn PrivilegedHostDeviceSetter>;
}

thread_local! {
    /// `Factory::test_factory_`. It is per thread, so that tests on several
    /// threads do not share it.
    static TEST_FACTORY: RefCell<Option<Rc<dyn CreateInstance>>> = const { RefCell::new(None) };
}

/// `PrivilegedHostDeviceSetterImpl::Factory`.
pub struct Factory;

impl Factory {
    /// `Create`: the setter from the test factory when one is set, else a new
    /// implementation.
    pub fn create(
        multidevice_setup: Weak<dyn SetHostDeviceWithoutAuthTokenImpl>,
    ) -> Rc<dyn PrivilegedHostDeviceSetter> {
        let test_factory = TEST_FACTORY.with(|factory| factory.borrow().clone());
        match test_factory {
            Some(factory) => factory.create_instance(multidevice_setup),
            None => Rc::new(PrivilegedHostDeviceSetterImpl::new(multidevice_setup)),
        }
    }

    /// `SetFactoryForTesting`. `None` removes the test factory.
    pub fn set_factory_for_testing(test_factory: Option<Rc<dyn CreateInstance>>) {
        TEST_FACTORY.with(|factory| *factory.borrow_mut() = test_factory);
    }
}

#[cfg(test)]
mod tests;
