// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/onboarding_ui_tracker_impl_unittest.cc`.
//!
//! The C++ `RegisterPrefs` call of `SetUp` is repeated here by hand, because the
//! pref service of these tests takes a [`PrefRegistry`], and the crate's
//! `register_prefs` takes a `PrefRegistrySimple`, which does not give one.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s26::onboarding_ui_tracker::{OnboardingUiObserver, OnboardingUiTracker};
use chromeos_ash_s5::phonehub::pref_names::HIDE_ONBOARDING_UI;
use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
use chromium_base::value::Value;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s2::pref_service::PrefService;

use super::OnboardingUiTrackerImpl;
use crate::test_support::{
    make_pref_service, FakeFeatureStatusProvider, FakeMultiDeviceSetupClient,
};

/// `FakeObserver`.
#[derive(Default)]
struct FakeObserver {
    num_calls: Cell<usize>,
}

impl OnboardingUiObserver for FakeObserver {
    fn on_should_show_onboarding_ui_changed(&self) {
        self.num_calls.set(self.num_calls.get() + 1);
    }
}

struct Harness {
    pref_service: Rc<PrefService>,
    provider: Rc<FakeFeatureStatusProvider>,
    setup_client: Rc<FakeMultiDeviceSetupClient>,
    dialog_shown_count: Rc<Cell<usize>>,
    observer: Rc<FakeObserver>,
    tracker: OnboardingUiTrackerImpl,
}

impl Harness {
    /// `OnboardingUiTrackerImplTest::SetUp`.
    fn new() -> Self {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            HIDE_ONBOARDING_UI,
            Value::Bool(false),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        let pref_service = make_pref_service(registry);
        let provider = Rc::new(FakeFeatureStatusProvider::new(
            FeatureStatus::NotEligibleForFeature,
        ));
        let setup_client = Rc::new(FakeMultiDeviceSetupClient::new());
        let dialog_shown_count = Rc::new(Cell::new(0));
        let dialog_counter = dialog_shown_count.clone();
        let tracker = OnboardingUiTrackerImpl::new(
            pref_service.clone(),
            provider.clone(),
            setup_client.clone(),
            Box::new(move || dialog_counter.set(dialog_counter.get() + 1)),
        );
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn: Rc<dyn OnboardingUiObserver> = observer.clone();
        tracker.add_observer(&observer_dyn);
        Self {
            pref_service,
            provider,
            setup_client,
            dialog_shown_count,
            observer,
            tracker,
        }
    }

    fn set_status(&self, status: FeatureStatus) {
        self.provider.set_status(status);
    }

    fn set_feature_state(&self, feature: Feature, state: FeatureState) {
        self.setup_client.set_feature_state(feature, state);
    }

    fn dismiss_setup_ui(&mut self) {
        self.tracker.dismiss_setup_ui();
    }

    fn should_show_onboarding_ui(&self) -> bool {
        self.tracker.should_show_onboarding_ui()
    }

    fn handle_get_started(&mut self) {
        self.tracker
            .handle_get_started(/*is_icon_clicked_when_nudge_visible=*/ false);
    }

    fn invoke_pending_set_feature_enabled_state_callback(&self, expected_enabled: bool) {
        self.setup_client
            .invoke_pending_set_feature_enabled_state_callback(
                Feature::kPhoneHub,
                expected_enabled,
                None,
                true,
            );
    }

    fn observer_call_count(&self) -> usize {
        self.observer.num_calls.get()
    }

    fn dialog_shown_count(&self) -> usize {
        self.dialog_shown_count.get()
    }
}

#[test]
fn should_show_ui_when_eligible_phone_but_not_setup() {
    let mut h = Harness::new();
    h.set_status(FeatureStatus::NotEligibleForFeature);
    assert_eq!(0, h.observer_call_count());

    h.set_status(FeatureStatus::EligiblePhoneButNotSetUp);
    assert_eq!(1, h.observer_call_count());
    assert!(h.should_show_onboarding_ui());

    // The user clicks the get started button.
    assert_eq!(0, h.dialog_shown_count());
    h.handle_get_started();
    assert_eq!(1, h.dialog_shown_count());
    assert_eq!(1, h.observer_call_count());

    // The user dismisses the setup flow. After dismissal, the UI is not shown.
    h.dismiss_setup_ui();
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());

    // The user clicks the get started button a second time. It still opens.
    assert_eq!(1, h.dialog_shown_count());
    h.handle_get_started();
    assert_eq!(2, h.dialog_shown_count());
    assert_eq!(2, h.observer_call_count());

    // The user dismisses the setup flow a second time.
    h.dismiss_setup_ui();
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());
}

#[test]
fn should_show_ui_when_disabled() {
    let mut h = Harness::new();
    h.set_status(FeatureStatus::NotEligibleForFeature);
    assert_eq!(0, h.observer_call_count());

    h.set_status(FeatureStatus::Disabled);
    assert_eq!(1, h.observer_call_count());
    assert!(h.should_show_onboarding_ui());

    // The user clicks the get started button.
    h.handle_get_started();
    h.invoke_pending_set_feature_enabled_state_callback(true);
    assert_eq!(1, h.observer_call_count());

    // The user dismisses the setup flow. After dismissal, the UI is not shown.
    h.dismiss_setup_ui();
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());

    // The user clicks the get started button a second time. It still opens.
    h.handle_get_started();
    h.invoke_pending_set_feature_enabled_state_callback(true);
    assert_eq!(2, h.observer_call_count());

    // The user dismisses the setup flow a second time.
    h.dismiss_setup_ui();
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());
}

#[test]
fn hide_ui_when_feature_is_enabled() {
    let h = Harness::new();
    h.set_status(FeatureStatus::NotEligibleForFeature);
    assert_eq!(0, h.observer_call_count());

    h.set_status(FeatureStatus::Disabled);
    assert_eq!(1, h.observer_call_count());
    assert!(h.should_show_onboarding_ui());

    // The feature is disabled by the user. The onboarding UI is still displayed.
    h.set_feature_state(Feature::kPhoneHub, FeatureState::kDisabledByUser);
    assert_eq!(1, h.observer_call_count());
    assert!(h.should_show_onboarding_ui());

    // The feature is enabled. The onboarding UI is no longer displayed.
    h.set_feature_state(Feature::kPhoneHub, FeatureState::kEnabledByUser);
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());

    // The feature is disabled again. The onboarding UI stays hidden.
    h.set_feature_state(Feature::kPhoneHub, FeatureState::kDisabledByUser);
    assert_eq!(2, h.observer_call_count());
    assert!(!h.should_show_onboarding_ui());
    assert!(h.pref_service.get_boolean(HIDE_ONBOARDING_UI));
}
