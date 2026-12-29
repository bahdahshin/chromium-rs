// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test fakes, compiled only for tests. Port of
//! `chromeos/ash/components/metrics_reporting/fakes/fake_reporting_settings.h`
//! and `.cc`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s7::reporting_settings::ReportingSettings;
use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::value::List;
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
    FetchCameraRollItemDataRequest, FetchCameraRollItemsRequest,
    InitiateCameraRollItemTransferRequest, PingRequest,
};

/// `reporting::test::FakeReportingSettings`. Values are set with the `set_*`
/// methods, and observers run when a value is set.
///
/// Differences from the C++ fake: list settings are not stored, so `get_list`
/// always returns false. No ported test reads a list.
/// `set_is_trusted` runs the pending trusted callbacks at once, and does not run a
/// `RunLoop`: callers run the task queue themselves.
pub struct FakeReportingSettings {
    observers: RefCell<BTreeMap<String, Rc<CallbackList<()>>>>,
    trusted_callbacks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    ints: RefCell<BTreeMap<String, i32>>,
    reporting_enabled: RefCell<BTreeMap<String, bool>>,
    is_trusted: Cell<bool>,
}

impl Default for FakeReportingSettings {
    fn default() -> Self {
        Self {
            observers: RefCell::default(),
            trusted_callbacks: RefCell::default(),
            ints: RefCell::default(),
            reporting_enabled: RefCell::default(),
            is_trusted: Cell::new(true),
        }
    }
}

impl FakeReportingSettings {
    fn notify(&self, path: &str) {
        // The list is cloned out first, since an observer may set a value.
        let list = self.observers.borrow().get(path).map(Rc::clone);
        if let Some(list) = list {
            list.notify(&());
        }
    }

    pub fn set_integer(&self, path: &str, value: i32) {
        self.ints.borrow_mut().insert(path.to_owned(), value);
        self.notify(path);
    }

    pub fn set_reporting_enabled(&self, path: &str, value: bool) {
        self.reporting_enabled
            .borrow_mut()
            .insert(path.to_owned(), value);
        self.notify(path);
    }

    /// Sets whether the values are trusted. Callbacks that were waiting for trust
    /// run now.
    pub fn set_is_trusted(&self, is_trusted: bool) {
        self.is_trusted.set(is_trusted);
        loop {
            let callback = self.trusted_callbacks.borrow_mut().pop_front();
            match callback {
                Some(callback) => callback(),
                None => break,
            }
        }
    }
}

impl ReportingSettings for FakeReportingSettings {
    fn add_settings_observer(&self, path: &str, callback: Box<dyn Fn()>) -> Subscription {
        let list = Rc::clone(
            self.observers
                .borrow_mut()
                .entry(path.to_owned())
                .or_insert_with(|| Rc::new(CallbackList::default())),
        );
        list.add(move |_| callback())
    }

    fn prepare_trusted_values(&self, callback: Box<dyn FnOnce()>) -> bool {
        if !self.is_trusted.get() {
            self.trusted_callbacks.borrow_mut().push_back(callback);
        }
        self.is_trusted.get()
    }

    fn get_boolean(&self, _path: &str, _out_value: &mut bool) -> bool {
        false
    }

    fn get_integer(&self, path: &str, out_value: &mut i32) -> bool {
        match self.ints.borrow().get(path) {
            Some(value) => {
                *out_value = *value;
                true
            }
            None => false,
        }
    }

    fn get_list<'a>(&'a self, _path: &str, _out_value: &mut Option<&'a List>) -> bool {
        false
    }

    fn get_reporting_enabled(&self, path: &str, out_value: &mut bool) -> bool {
        match self.reporting_enabled.borrow().get(path) {
            Some(value) => {
                *out_value = *value;
                true
            }
            None => false,
        }
    }
}

/// `FakeMessageSender`. Records the two requests that the tests read; the other
/// requests are accepted and not recorded.
#[derive(Default)]
pub struct FakeMessageSender {
    update_notification_mode_calls: Cell<usize>,
    recent_update_notification_mode: Cell<bool>,
    ring_device_calls: Cell<usize>,
    recent_ring_device: Cell<bool>,
}

impl FakeMessageSender {
    pub fn update_notification_mode_request_call_count(&self) -> usize {
        self.update_notification_mode_calls.get()
    }
    pub fn recent_update_notification_mode_request(&self) -> bool {
        self.recent_update_notification_mode.get()
    }
    pub fn ring_device_request_call_count(&self) -> usize {
        self.ring_device_calls.get()
    }
    pub fn recent_ring_device_request(&self) -> bool {
        self.recent_ring_device.get()
    }
}

impl MessageSender for FakeMessageSender {
    fn send_cros_state(&self, _: bool, _: bool, _: Option<&[String]>) {}
    fn send_update_notification_mode_request(&self, do_not_disturb_enabled: bool) {
        self.update_notification_mode_calls
            .set(self.update_notification_mode_calls.get() + 1);
        self.recent_update_notification_mode
            .set(do_not_disturb_enabled);
    }
    fn send_update_battery_mode_request(&self, _: bool) {}
    fn send_dismiss_notification_request(&self, _: i64) {}
    fn send_notification_inline_reply_request(&self, _: i64, _: &[u16]) {}
    fn send_show_notification_access_setup_request(&self) {}
    fn send_feature_setup_request(&self, _: bool, _: bool) {}
    fn send_ring_device_request(&self, device_ringing_enabled: bool) {
        self.ring_device_calls.set(self.ring_device_calls.get() + 1);
        self.recent_ring_device.set(device_ringing_enabled);
    }
    fn send_fetch_camera_roll_items_request(&self, _: &FetchCameraRollItemsRequest) {}
    fn send_fetch_camera_roll_item_data_request(&self, _: &FetchCameraRollItemDataRequest) {}
    fn send_initiate_camera_roll_item_transfer_request(
        &self,
        _: &InitiateCameraRollItemTransferRequest,
    ) {
    }
    fn send_ping_request(&self, _: &PingRequest) {}
}

/// `FakeUserActionRecorder`. Counts the Do Not Disturb and Find My Device
/// attempts; the other records are dropped.
#[derive(Default)]
pub struct FakeUserActionRecorder {
    dnd_attempts: Cell<usize>,
    find_my_device_attempts: Cell<usize>,
}

impl FakeUserActionRecorder {
    pub fn num_dnd_attempts(&self) -> usize {
        self.dnd_attempts.get()
    }
    pub fn num_find_my_device_attempts(&self) -> usize {
        self.find_my_device_attempts.get()
    }
}

impl UserActionRecorder for FakeUserActionRecorder {
    fn record_ui_opened(&self) {}
    fn record_tether_connection_attempt(&self) {}
    fn record_dnd_attempt(&self) {
        self.dnd_attempts.set(self.dnd_attempts.get() + 1);
    }
    fn record_find_my_device_attempt(&self) {
        self.find_my_device_attempts
            .set(self.find_my_device_attempts.get() + 1);
    }
    fn record_browser_tab_opened(&self) {}
    fn record_notification_dismiss_attempt(&self) {}
    fn record_notification_reply_attempt(&self) {}
    fn record_camera_roll_download_attempt(&self) {}
    fn record_app_stream_launcher_opened(&self) {}
}
