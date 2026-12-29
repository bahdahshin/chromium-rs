// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/browser_tabs_model_controller.{h,cc}`.
//!
//! The C++ `ScopedObservation`s are the `Drop` of this type. The observers hold
//! a `Weak` reference to the state.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s10::browser_tabs_model_provider::{
    BrowserTabsModelProvider, Observer as BrowserTabsObserver,
};
use chromeos_ash_s16::multidevice_setup_client::{
    FeatureStatesMap, MultiDeviceSetupClient, MultiDeviceSetupClientObserver,
};
use chromeos_ash_s8::phonehub::browser_tabs_model::{BrowserTabMetadata, BrowserTabsModel};
use chromeos_ash_s8::phonehub::mutable_phone_model::MutablePhoneModel;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};

/// The state of the controller, which the observers reach through a `Weak`.
struct Inner {
    /// `multidevice_setup_client_`.
    multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
    /// `cached_model_`.
    cached_model: RefCell<BrowserTabsModel>,
    /// `mutable_phone_model_`.
    mutable_phone_model: Rc<MutablePhoneModel>,
}

impl Inner {
    /// `UpdateBrowserTabsModel`: sets the model of the phone to the cached
    /// model when the user has enabled task continuation, and to `None`
    /// otherwise.
    fn update_browser_tabs_model(&self) {
        let feature_state = self
            .multidevice_setup_client
            .get_feature_state(Feature::kPhoneHubTaskContinuation);
        if feature_state == FeatureState::kEnabledByUser {
            self.mutable_phone_model
                .set_browser_tabs_model(Some(self.cached_model.borrow().clone()));
        } else {
            self.mutable_phone_model.set_browser_tabs_model(None);
        }
    }
}

/// Observes the browser tabs model provider.
struct BrowserTabsAdapter(Weak<Inner>);

impl BrowserTabsObserver for BrowserTabsAdapter {
    /// `OnBrowserTabsUpdated`: caches the new model, then updates the phone.
    fn on_browser_tabs_updated(
        &self,
        is_sync_enabled: bool,
        browser_tabs_metadata: &[BrowserTabMetadata],
    ) {
        if let Some(inner) = self.0.upgrade() {
            *inner.cached_model.borrow_mut() =
                BrowserTabsModel::new(is_sync_enabled, browser_tabs_metadata.to_vec());
            inner.update_browser_tabs_model();
        }
    }
}

/// Observes the setup client.
struct SetupClientAdapter(Weak<Inner>);

impl MultiDeviceSetupClientObserver for SetupClientAdapter {
    /// `OnFeatureStatesChanged`: updates the phone with the current state.
    fn on_feature_states_changed(&self, _feature_states_map: &FeatureStatesMap) {
        if let Some(inner) = self.0.upgrade() {
            inner.update_browser_tabs_model();
        }
    }
}

/// `ash::phonehub::BrowserTabsModelController`.
pub struct BrowserTabsModelController {
    inner: Rc<Inner>,
    /// The observer of the browser tabs model provider, kept to remove it.
    browser_tabs_observer: Rc<dyn BrowserTabsObserver>,
    /// The provider, kept to remove the observer.
    browser_tabs_model_provider: Rc<dyn BrowserTabsModelProvider>,
    /// The observer of the setup client, kept to remove it.
    setup_client_observer: Rc<dyn MultiDeviceSetupClientObserver>,
}

impl BrowserTabsModelController {
    /// `BrowserTabsModelController(multidevice_setup_client,
    /// browser_tabs_model_provider, mutable_phone_model)`.
    pub fn new(
        multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
        browser_tabs_model_provider: Rc<dyn BrowserTabsModelProvider>,
        mutable_phone_model: Rc<MutablePhoneModel>,
    ) -> Self {
        let inner = Rc::new(Inner {
            multidevice_setup_client: multidevice_setup_client.clone(),
            cached_model: RefCell::new(BrowserTabsModel::new(false, Vec::new())),
            mutable_phone_model,
        });

        let setup_client_observer: Rc<dyn MultiDeviceSetupClientObserver> =
            Rc::new(SetupClientAdapter(Rc::downgrade(&inner)));
        multidevice_setup_client.add_observer(&setup_client_observer);

        let browser_tabs_observer: Rc<dyn BrowserTabsObserver> =
            Rc::new(BrowserTabsAdapter(Rc::downgrade(&inner)));
        browser_tabs_model_provider.add_observer(&browser_tabs_observer);

        BrowserTabsModelController {
            inner,
            browser_tabs_observer,
            browser_tabs_model_provider,
            setup_client_observer,
        }
    }
}

impl Drop for BrowserTabsModelController {
    /// Ends the observations, as the `ScopedObservation`s do. The C++ members
    /// are destroyed in reverse order, so the provider is unobserved first.
    fn drop(&mut self) {
        self.browser_tabs_model_provider
            .remove_observer(&self.browser_tabs_observer);
        self.inner
            .multidevice_setup_client
            .remove_observer(&self.setup_client_observer);
    }
}

#[cfg(test)]
mod tests;
