// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fake account preview service of the tests of the account list. It
//! keeps the preferred account for sign-in that a test sets, and has no other
//! preview data, as the `TestAccountPreviewDataService` of the C++ tests.

use std::cell::RefCell;

use chromium_base::time::TimeDelta;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_metrics_s2::account_preview_data::AccountPreviewData;
use components_metrics_s2::account_preview_data_service::{
    AccountPreviewDataService, AccountPreviewPreference, PreferredDeviceInfo,
};
use google_apis_gaia_s1::gaia_id::GaiaId;

/// The preview service, with one preferred account for sign-in.
#[derive(Default)]
pub struct TestAccountPreviewDataService {
    preferred_for_signin: RefCell<Option<AccountPreviewPreference>>,
}

impl TestAccountPreviewDataService {
    /// `SetPreferredAccountForSignin`.
    pub fn set_preferred_account_for_signin(&self, gaia_id: GaiaId) {
        *self.preferred_for_signin.borrow_mut() = Some(AccountPreviewPreference {
            gaia_id,
            preferred_data_types: Vec::new(),
            other_device_info: PreferredDeviceInfo::default(),
        });
    }
}

impl KeyedService for TestAccountPreviewDataService {}

impl AccountPreviewDataService for TestAccountPreviewDataService {
    fn get_preferred_account_for_signin(&self) -> Option<AccountPreviewPreference> {
        self.preferred_for_signin.borrow().clone()
    }

    fn get_preferred_account_for_switching(&self) -> Option<AccountPreviewPreference> {
        None
    }

    fn get_preferred_account_for_switching_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
        _timeout: TimeDelta,
    ) {
        callback(None);
    }

    fn get_best_cross_device_account_when_ready(
        &self,
        callback: Box<dyn FnOnce(Option<GaiaId>)>,
        _timeout: TimeDelta,
    ) {
        callback(None);
    }

    fn get_preview_preference_for_account(
        &self,
        _gaia_id: &GaiaId,
        callback: Box<dyn FnOnce(Option<AccountPreviewPreference>)>,
    ) {
        callback(None);
    }

    fn get_preview_data_for_account(
        &self,
        _gaia_id: &GaiaId,
        callback: Box<dyn FnOnce(Option<AccountPreviewData>)>,
    ) {
        callback(None);
    }
}
