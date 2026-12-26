// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/content/renderer/timing.{h,cc}`.
//!
//! The C++ records UMA histograms when a [`ScopedCallTimer`] goes out of scope.
//! Here the samples go to the histogram sink of the current thread, which is
//! returned by [`histograms`]. Each sample is the number of microseconds, as in
//! the C++ `UmaHistogramCustomMicrosecondsTimes`. The sink keeps every sample
//! and ignores the bucket limits of the C++ call.

use chromium_base::metrics::Histograms;
use chromium_base::time::{TimeDelta, TimeTicks};

use crate::autofill_clock::ticks_now as time_ticks_now;

thread_local! {
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histogram sink of the current thread. Clones share the same samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// `base::TimeTicks::IsHighResolution()`. On Linux the clock is always high
/// resolution (`base/time/time_now_posix.cc`).
fn time_ticks_is_high_resolution() -> bool {
    true
}

/// `autofill::CallTimerState::CallSite`: the caller that is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallSite {
    ApplyFieldsAction,
    BatchSelectOptionChange,
    ExtractForm,
    FocusedElementChanged,
    GetFormData,
    GetSubmittedForm,
    HandleCaretMovedInFormField,
    JavaScriptSetValue,
    NotifyPasswordManagerAboutClearedForm,
    OnProvisionallySaveForm,
    OnJavaScriptAutofillDetected,
    OnTextFieldValueChanged,
    QueryAutofillSuggestions,
    ShowSuggestionPopup,
    UpdateFormCache,
    UpdateLastInteractedElement,
    DidDispatchDomContentLoadedEvent,
    EmitFormIssuesToDevtools,
    ExtractForms,
    ExtractFormsAndNotifyPasswordAutofillAgent,
    OnDevToolsSessionConnectionChanged,
    FormWithEmailVerificationTokenSubmitted,
}

/// `autofill::CallTimerState`: the caller identifies itself with this struct.
/// All three fields are required, as the C++ `IsRequired()` defaults enforce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallTimerState {
    pub call_site: CallSite,
    pub last_autofill_agent_reset: TimeTicks,
    pub last_dom_content_loaded: TimeTicks,
}

/// `CallSiteToString()`.
fn call_site_to_string(call_site: CallSite) -> &'static str {
    match call_site {
        CallSite::ApplyFieldsAction => "ApplyFieldsAction",
        CallSite::BatchSelectOptionChange => "BatchSelectOptionChange",
        CallSite::ExtractForm => "ExtractForm",
        CallSite::FocusedElementChanged => "FocusedElementChanged",
        CallSite::GetFormData => "GetFormData",
        CallSite::GetSubmittedForm => "GetSubmittedForm",
        CallSite::HandleCaretMovedInFormField => "HandleCaretMovedInFormField",
        CallSite::JavaScriptSetValue => "JavaScriptSetValue",
        CallSite::NotifyPasswordManagerAboutClearedForm => "NotifyPasswordManagerAboutClearedForm",
        CallSite::OnDevToolsSessionConnectionChanged => "OnDevToolsSessionConnectionChanged",
        CallSite::OnProvisionallySaveForm => "OnProvisionallySaveForm",
        CallSite::OnJavaScriptAutofillDetected => "OnJavaScriptAutofillDetected",
        CallSite::OnTextFieldValueChanged => "OnTextFieldValueChanged",
        CallSite::QueryAutofillSuggestions => "QueryAutofillSuggestions",
        CallSite::ShowSuggestionPopup => "ShowSuggestionPopup",
        CallSite::UpdateFormCache => "UpdateFormCache",
        CallSite::UpdateLastInteractedElement => "UpdateLastInteractedElement",
        CallSite::DidDispatchDomContentLoadedEvent => "DidDispatchDomContentLoadedEvent",
        CallSite::EmitFormIssuesToDevtools => "EmitFormIssuesToDevtools",
        CallSite::ExtractForms => "ExtractForms",
        CallSite::ExtractFormsAndNotifyPasswordAutofillAgent => {
            "ExtractFormsAndNotifyPasswordAutofillAgent"
        }
        CallSite::FormWithEmailVerificationTokenSubmitted => {
            "FormWithEmailVerificationTokenSubmitted"
        }
    }
}

/// `autofill::ScopedCallTimer`. Emits UMA metrics once it goes out of scope.
///
/// It emits two types of metrics:
/// - The duration of the object's scope.
/// - The interval from the last AutofillAgent reset and the last
///   DOMContentLoaded event (as per `state`) until the end of the timer's scope.
///
/// The metric names are built from `name` and the call site.
#[must_use]
pub struct ScopedCallTimer<'a> {
    state: CallTimerState,
    name: &'a str,
    before: TimeTicks,
}

impl<'a> ScopedCallTimer<'a> {
    /// The C++ constructor. `before` is taken now, as the C++ member
    /// initializer does.
    pub fn new(name: &'a str, state: CallTimerState) -> Self {
        Self {
            state,
            name,
            before: time_ticks_now(),
        }
    }
}

/// Records one sample in microseconds, as `UmaHistogramCustomMicrosecondsTimes`.
fn record_micros(name: &str, value: TimeDelta) {
    histograms().record(name, value.in_micros());
}

impl Drop for ScopedCallTimer<'_> {
    /// The C++ destructor.
    fn drop(&mut self) {
        if !time_ticks_is_high_resolution() {
            return;
        }
        let after = time_ticks_now();
        let call_site = call_site_to_string(self.state.call_site);

        {
            // Emit the duration of the timer's scope.
            let record = |value: TimeDelta, suffix: &str| {
                let name = if suffix.is_empty() {
                    format!("Autofill.TimingPrecise.{}", self.name)
                } else {
                    format!("Autofill.TimingPrecise.{}.{}", self.name, suffix)
                };
                record_micros(&name, value);
            };
            record(after - self.before, "");
            record(after - self.before, call_site);
        }

        {
            // Emit the interval metrics from `state_.last_*` until the end of
            // the timer's scope.
            let record = |value: TimeDelta, suffix: &str| {
                debug_assert!(!suffix.is_empty());
                let name = format!(
                    "Autofill.TimingInterval.{}.{}.{}",
                    self.name, call_site, suffix
                );
                record_micros(&name, value);
            };
            record(
                after - self.state.last_autofill_agent_reset,
                "AutofillAgentReset",
            );
            record(
                after - self.state.last_dom_content_loaded,
                "DOMContentLoaded",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_precise_and_interval_metrics() {
        let state = CallTimerState {
            call_site: CallSite::ExtractForm,
            last_autofill_agent_reset: TimeTicks::default(),
            last_dom_content_loaded: TimeTicks::default(),
        };
        {
            let _timer = ScopedCallTimer::new("Test", state);
        }
        let sink = histograms();
        assert_eq!(1, sink.total("Autofill.TimingPrecise.Test"));
        assert_eq!(1, sink.total("Autofill.TimingPrecise.Test.ExtractForm"));
        assert_eq!(
            1,
            sink.total("Autofill.TimingInterval.Test.ExtractForm.AutofillAgentReset")
        );
        assert_eq!(
            1,
            sink.total("Autofill.TimingInterval.Test.ExtractForm.DOMContentLoaded")
        );
    }

    #[test]
    fn call_site_names() {
        assert_eq!("ExtractForm", call_site_to_string(CallSite::ExtractForm));
        assert_eq!(
            "FormWithEmailVerificationTokenSubmitted",
            call_site_to_string(CallSite::FormWithEmailVerificationTokenSubmitted)
        );
    }
}
