// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `privileged_host_device_setter_impl`, ported from
//! `privileged_host_device_setter_impl_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s41::multidevice_setup_base::SetHostDeviceWithoutAuthTokenImpl;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::PrivilegedHostDeviceSetter;

use crate::privileged_host_device_setter_impl::Factory;

type Callback = Box<dyn FnOnce(bool)>;

/// `FakeMultiDeviceSetup::SetHostDeviceWithoutAuthToken`: records the ID and
/// the callback of each call, so that the test can answer it.
#[derive(Default)]
struct FakeMultiDeviceSetup {
    set_host_without_auth_args: RefCell<Vec<(String, Callback)>>,
}

impl SetHostDeviceWithoutAuthTokenImpl for FakeMultiDeviceSetup {
    fn set_host_device_without_auth_token(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        callback: Callback,
    ) {
        self.set_host_without_auth_args
            .borrow_mut()
            .push((host_instance_id_or_legacy_device_id.to_owned(), callback));
    }
}

struct Fixture {
    fake_multidevice_setup: Rc<FakeMultiDeviceSetup>,
    host_setter: Rc<dyn PrivilegedHostDeviceSetter>,
    last_set_host_success: Rc<Cell<Option<bool>>>,
}

impl Fixture {
    fn new() -> Self {
        let fake_multidevice_setup = Rc::new(FakeMultiDeviceSetup::default());
        let as_trait: Rc<dyn SetHostDeviceWithoutAuthTokenImpl> = fake_multidevice_setup.clone();
        let host_setter = Factory::create(Rc::downgrade(&as_trait));
        Self {
            fake_multidevice_setup,
            host_setter,
            last_set_host_success: Rc::new(Cell::new(None)),
        }
    }

    fn call_set_host_device(
        &self,
        host_instance_id_or_legacy_device_id: &str,
        should_succeed: bool,
    ) {
        let num_calls_before = self
            .fake_multidevice_setup
            .set_host_without_auth_args
            .borrow()
            .len();
        let last = self.last_set_host_success.clone();
        self.host_setter.set_host_device(
            host_instance_id_or_legacy_device_id.to_owned(),
            Box::new(move |success| {
                // The C++ test expects that the callback runs only once.
                assert_eq!(None, last.get());
                last.set(Some(success));
            }),
        );
        // Take the callback out before running it, so the borrow is released.
        let (id, callback) = {
            let mut args = self
                .fake_multidevice_setup
                .set_host_without_auth_args
                .borrow_mut();
            assert_eq!(num_calls_before + 1, args.len());
            args.pop().expect("a call was recorded")
        };
        assert_eq!(host_instance_id_or_legacy_device_id, id);
        callback(should_succeed);
        assert_eq!(Some(should_succeed), self.last_set_host_success.get());
        self.last_set_host_success.set(None);
    }
}

#[test]
fn set_host_device() {
    let fixture = Fixture::new();
    fixture.call_set_host_device("hostId1", false);
    fixture.call_set_host_device("hostId2", true);
}

#[test]
fn set_host_device_after_multidevice_setup_is_gone_drops_the_callback() {
    let fake_multidevice_setup = Rc::new(FakeMultiDeviceSetup::default());
    let as_trait: Rc<dyn SetHostDeviceWithoutAuthTokenImpl> = fake_multidevice_setup.clone();
    let host_setter = Factory::create(Rc::downgrade(&as_trait));
    // Drop every owner of the fake, so the setter can no longer reach it.
    drop(as_trait);
    drop(fake_multidevice_setup);

    let last = Rc::new(Cell::new(None));
    let last_clone = last.clone();
    host_setter.set_host_device(
        "hostId1".to_owned(),
        Box::new(move |success| last_clone.set(Some(success))),
    );
    // The reply is never sent, so the callback is not run.
    assert_eq!(None, last.get());
}
