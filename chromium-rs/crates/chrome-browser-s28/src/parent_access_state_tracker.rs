// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/parent_access/parent_access_state_tracker.h`
//! and `.cc`.
//!
//! The C++ destructor records the flow result with `base::UmaHistogramEnumeration`.
//! Here the samples go into a [`Histograms`] that is passed to the constructor.

use chrome_browser_s19::parent_access_metrics_utils::{
    get_histogram_title_for_flow_type, FlowType, PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE,
};
use chromium_base::metrics::Histograms;

/// `ash::ParentAccessStateTracker::FlowResult`. The values are recorded in
/// histograms, and match the `ParentAccessFlowResult` enum of `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlowResult {
    /// User has opened the initial screen of the flow, if it exists.
    Initial = 0,
    /// User has reached the authentication screen.
    ParentAuthentication = 1,
    /// User has reached the approval screen.
    Approval = 2,
    /// State when parent grants access.
    AccessApproved = 3,
    /// State when parent declines access.
    AccessDeclined = 4,
    /// State where the error page is shown.
    Error = 5,
    /// State where parent has disabled permission requests.
    RequestsDisabled = 6,
}

impl FlowResult {
    /// `kNumStates`: the number of states, used as the histogram's boundary.
    pub const NUM_STATES: i64 = 7;
}

/// `ash::ParentAccessStateTracker`.
pub struct ParentAccessStateTracker {
    flow_result: FlowResult,
    flow_type: FlowType,
    histograms: Histograms,
}

impl ParentAccessStateTracker {
    /// `ParentAccessStateTracker(flow_type, is_disabled)`.
    ///
    /// # Panics
    ///
    /// Panics if `is_disabled` is set for a flow type that does not allow it, as
    /// the C++ `CHECK` does.
    pub fn new(flow_type: FlowType, is_disabled: bool, histograms: Histograms) -> Self {
        if is_disabled {
            assert!(
                is_disabled_state_allowed(flow_type),
                "ParentAccessStateTracker: disabled state not allowed for this flow"
            );
            return Self {
                flow_result: FlowResult::RequestsDisabled,
                flow_type,
                histograms,
            };
        }
        let flow_result = match flow_type {
            // Initialize flow result to kParentAuthentication for flows without
            // an initial screen.
            FlowType::WebsiteAccess => FlowResult::ParentAuthentication,
            FlowType::ExtensionAccess => FlowResult::Initial,
        };
        Self {
            flow_result,
            flow_type,
            histograms,
        }
    }

    /// `OnWebUiStateChanged()`.
    pub fn on_web_ui_state_changed(&mut self, result: FlowResult) {
        self.flow_result = result;
    }

    /// The flow result that is recorded when the tracker is destroyed.
    pub fn flow_result(&self) -> FlowResult {
        self.flow_result
    }
}

/// `IsDisabledStateAllowed()`.
fn is_disabled_state_allowed(flow_type: FlowType) -> bool {
    flow_type == FlowType::ExtensionAccess
}

impl Drop for ParentAccessStateTracker {
    /// The destructor records the flow result in the histogram of all flow
    /// types, and in the one of this flow type.
    fn drop(&mut self) {
        let all = get_histogram_title_for_flow_type(PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE, None);
        self.histograms.record(&all, self.flow_result as i64);
        let by_type = get_histogram_title_for_flow_type(
            PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE,
            Some(self.flow_type),
        );
        self.histograms.record(&by_type, self.flow_result as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_result_values_match_enums_xml() {
        assert_eq!(FlowResult::Initial as i64, 0);
        assert_eq!(FlowResult::ParentAuthentication as i64, 1);
        assert_eq!(FlowResult::Approval as i64, 2);
        assert_eq!(FlowResult::AccessApproved as i64, 3);
        assert_eq!(FlowResult::AccessDeclined as i64, 4);
        assert_eq!(FlowResult::Error as i64, 5);
        assert_eq!(FlowResult::RequestsDisabled as i64, 6);
        assert_eq!(FlowResult::NUM_STATES, 7);
    }

    #[test]
    fn initial_state_depends_on_the_flow_type() {
        let histograms = Histograms::default();
        let website =
            ParentAccessStateTracker::new(FlowType::WebsiteAccess, false, histograms.clone());
        assert_eq!(website.flow_result(), FlowResult::ParentAuthentication);
        let extension =
            ParentAccessStateTracker::new(FlowType::ExtensionAccess, false, histograms.clone());
        assert_eq!(extension.flow_result(), FlowResult::Initial);
        let disabled = ParentAccessStateTracker::new(FlowType::ExtensionAccess, true, histograms);
        assert_eq!(disabled.flow_result(), FlowResult::RequestsDisabled);
    }

    #[test]
    #[should_panic]
    fn disabled_state_is_refused_for_website_access() {
        let _ = ParentAccessStateTracker::new(FlowType::WebsiteAccess, true, Histograms::default());
    }

    #[test]
    fn drop_records_the_result_in_both_histograms() {
        let histograms = Histograms::default();
        {
            let mut tracker =
                ParentAccessStateTracker::new(FlowType::ExtensionAccess, false, histograms.clone());
            tracker.on_web_ui_state_changed(FlowResult::AccessApproved);
        }
        let all = get_histogram_title_for_flow_type(PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE, None);
        let by_type = get_histogram_title_for_flow_type(
            PARENT_ACCESS_FLOW_RESULT_HISTOGRAM_BASE,
            Some(FlowType::ExtensionAccess),
        );
        assert_eq!(histograms.samples(&all), vec![3]);
        assert_eq!(histograms.samples(&by_type), vec![3]);
    }
}
