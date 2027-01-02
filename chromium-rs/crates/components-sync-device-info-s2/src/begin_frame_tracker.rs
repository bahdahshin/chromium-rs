// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/frame_sinks/begin_frame_tracker.h` and `.cc`: counts
//! the begin frames that a client has not acknowledged yet, and says when to
//! throttle or stop sending them.

use components_viz_s2::begin_frame_args::{BeginFrameAck, BeginFrameArgs, BeginFrameId};

/// `viz::BeginFrameTracker`.
#[derive(Clone, Debug, Default)]
pub struct BeginFrameTracker {
    outstanding_begin_frames: i32,
    last_frame_id: BeginFrameId,
}

impl BeginFrameTracker {
    /// `kLimitStop`: the number of unacknowledged begin frames at which begin
    /// frames stop.
    pub const LIMIT_STOP: i32 = 100;
    /// `kLimitThrottle`: the number of unacknowledged begin frames at which
    /// begin frames are throttled.
    pub const LIMIT_THROTTLE: i32 = 10;

    /// `BeginFrameTracker()`: no outstanding begin frames.
    pub fn new() -> BeginFrameTracker {
        BeginFrameTracker::default()
    }

    /// `SentBeginFrame`: called every time `OnBeginFrame()` is sent.
    pub fn sent_begin_frame(&mut self, args: &BeginFrameArgs) {
        self.outstanding_begin_frames += 1;
        self.last_frame_id = args.frame_id;
    }

    /// `ReceivedAck`: called every time a `BeginFrameAck` is received back
    /// from the client.
    pub fn received_ack(&mut self, ack: &BeginFrameAck) {
        if self.matches_last_sent(ack) {
            // The client has read every message from the pipe. This guards
            // against a dropped ack from adding up until begin frames stop.
            self.outstanding_begin_frames = 0;
        } else if self.outstanding_begin_frames > 0 {
            // The two branches do not change the count evenly, so it never
            // goes negative.
            self.outstanding_begin_frames -= 1;
        }
    }

    /// `ShouldThrottleBeginFrame`.
    pub fn should_throttle_begin_frame(&self) -> bool {
        self.outstanding_begin_frames >= Self::LIMIT_THROTTLE
            && self.outstanding_begin_frames < Self::LIMIT_STOP
    }

    /// `ShouldStopBeginFrame`.
    pub fn should_stop_begin_frame(&self) -> bool {
        self.outstanding_begin_frames >= Self::LIMIT_STOP
    }

    /// `MatchesLastSent`.
    fn matches_last_sent(&self, ack: &BeginFrameAck) -> bool {
        self.last_frame_id == ack.frame_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Fixture {
        tracker: BeginFrameTracker,
        sequence_number: u64,
        pending_acks: VecDeque<BeginFrameAck>,
    }

    impl Fixture {
        fn new() -> Fixture {
            Fixture {
                tracker: BeginFrameTracker::new(),
                sequence_number: 1,
                pending_acks: VecDeque::new(),
            }
        }

        fn send_next_begin_frame(&mut self) {
            let mut args = BeginFrameArgs::new();
            args.frame_id = BeginFrameId::new(0, self.sequence_number);
            self.sequence_number += 1;
            self.pending_acks
                .push_back(BeginFrameAck::from_args(&args, true));
            self.tracker.sent_begin_frame(&args);
        }

        fn send_ack(&mut self) {
            let ack = self.pending_acks.pop_front().expect("an ack is pending");
            self.tracker.received_ack(&ack);
        }

        fn drop_ack(&mut self) {
            self.pending_acks.pop_front();
        }
    }

    #[test]
    fn throttle() {
        let mut f = Fixture::new();
        for _ in 0..BeginFrameTracker::LIMIT_THROTTLE {
            assert!(!f.tracker.should_throttle_begin_frame());
            assert!(!f.tracker.should_stop_begin_frame());
            f.send_next_begin_frame();
        }
        assert!(f.tracker.should_throttle_begin_frame());
        assert!(!f.tracker.should_stop_begin_frame());
        f.send_ack();
        assert!(!f.tracker.should_throttle_begin_frame());
        assert!(!f.tracker.should_stop_begin_frame());
    }

    #[test]
    fn stop() {
        let mut f = Fixture::new();
        for _ in 0..BeginFrameTracker::LIMIT_STOP {
            assert!(!f.tracker.should_stop_begin_frame());
            f.send_next_begin_frame();
        }
        assert!(!f.tracker.should_throttle_begin_frame());
        assert!(f.tracker.should_stop_begin_frame());
        f.send_ack();
        assert!(f.tracker.should_throttle_begin_frame());
        assert!(!f.tracker.should_stop_begin_frame());
    }

    #[test]
    fn allow_dropped_acks() {
        let mut f = Fixture::new();
        for i in 0..BeginFrameTracker::LIMIT_THROTTLE * 4 {
            assert!(!f.tracker.should_throttle_begin_frame());
            assert!(!f.tracker.should_stop_begin_frame());
            f.send_next_begin_frame();
            if i % 2 == 1 {
                f.send_ack();
            } else {
                f.drop_ack();
            }
        }
    }

    #[test]
    fn ack_without_outstanding_frames_keeps_count_at_zero() {
        let mut f = Fixture::new();
        let mut args = BeginFrameArgs::new();
        args.frame_id = BeginFrameId::new(0, 7);
        let ack = BeginFrameAck::from_args(&args, false);
        f.tracker.received_ack(&ack);
        assert!(!f.tracker.should_throttle_begin_frame());
        assert!(!f.tracker.should_stop_begin_frame());
    }
}
