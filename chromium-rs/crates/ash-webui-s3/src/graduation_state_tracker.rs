// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/graduation/graduation_state_tracker.{h,cc}`.
//!
//! The flow state is recorded when the tracker is dropped, as the C++
//! destructor does, through [`Histograms`].

use chromium_base::metrics::Histograms;

/// `GraduationStateTracker::kFlowStateHistogramName`.
pub const FLOW_STATE_HISTOGRAM_NAME: &str = "Ash.ContentTransfer.FlowState";

/// `GraduationStateTracker::FlowState`. The values are recorded in histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FlowState {
    /// The welcome screen has been displayed to the user.
    Welcome = 0,
    /// The user has navigated to the Takeout Transfer screen.
    TakeoutUi = 1,
    /// The WebUI has indicated that the user completed the Transfer.
    TakeoutTransferComplete = 2,
    /// The error screen has been shown to the user.
    Error = 3,
}

/// `FlowState::kNumStates`: the number of states, the boundary of the histogram.
pub const NUM_STATES: i32 = 4;

/// `ash::graduation::GraduationStateTracker`.
pub struct GraduationStateTracker {
    flow_state: FlowState,
    histograms: Histograms,
}

impl GraduationStateTracker {
    /// Creates a tracker in the welcome state that records to `histograms`.
    pub fn new(histograms: Histograms) -> Self {
        Self {
            flow_state: FlowState::Welcome,
            histograms,
        }
    }

    pub fn set_flow_state(&mut self, state: FlowState) {
        self.flow_state = state;
    }

    /// The current flow state.
    pub fn flow_state(&self) -> FlowState {
        self.flow_state
    }
}

impl Drop for GraduationStateTracker {
    fn drop(&mut self) {
        self.histograms
            .record(FLOW_STATE_HISTOGRAM_NAME, i64::from(self.flow_state as i32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_flow_state_on_drop() {
        let histograms = Histograms::default();
        {
            let mut tracker = GraduationStateTracker::new(histograms.clone());
            assert_eq!(tracker.flow_state(), FlowState::Welcome);
            tracker.set_flow_state(FlowState::TakeoutUi);
            assert_eq!(histograms.total(FLOW_STATE_HISTOGRAM_NAME), 0);
        }
        assert_eq!(histograms.samples(FLOW_STATE_HISTOGRAM_NAME), vec![1]);
    }

    #[test]
    fn welcome_is_recorded_when_untouched() {
        let histograms = Histograms::default();
        drop(GraduationStateTracker::new(histograms.clone()));
        assert_eq!(histograms.count(FLOW_STATE_HISTOGRAM_NAME, 0), 1);
        assert_eq!(NUM_STATES, 4);
    }
}
