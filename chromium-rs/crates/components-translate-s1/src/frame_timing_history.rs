// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/frame_timing_history.h` and `.cc`.

use std::collections::BTreeMap;

use cc_base_s2::rolling_time_delta_history::RollingTimeDeltaHistory;
use chromium_base::time::{TimeDelta, TimeTicks};
use components_viz_s2::begin_frame_args::BeginFrameId;

/// Number of samples kept by the rolling history of transfer durations.
const ROLLING_HISTORY_SIZE: usize = 60;
/// Percentile of the history that is used as the transfer duration estimate.
const FRAME_TRANSFER_DURATION_ESTIMATION_PERCENTILE: f64 = 90.0;

/// `exo::FrameTimingHistory`: estimates how long a submitted frame takes to
/// reach the remote side.
#[derive(Debug)]
pub struct FrameTimingHistory {
    /// Submission time of each frame that has not been received yet, by token.
    pending_submitted_time: BTreeMap<u32, TimeTicks>,
    frame_transfer_duration_history: RollingTimeDeltaHistory,
    consecutive_did_not_produce_count: i32,
}

impl Default for FrameTimingHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameTimingHistory {
    /// Creates an empty history.
    pub fn new() -> Self {
        Self {
            pending_submitted_time: BTreeMap::new(),
            frame_transfer_duration_history: RollingTimeDeltaHistory::new(ROLLING_HISTORY_SIZE),
            consecutive_did_not_produce_count: 0,
        }
    }

    /// Estimates the duration from LayerTreeFrameSinkHolder submitting a frame
    /// to the remote side receiving it.
    pub fn get_frame_transfer_duration_estimate(&self) -> TimeDelta {
        self.frame_transfer_duration_history
            .percentile(FRAME_TRANSFER_DURATION_ESTIMATION_PERCENTILE)
    }

    /// Notifies that a frame is submitted to the remote side.
    ///
    /// The C++ checks that `frame_token` is not pending yet, as a DCHECK.
    pub fn frame_submitted(&mut self, _begin_frame_id: &BeginFrameId, frame_token: u32) {
        debug_assert!(!self.pending_submitted_time.contains_key(&frame_token));
        let submitted_time = crate::time_ticks_now();
        self.pending_submitted_time
            .insert(frame_token, submitted_time);
        self.consecutive_did_not_produce_count = 0;
    }

    /// Notifies that a BeginFrame is responded with DidNotProduceFrame.
    pub fn frame_did_not_produce(&mut self, _id: &BeginFrameId) {
        self.consecutive_did_not_produce_count =
            self.consecutive_did_not_produce_count.saturating_add(1);
    }

    /// Notifies that a frame is received at the remote side.
    ///
    /// # Panics
    ///
    /// Panics if no submission with `frame_token` is pending. The C++ uses a
    /// CHECK here.
    pub fn frame_received_at_remote_side(&mut self, frame_token: u32, received_time: TimeTicks) {
        let submitted_time = match self.pending_submitted_time.get(&frame_token) {
            Some(time) => *time,
            None => {
                panic!("Frame submitted time information is missing. Frame Token: {frame_token}")
            }
        };
        debug_assert!(received_time >= submitted_time);
        self.frame_transfer_duration_history
            .insert_sample(received_time - submitted_time);
        self.pending_submitted_time.remove(&frame_token);
        // FrameSubmitted() and FrameReceivedAtRemoteSide() are supposed to
        // match, so that the map does not grow indefinitely.
        debug_assert!(self.pending_submitted_time.len() <= 60);
    }

    /// The number of DidNotProduceFrame responses since the last time when a
    /// frame is submitted.
    pub fn consecutive_did_not_produce_count(&self) -> i32 {
        self.consecutive_did_not_produce_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> BeginFrameId {
        BeginFrameId::new(1, 1)
    }

    #[test]
    fn did_not_produce_counts_until_a_frame_is_submitted() {
        let mut history = FrameTimingHistory::new();
        assert_eq!(history.consecutive_did_not_produce_count(), 0);
        history.frame_did_not_produce(&id());
        history.frame_did_not_produce(&id());
        assert_eq!(history.consecutive_did_not_produce_count(), 2);
        history.frame_submitted(&id(), 7);
        assert_eq!(history.consecutive_did_not_produce_count(), 0);
    }

    #[test]
    fn received_frame_is_removed_from_pending() {
        let mut history = FrameTimingHistory::new();
        history.frame_submitted(&id(), 3);
        assert_eq!(history.pending_submitted_time.len(), 1);
        let received = crate::time_ticks_now() + TimeDelta::from_millis(5);
        history.frame_received_at_remote_side(3, received);
        assert!(history.pending_submitted_time.is_empty());
    }

    #[test]
    #[should_panic(expected = "Frame submitted time information is missing")]
    fn receiving_an_unknown_frame_panics() {
        let mut history = FrameTimingHistory::new();
        history.frame_received_at_remote_side(9, crate::time_ticks_now());
    }
}
