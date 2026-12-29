// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/onboarding_ui_tracker_impl.{h,cc}`.
//!
//! The C++ `ScopedObservation`s are the `Drop` of this type, which removes its
//! observers from the feature status provider and from the setup client. The
//! observers hold a `Weak` reference to the state, as the C++ observers are
//! not owned by the providers.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s16::multidevice_setup_client::{
    FeatureStatesMap, MultiDeviceSetupClient, MultiDeviceSetupClientObserver,
};
use chromeos_ash_s21::feature_status_provider::{FeatureStatusObserver, FeatureStatusProvider};
use chromeos_ash_s26::onboarding_ui_tracker::{OnboardingUiObserver, OnboardingUiTracker};
use chromeos_ash_s5::phonehub::pref_names::HIDE_ONBOARDING_UI;
use chromeos_ash_s8::phonehub::feature_status::FeatureStatus;
use chromeos_ash_s8::phonehub::util::histogram_util::{
    log_feature_opt_in_entry_point, log_multi_device_setup_dialog_entry_point,
    MultiDeviceSetupDialogEntrypoint, OptInEntryPoint,
};
use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s2::pref_service::PrefService;

/// `OnboardingUiTrackerImpl::RegisterPrefs`: registers `kHideOnboardingUi`,
/// which is `false` by default.
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(HIDE_ONBOARDING_UI, false, NO_REGISTRATION_FLAGS);
}

/// The state of the tracker, which the observers reach through a `Weak`.
struct Inner {
    /// `pref_service_`.
    pref_service: Rc<PrefService>,
    /// `feature_status_provider_`.
    feature_status_provider: Rc<dyn FeatureStatusProvider>,
    /// `multidevice_setup_client_`.
    multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
    /// `should_show_onboarding_ui_`.
    should_show_onboarding_ui: Cell<bool>,
    /// `show_multidevice_setup_dialog_callback_`.
    show_multidevice_setup_dialog_callback: Box<dyn Fn()>,
    /// The observers of the tracker, from `OnboardingUiTracker`.
    observers: ObserverList<dyn OnboardingUiObserver>,
    /// The observer that the feature status provider calls.
    feature_status_observer: RefCell<Option<Rc<dyn FeatureStatusObserver>>>,
    /// The observer that the setup client calls.
    setup_client_observer: RefCell<Option<Rc<dyn MultiDeviceSetupClientObserver>>>,
}

impl Inner {
    /// `ComputeShouldShowOnboardingUi`.
    fn compute_should_show_onboarding_ui(&self) -> bool {
        let status = self.feature_status_provider.get_status();
        if status == FeatureStatus::EligiblePhoneButNotSetUp || status == FeatureStatus::Disabled {
            return !self.pref_service.get_boolean(HIDE_ONBOARDING_UI);
        }
        false
    }

    /// `UpdateShouldShowOnboardingUi`: notifies the observers when the value
    /// changes.
    fn update_should_show_onboarding_ui(&self) {
        let should_show = self.compute_should_show_onboarding_ui();
        if self.should_show_onboarding_ui.get() == should_show {
            return;
        }
        self.should_show_onboarding_ui.set(should_show);
        self.observers
            .notify(|observer| observer.on_should_show_onboarding_ui_changed());
    }
}

/// Observes the feature status provider, through a `Weak` reference.
struct FeatureStatusAdapter(Weak<Inner>);

impl FeatureStatusObserver for FeatureStatusAdapter {
    /// `OnFeatureStatusChanged`.
    fn on_feature_status_changed(&self) {
        if let Some(inner) = self.0.upgrade() {
            inner.update_should_show_onboarding_ui();
        }
    }
}

/// Observes the setup client, through a `Weak` reference.
struct SetupClientAdapter(Weak<Inner>);

impl MultiDeviceSetupClientObserver for SetupClientAdapter {
    /// `OnFeatureStatesChanged`. A map without an entry for `kPhoneHub` is ignored.
    fn on_feature_states_changed(&self, feature_states_map: &FeatureStatesMap) {
        let Some(inner) = self.0.upgrade() else {
            return;
        };
        let Some(&phonehub_state) = feature_states_map.get(&Feature::kPhoneHub) else {
            return;
        };
        // User has gone through the onboarding process, prevent the UI from
        // displaying again.
        if phonehub_state == FeatureState::kEnabledByUser {
            inner.pref_service.set_boolean(HIDE_ONBOARDING_UI, true);
            inner.update_should_show_onboarding_ui();
        }
    }
}

