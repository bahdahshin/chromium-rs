// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `history_notice_utils_unittest.cc`.
//!
//! `syncer::TestSyncService` and `history::FakeWebHistoryService` are not in the
//! slice, so the tests use fakes of the two traits with the behaviour that the
//! tests set up. The fake web history gives its answers at once, where the
//! C++ fake answers later through a task.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_variations_s2::channel::Channel;

use super::{
    should_popup_dialog_about_other_forms_of_browsing_history, SyncService, WebHistoryService,
};

/// `TestSyncService`: the history data type is active when everything is
/// synced, or when history is one of the selected types.
#[derive(Default)]
struct FakeSyncService {
    sync_everything: Cell<bool>,
    history_selected: Cell<bool>,
    explicit_passphrase: Cell<bool>,
}

impl FakeSyncService {
    /// `GetUserSettings()->SetSelectedTypes(sync_everything, types)`, where the
    /// tests only need to say whether history is one of the types.
    fn set_selected_types(&self, sync_everything: bool, history_selected: bool) {
        self.sync_everything.set(sync_everything);
        self.history_selected.set(history_selected);
    }
}

impl SyncService for FakeSyncService {
    fn active_data_types_has(&self, data_type: DataType) -> bool {
        data_type == DataType::HistoryDeleteDirectives
            && (self.sync_everything.get() || self.history_selected.get())
    }

    fn is_using_explicit_passphrase(&self) -> bool {
        self.explicit_passphrase.get()
    }
}

/// `FakeWebHistoryService`: the two queries answer with the state that the
/// tests set. An error response answers false for both.
struct FakeWebHistoryService {
    response_success: Cell<bool>,
    response_code: Cell<u16>,
    web_and_app_activity_enabled: Cell<bool>,
    other_forms_of_browsing_history_present: Cell<bool>,
}

const HTTP_OK: u16 = 200;
const HTTP_INTERNAL_SERVER_ERROR: u16 = 500;

impl FakeWebHistoryService {
    fn new() -> Self {
        Self {
            response_success: Cell::new(true),
            response_code: Cell::new(HTTP_OK),
            web_and_app_activity_enabled: Cell::new(false),
            other_forms_of_browsing_history_present: Cell::new(false),
        }
    }

    /// `SetupFakeResponse(success, http_status)`.
    fn setup_fake_response(&self, success: bool, http_status: u16) {
        self.response_success.set(success);
        self.response_code.set(http_status);
    }

    fn response_ok(&self) -> bool {
        self.response_success.get() && self.response_code.get() == HTTP_OK
    }
}

impl WebHistoryService for FakeWebHistoryService {
    fn is_enabled(&self) -> bool {
        true
    }

    fn query_web_and_app_activity(&self, callback: Box<dyn FnOnce(bool)>) {
        callback(self.response_ok() && self.web_and_app_activity_enabled.get());
    }

    fn query_other_forms_of_browsing_history(
        &self,
        _channel: Channel,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        callback(self.response_ok() && self.other_forms_of_browsing_history_present.get());
    }
}

/// The fixture: the two services, and the popup check with its result.
struct Fixture {
    sync_service: FakeSyncService,
    history_service: FakeWebHistoryService,
}

impl Fixture {
    fn new() -> Self {
        let history_service = FakeWebHistoryService::new();
        history_service.setup_fake_response(true, HTTP_OK);
        Self {
            sync_service: FakeSyncService::default(),
            history_service,
        }
    }

    /// `ExpectShouldPopupDialogAboutOtherFormsOfBrowsingHistoryWithResult`.
    fn expect_popup_result(&self, expected: bool) {
        let result = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&result);
        should_popup_dialog_about_other_forms_of_browsing_history(
            Some(&self.sync_service),
            Some(&self.history_service),
            Channel::Stable,
            Box::new(move |r| *sink.borrow_mut() = Some(r)),
        );
        assert_eq!(*result.borrow(), Some(expected));
    }
}

#[test]
fn not_syncing() {
    let fixture = Fixture::new();
    fixture.expect_popup_result(false);
}

#[test]
fn syncing_with_wrong_parameters() {
    let fixture = Fixture::new();
    // Regardless of the state of the web history...
    fixture
        .history_service
        .web_and_app_activity_enabled
        .set(true);
    fixture
        .history_service
        .other_forms_of_browsing_history_present
        .set(true);

    // ...the response is false if there is a custom passphrase...
    fixture.sync_service.set_selected_types(true, true);
    fixture.sync_service.explicit_passphrase.set(true);
    fixture.expect_popup_result(false);

    // ...or even if there is no custom passphrase, but history is not synced.
    fixture.sync_service.set_selected_types(false, false);
    fixture.sync_service.explicit_passphrase.set(false);
    fixture.expect_popup_result(false);
}

#[test]
fn web_history_states() {
    let fixture = Fixture::new();
    // If history Sync is active...
    fixture.sync_service.set_selected_types(true, true);

    // ...the result is true if both web history queries return true...
    fixture
        .history_service
        .web_and_app_activity_enabled
        .set(true);
    fixture
        .history_service
        .other_forms_of_browsing_history_present
        .set(true);
    fixture.expect_popup_result(true);

    // ...but not otherwise.
    fixture
        .history_service
        .other_forms_of_browsing_history_present
        .set(false);
    fixture.expect_popup_result(false);

    fixture
        .history_service
        .web_and_app_activity_enabled
        .set(false);
    fixture.expect_popup_result(false);

    fixture
        .history_service
        .other_forms_of_browsing_history_present
        .set(true);
    fixture.expect_popup_result(false);

    // Invalid responses from the web history are interpreted as false.
    fixture
        .history_service
        .web_and_app_activity_enabled
        .set(true);
    fixture
        .history_service
        .other_forms_of_browsing_history_present
        .set(true);
    fixture
        .history_service
        .setup_fake_response(true, HTTP_INTERNAL_SERVER_ERROR);
    fixture.expect_popup_result(false);

    fixture.history_service.setup_fake_response(false, HTTP_OK);
    fixture.expect_popup_result(false);
}
