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

    /// Called when the dialog is closed. The returned call runs, in the order
    /// of C++: the waiting consent callback with `false` (if there is one),
    /// then the histogram and the removal of the state. The state is still
    /// there while the callback runs. The caller runs the call after the
    /// borrow of the singleton has ended. `None` if the WebUI is not tracked.
    pub fn on_dialog_closed(&mut self, web_ui: &dyn WebUI) -> PendingCall {
        let key = key_of(web_ui);
        let state = self.state_tracker.get_mut(&key)?;
        let callback = state.consent_logged_callback.take();
        Some(Box::new(move || {
            if let Some(callback) = callback {
                callback(false);
            }
            with_instance(|tracker| tracker.finish_dialog_close(key));
        }))
    }

    /// The end of `OnDialogClosed`: records the histogram of the flow result
    /// and removes the state.
    fn finish_dialog_close(&mut self, key: usize) {
        if let Some(state) = self.state_tracker.remove(&key) {
            let histogram_name = if state.is_onboarding {
                ONBOARDING_FLOW_RESULT
            } else {
                IN_SESSION_FLOW_RESULT
            };
            crate::uma::record(histogram_name, state.flow_result as i64);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::{List, Value};
    use content_public_s2::bindings_policy::BindingsPolicySet;
    use content_public_s7::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
    use content_public_s7::web_ui::MessageCallback;
    use content_public_s7::web_ui_message_handler::WebUIMessageHandler;
    use std::rc::Rc;
    use url_s2::gurl::GURL;

    /// A WebUI with no frame and no controller. The tracker only uses its address.
    #[derive(Default)]
    struct FakeWebUi {
        title: Vec<u16>,
        schemes: Vec<String>,
        handlers: Vec<Box<dyn WebUIMessageHandler>>,
    }

    impl WebUI for FakeWebUi {
        fn get_web_contents(&self) -> Option<&dyn WebContentsRef> {
            None
        }

        fn get_controller(&self) -> Option<&dyn WebUIController> {
            None
        }

        fn set_controller(&mut self, _controller: Box<dyn WebUIController>) {}

        fn get_render_frame_host(&self) -> Option<&dyn RenderFrameHost> {
            None
        }

        fn get_device_scale_factor(&self) -> f32 {
            1.0
        }

        fn get_overridden_title(&self) -> &[u16] {
            &self.title
        }

        fn override_title(&mut self, title: &[u16]) {
            self.title = title.to_vec();
        }

        fn get_bindings(&self) -> BindingsPolicySet {
            BindingsPolicySet::default()
        }

        fn set_bindings(&mut self, _bindings: BindingsPolicySet) {}

        fn get_requestable_schemes(&self) -> &[String] {
            &self.schemes
        }

        fn add_requestable_scheme(&mut self, scheme: &str) {
            self.schemes.push(scheme.to_owned());
        }

        fn add_message_handler(&mut self, handler: Box<dyn WebUIMessageHandler>) {
            self.handlers.push(handler);
        }

        fn register_message_callback(&mut self, _message: &str, _callback: MessageCallback) {}

        fn process_web_ui_message(&mut self, _source_url: &GURL, _message: &str, _args: List) {}

        fn can_call_javascript(&self) -> bool {
            true
        }

        fn call_javascript_function_unsafe(&mut self, _function_name: &str, _args: &[Value]) {}

        fn get_handlers_for_testing(&mut self) -> &mut Vec<Box<dyn WebUIMessageHandler>> {
            &mut self.handlers
        }
    }

    #[test]
    fn closing_runs_the_consent_callback_before_the_histogram_and_the_removal() {
        let web_ui = Rc::new(FakeWebUi::default());
        let probe = web_ui.clone();
        let outcome = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        with_instance(|t| t.on_dialog_created(&*web_ui, true));
        let pending = with_instance(|t| {
            t.set_edu_consent_callback(
                &*web_ui,
                "child@example.com",
                Box::new(move |success| {
                    // The state is still there, and its result can still change.
                    let tracked =
                        with_instance(|t| t.get_info_for_web_ui_for_test(&*probe).is_some());
                    with_instance(|t| t.on_web_ui_state_changed(&*probe, FlowResult::Error));
                    *sink.borrow_mut() = Some((success, tracked));
                }),
            )
        });
        assert!(pending.is_none());

        with_instance(|t| t.on_web_ui_state_changed(&*web_ui, FlowResult::AccountAdded));
        let Some(call) = with_instance(|t| t.on_dialog_closed(&*web_ui)) else {
            panic!("the dialog is tracked");
        };
        assert_eq!(crate::uma::histograms().total(ONBOARDING_FLOW_RESULT), 0);

        call();
        assert_eq!(*outcome.borrow(), Some((false, true)));
        // The histogram has the result that the callback set.
        assert_eq!(
            crate::uma::histograms().samples(ONBOARDING_FLOW_RESULT),
            vec![FlowResult::Error as i64]
        );
        assert!(with_instance(|t| t
            .get_info_for_web_ui_for_test(&*web_ui)
            .is_none()));
    }

    #[test]
    fn closing_without_a_waiting_callback_records_and_removes_the_state() {
        let web_ui = FakeWebUi::default();
        with_instance(|t| t.on_dialog_created(&web_ui, false));
        with_instance(|t| t.on_web_ui_state_changed(&web_ui, FlowResult::ConsentValid));
        let Some(call) = with_instance(|t| t.on_dialog_closed(&web_ui)) else {
            panic!("the dialog is tracked");
        };
        call();
        assert_eq!(
            crate::uma::histograms().samples(IN_SESSION_FLOW_RESULT),
            vec![FlowResult::ConsentValid as i64]
        );
        assert!(with_instance(|t| t
            .get_info_for_web_ui_for_test(&web_ui)
            .is_none()));
        assert!(with_instance(|t| t.on_dialog_closed(&web_ui)).is_none());
    }
}