/// `ash::phonehub::OnboardingUiTrackerImpl`.
pub struct OnboardingUiTrackerImpl {
    inner: Rc<Inner>,
}

impl OnboardingUiTrackerImpl {
    /// `OnboardingUiTrackerImpl(pref_service, feature_status_provider,
    /// multidevice_setup_client, show_multidevice_setup_dialog_callback)`.
    pub fn new(
        pref_service: Rc<PrefService>,
        feature_status_provider: Rc<dyn FeatureStatusProvider>,
        multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
        show_multidevice_setup_dialog_callback: Box<dyn Fn()>,
    ) -> Self {
        let inner = Rc::new(Inner {
            pref_service,
            feature_status_provider,
            multidevice_setup_client,
            should_show_onboarding_ui: Cell::new(false),
            show_multidevice_setup_dialog_callback,
            observers: ObserverList::default(),
            feature_status_observer: RefCell::new(None),
            setup_client_observer: RefCell::new(None),
        });

        let status_observer: Rc<dyn FeatureStatusObserver> =
            Rc::new(FeatureStatusAdapter(Rc::downgrade(&inner)));
        inner.feature_status_provider.add_observer(&status_observer);
        *inner.feature_status_observer.borrow_mut() = Some(status_observer);

        let client_observer: Rc<dyn MultiDeviceSetupClientObserver> =
            Rc::new(SetupClientAdapter(Rc::downgrade(&inner)));
        inner
            .multidevice_setup_client
            .add_observer(&client_observer);
        *inner.setup_client_observer.borrow_mut() = Some(client_observer);

        let should_show = inner.compute_should_show_onboarding_ui();
        inner.should_show_onboarding_ui.set(should_show);
        OnboardingUiTrackerImpl { inner }
    }
}

impl Drop for OnboardingUiTrackerImpl {
    /// Ends the observations, as the `ScopedObservation`s do.
    fn drop(&mut self) {
        if let Some(observer) = self.inner.feature_status_observer.borrow_mut().take() {
            self.inner
                .feature_status_provider
                .remove_observer(&observer);
        }
        if let Some(observer) = self.inner.setup_client_observer.borrow_mut().take() {
            self.inner
                .multidevice_setup_client
                .remove_observer(&observer);
        }
    }
}

impl OnboardingUiTracker for OnboardingUiTrackerImpl {
    fn observer_list(&self) -> &ObserverList<dyn OnboardingUiObserver> {
        &self.inner.observers
    }

    /// `ShouldShowOnboardingUi`.
    fn should_show_onboarding_ui(&self) -> bool {
        self.inner.should_show_onboarding_ui.get()
    }

    /// `DismissSetupUi`: hides the onboarding UI from now on.
    fn dismiss_setup_ui(&mut self) {
        self.inner
            .pref_service
            .set_boolean(HIDE_ONBOARDING_UI, true);
        self.inner.update_should_show_onboarding_ui();
    }

    /// `HandleGetStarted`.
    fn handle_get_started(&mut self, is_icon_clicked_when_nudge_visible: bool) {
        let status = self.inner.feature_status_provider.get_status();

        // The user is not opted into Better Together yet.
        if status == FeatureStatus::EligiblePhoneButNotSetUp {
            (self.inner.show_multidevice_setup_dialog_callback)();
            if is_icon_clicked_when_nudge_visible {
                log_multi_device_setup_dialog_entry_point(
                    MultiDeviceSetupDialogEntrypoint::PhoneHubBubbleAferNudge,
                );
            } else {
                log_multi_device_setup_dialog_entry_point(
                    MultiDeviceSetupDialogEntrypoint::PhoneHubBubble,
                );
            }
            return;
        }

        // The user is already opted into Better Together, but not Phone Hub.
        if status == FeatureStatus::Disabled {
            self.inner
                .multidevice_setup_client
                .set_feature_enabled_state(
                    Feature::kPhoneHub,
                    true,
                    None,
                    Box::new(|_success: bool| {}),
                );
            log_feature_opt_in_entry_point(OptInEntryPoint::OnboardingFlow);
        }
        // Any other state is only logged in the C++ (`LOG(ERROR)`). This port
        // does not write logs.
    }
}

#[cfg(test)]
mod tests;
