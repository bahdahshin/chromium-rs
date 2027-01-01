// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/edu_coexistence/edu_coexistence_state_tracker.h`
//! and `.cc`.
//!
//! `Get()` is a thread-local singleton: use [`with_instance`]. Methods that
//! C++ calls a callback return the call as a closure. The caller runs it after
//! the borrow of the singleton has ended, so the callback may use the tracker.

use content_public_s7::web_ui::WebUI;
use std::cell::RefCell;
use std::collections::BTreeMap;

const IN_SESSION_FLOW_RESULT: &str = "AccountManager.EduCoexistenceV2.InSessionFlowResult";
const ONBOARDING_FLOW_RESULT: &str = "AccountManager.EduCoexistenceV2.OnboardingFlowResult";

/// A call that the caller runs after the tracker is no longer borrowed.
pub type PendingCall = Option<Box<dyn FnOnce()>>;

/// `EduCoexistenceStateTracker::FlowResult`. The values are recorded in a
/// histogram, so they keep their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum FlowResult {
    /// State when the webui first launches.
    Launched = 0,
    /// Received just before gaia login, and after the parental reauth if applicable.
    ConsentValid = 1,
    /// The user has entered the correct passwords and gaia authorizes the account.
    AccountAuthorized = 2,
    /// The parental consent has successfully been logged.
    ConsentLogged = 3,
    /// The edu account has successfully been added to AccountManager.
    AccountAdded = 4,
    /// An error has occurred and the error screen is showing.
    Error = 5,
    NumStates = 6,
}

/// `EduCoexistenceStateTracker::FlowState`.
pub struct FlowState {
    /// Whether the helper has been notified that parental consent has been logged.
    pub received_consent: bool,
    /// Whether the flow is used during onboarding or in the user session.
    pub is_onboarding: bool,
    /// The secondary edu account email being added to the device.
    pub email: String,
    /// Notifies the child signin helper to upsert the account when parental
    /// consent is received.
    pub consent_logged_callback: Option<Box<dyn FnOnce(bool)>>,
    /// The state of the flow.
    pub flow_result: FlowResult,
}

impl Default for FlowState {
    fn default() -> Self {
        Self {
            received_consent: false,
            is_onboarding: false,
            email: String::new(),
            consent_logged_callback: None,
            flow_result: FlowResult::Launched,
        }
    }
}

/// The key of a WebUI: its address, as C++ keys the map by pointer.
fn key_of(web_ui: &dyn WebUI) -> usize {
    std::ptr::from_ref(web_ui).cast::<()>() as usize
}

thread_local! {
    static INSTANCE: RefCell<EduCoexistenceStateTracker> =
        RefCell::new(EduCoexistenceStateTracker::default());
}

/// `EduCoexistenceStateTracker`: the state of each EduCoexistence dialog, by WebUI.
#[derive(Default)]
pub struct EduCoexistenceStateTracker {
    /// Maps each flow's WebUI to its state. There can be more than one WebUI,
    /// as the user can open the flow from a tab.
    state_tracker: BTreeMap<usize, FlowState>,
}

/// Calls `f` with the singleton of this thread, `EduCoexistenceStateTracker::Get()`.
pub fn with_instance<R>(f: impl FnOnce(&mut EduCoexistenceStateTracker) -> R) -> R {
    INSTANCE.with(|instance| f(&mut instance.borrow_mut()))
}

impl EduCoexistenceStateTracker {
    /// Called from the child signin helper to wait for the parental consent
    /// logged signal. `consent_logged_callback` is called when the signal is
    /// received, or right away if it was received already.
    pub fn set_edu_consent_callback(
        &mut self,
        web_ui: &dyn WebUI,
        account_email: &str,
        consent_logged_callback: Box<dyn FnOnce(bool)>,
    ) -> PendingCall {
        debug_assert!(self.state_tracker.contains_key(&key_of(web_ui)));
        let state = self.state_tracker.entry(key_of(web_ui)).or_default();
        if state.received_consent {
            assert_eq!(state.email, account_email);
            return Some(Box::new(move || consent_logged_callback(true)));
        }
        assert!(state.email.is_empty());
        state.email = account_email.to_owned();
        state.consent_logged_callback = Some(consent_logged_callback);
        None
    }

    /// Called when the dialog is closed. If the consent callback is still
    /// waiting, it is called with `false`, after the histogram is recorded and
    /// the state is removed.
    pub fn on_dialog_closed(&mut self, web_ui: &dyn WebUI) -> PendingCall {
        let state = self.state_tracker.remove(&key_of(web_ui))?;
        let histogram_name = if state.is_onboarding {
            ONBOARDING_FLOW_RESULT
        } else {
            IN_SESSION_FLOW_RESULT
        };
        crate::uma::record(histogram_name, state.flow_result as i64);
        let callback = state.consent_logged_callback?;
        Some(Box::new(move || callback(false)))
    }

    /// Called when the dialog is created. `is_onboarding` is true if the dialog
    /// is shown in OOBE or in an add person flow.
    pub fn on_dialog_created(&mut self, web_ui: &dyn WebUI, is_onboarding: bool) {
        let key = key_of(web_ui);
        assert!(!self.state_tracker.contains_key(&key));
        let state = self.state_tracker.entry(key).or_default();
        state.received_consent = false;
        state.flow_result = FlowResult::Launched;
        state.is_onboarding = is_onboarding;
    }

    /// Called when the parental consent signal has been logged. The callback
    /// of the helper is called with `true` if it is waiting, else the consent
    /// is remembered.
    pub fn on_consent_logged(&mut self, web_ui: &dyn WebUI, account_email: &str) -> PendingCall {
        let key = key_of(web_ui);
        assert!(self.state_tracker.contains_key(&key));
        // Update the webui state that consent was logged.
        self.on_web_ui_state_changed(web_ui, FlowResult::ConsentLogged);
        let state = self.state_tracker.entry(key).or_default();
        if let Some(callback) = state.consent_logged_callback.take() {
            assert_eq!(state.email, account_email);
            return Some(Box::new(move || callback(true)));
        }
        state.received_consent = true;
        state.email = account_email.to_owned();
        None
    }

    /// Called to record the progress of the flow.
    pub fn on_web_ui_state_changed(&mut self, web_ui: &dyn WebUI, result: FlowResult) {
        let state = self.state_tracker.get_mut(&key_of(web_ui));
        assert!(state.is_some());
        if let Some(state) = state {
            state.flow_result = result;
        }
    }

    /// `GetInfoForWebUIForTest`.
    pub fn get_info_for_web_ui_for_test(&self, web_ui: &dyn WebUI) -> Option<&FlowState> {
        self.state_tracker.get(&key_of(web_ui))
    }

    /// `GetInSessionHistogramNameForTest`.
    pub fn get_in_session_histogram_name_for_test(&self) -> &'static str {
        IN_SESSION_FLOW_RESULT
    }
}
