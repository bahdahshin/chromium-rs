// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/browser_tabs_model_controller_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s10::browser_tabs_model_provider::{BrowserTabsModelProvider, Observer};
use chromeos_ash_s8::phonehub::browser_tabs_model::BrowserTabMetadata;
use chromeos_ash_s8::phonehub::mutable_phone_model::MutablePhoneModel;
use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};

use super::BrowserTabsModelController;
use crate::test_support::FakeMultiDeviceSetupClient;
use ui_gfx_s1::image::Image;

/// `FakeBrowserTabsModelProvider`. The tests push the browser tabs with
/// `notify_browser_tabs_updated`.
#[derive(Default)]
struct FakeBrowserTabsModelProvider {
    observers: ObserverList<dyn Observer>,
    is_browser_tab_sync_enabled: Cell<bool>,
}

impl FakeBrowserTabsModelProvider {
    fn notify_browser_tabs_updated(&self, is_sync_enabled: bool, metadata: &[BrowserTabMetadata]) {
        self.is_browser_tab_sync_enabled.set(is_sync_enabled);
        self.observers
            .notify(|observer| observer.on_browser_tabs_updated(is_sync_enabled, metadata));
    }
}

impl BrowserTabsModelProvider for FakeBrowserTabsModelProvider {
    fn observer_list(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    /// The tests do not refresh the tabs.
    fn trigger_refresh(&self) {}

    fn is_browser_tab_sync_enabled(&self) -> bool {
        self.is_browser_tab_sync_enabled.get()
    }
}

/// `CreateFakeBrowserTabMetadata`: the first fake tab, accessed four seconds after
/// the Unix epoch, with no favicon.
fn create_fake_browser_tab_metadata() -> BrowserTabMetadata {
    BrowserTabMetadata::new(
        url_parse_s1::gurl("https://www.example.com/tab1"),
        "Tab 1".to_owned(),
        Time::from_time_t(4),
        Image::default(),
    )
}

#[test]
fn mutable_phone_model_properly_set() {
    let setup_client = Rc::new(FakeMultiDeviceSetupClient::new());
    let provider = Rc::new(FakeBrowserTabsModelProvider::default());
    let phone_model = Rc::new(MutablePhoneModel::new());
    let _controller = BrowserTabsModelController::new(
        setup_client.clone(),
        provider.clone(),
        phone_model.clone(),
    );

    // The MutablePhoneModel is not updated while task continuation is disabled.
    setup_client.set_feature_state(
        Feature::kPhoneHubTaskContinuation,
        FeatureState::kDisabledByUser,
    );
    provider.notify_browser_tabs_updated(true, &[create_fake_browser_tab_metadata()]);
    assert!(phone_model.browser_tabs_model().is_none());

    // The MutablePhoneModel is updated when task continuation is enabled.
    setup_client.set_feature_state(
        Feature::kPhoneHubTaskContinuation,
        FeatureState::kEnabledByUser,
    );
    let model = phone_model
        .browser_tabs_model()
        .expect("a browser tabs model");
    assert!(model.is_tab_sync_enabled());
    assert_eq!(1, model.most_recent_tabs().len());
}
