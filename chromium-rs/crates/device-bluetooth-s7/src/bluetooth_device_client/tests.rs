// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `bluetooth_device_client` that the C++ unit tests do not cover.
//! The C++ file has no unit test of its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeTicks};
use dbus_s1::object_path::ObjectPath;

use super::{create, BluetoothDeviceClient, UNKNOWN_DEVICE_ERROR};
use crate::test_support::FakeLib;

/// A clock that counts its reads, as `base::Time::Now()` calls are counted.
#[derive(Default)]
struct CountingClock {
    reads: Cell<u32>,
}

impl Clock for CountingClock {
    fn now(&self) -> Time {
        self.reads.set(self.reads.get() + 1);
        Time::UNIX_EPOCH
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// The error callbacks of the calls below record their errors here.
type Errors = Rc<RefCell<Vec<(String, String)>>>;

/// The callback that records one error.
type ErrorRecorder = Box<dyn FnOnce(&str, &str)>;

fn error_recorder(errors: &Errors) -> ErrorRecorder {
    let errors = Rc::clone(errors);
    Box::new(move |name: &str, message: &str| {
        errors
            .borrow_mut()
            .push((name.to_string(), message.to_string()));
    })
}

#[test]
fn metric_clock_is_read_after_the_proxy_check() {
    // The client is not initialized, so there is no object proxy for the
    // device. The C++ calls reach base::Time::Now() only after the proxy check,
    // so a missing proxy reads the clock zero times.
    let clock = Rc::new(CountingClock::default());
    let client: Rc<dyn BluetoothDeviceClient<FakeLib>> =
        create::<FakeLib>(Histograms::default(), Rc::clone(&clock) as Rc<dyn Clock>);
    let path = ObjectPath::new("/org/bluez/hci0/dev_00_11_22_33_44_55");

    let errors: Errors = Rc::new(RefCell::new(Vec::new()));
    client.disconnect_profile(&path, "0000110a", Box::new(|| {}), error_recorder(&errors));
    assert_eq!(
        vec![(UNKNOWN_DEVICE_ERROR.to_string(), String::new())],
        *errors.borrow()
    );
    assert_eq!(0, clock.reads.get());

    let errors: Errors = Rc::new(RefCell::new(Vec::new()));
    client.get_service_records(&path, Box::new(|_| {}), error_recorder(&errors));
    assert_eq!(
        vec![(UNKNOWN_DEVICE_ERROR.to_string(), String::new())],
        *errors.borrow()
    );
    assert_eq!(0, clock.reads.get());
}
