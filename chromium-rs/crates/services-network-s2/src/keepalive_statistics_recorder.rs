// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/keepalive_statistics_recorder.{h,cc}`.
//!
//! The counters are kept as `i32`. The Rust adds and subtracts wrap, instead
//! of panicking.
//! The C++ `WeakPtr` is a `Weak`: the recorder is shared through an `Rc`, and
//! [`KeepaliveStatisticsRecorder::as_weak_ptr`] takes that `Rc`.

use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::token::UnguessableToken;

/// `KeepaliveStatisticsRecorder::PerTopLevelFrameStats`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerTopLevelFrameStats {
    pub num_registrations: i32,
    pub num_inflight_requests: i32,
    pub peak_inflight_requests: i32,
    pub total_request_size: i32,
}

impl Default for PerTopLevelFrameStats {
    /// A new entry has one registration and no requests.
    fn default() -> Self {
        Self {
            num_registrations: 1,
            num_inflight_requests: 0,
            peak_inflight_requests: 0,
            total_request_size: 0,
        }
    }
}

/// `network::KeepaliveStatisticsRecorder`.
#[derive(Debug, Default)]
pub struct KeepaliveStatisticsRecorder {
    per_top_level_frame_records: BTreeMap<UnguessableToken, PerTopLevelFrameStats>,
    num_inflight_requests: i32,
    peak_inflight_requests: i32,
}

impl KeepaliveStatisticsRecorder {
    /// `Register`: registers `top_level_frame_id`. Each call adds one
    /// registration to an existing entry.
    pub fn register(&mut self, top_level_frame_id: &UnguessableToken) {
        match self.per_top_level_frame_records.get_mut(top_level_frame_id) {
            None => {
                self.per_top_level_frame_records
                    .insert(*top_level_frame_id, PerTopLevelFrameStats::default());
            }
            Some(stats) => {
                stats.num_registrations = stats.num_registrations.wrapping_add(1);
            }
        }
    }

    /// `Unregister`: removes one registration. The entry is removed when its
    /// last registration goes.
    ///
    /// # Panics
    ///
    /// Panics if `top_level_frame_id` was not registered, as the C++ `CHECK`
    /// does.
    pub fn unregister(&mut self, top_level_frame_id: &UnguessableToken) {
        let stats = self
            .per_top_level_frame_records
            .get_mut(top_level_frame_id)
            .expect("Unregister called for a frame that was not registered");
        if stats.num_registrations == 1 {
            self.per_top_level_frame_records.remove(top_level_frame_id);
            return;
        }
        stats.num_registrations = stats.num_registrations.wrapping_sub(1);
    }

    /// `OnLoadStarted`: a request with keepalive set starts.
    pub fn on_load_started(&mut self, top_level_frame_id: &UnguessableToken, request_size: i32) {
        if let Some(stats) = self.per_top_level_frame_records.get_mut(top_level_frame_id) {
            stats.num_inflight_requests = stats.num_inflight_requests.wrapping_add(1);
            stats.total_request_size = stats.total_request_size.wrapping_add(request_size);
            if stats.peak_inflight_requests < stats.num_inflight_requests {
                stats.peak_inflight_requests = stats.num_inflight_requests;
            }
        }
        self.num_inflight_requests = self.num_inflight_requests.wrapping_add(1);
        if self.peak_inflight_requests < self.num_inflight_requests {
            self.peak_inflight_requests = self.num_inflight_requests;
        }
    }

    /// `OnLoadFinished`: a request with keepalive set finishes.
    pub fn on_load_finished(&mut self, top_level_frame_id: &UnguessableToken, request_size: i32) {
        if let Some(stats) = self.per_top_level_frame_records.get_mut(top_level_frame_id) {
            stats.num_inflight_requests = stats.num_inflight_requests.wrapping_sub(1);
            debug_assert!(stats.total_request_size >= request_size);
            stats.total_request_size = stats.total_request_size.wrapping_sub(request_size);
        }
        self.num_inflight_requests = self.num_inflight_requests.wrapping_sub(1);
    }

    /// `per_top_level_frame_records()`.
    pub fn per_top_level_frame_records(
        &self,
    ) -> &BTreeMap<UnguessableToken, PerTopLevelFrameStats> {
        &self.per_top_level_frame_records
    }

    /// `NumInflightRequestsPerTopLevelFrame`: zero for an unknown frame.
    pub fn num_inflight_requests_per_top_level_frame(
        &self,
        top_level_frame_id: &UnguessableToken,
    ) -> i32 {
        self.per_top_level_frame_records
            .get(top_level_frame_id)
            .map_or(0, |stats| stats.num_inflight_requests)
    }

    /// `GetTotalRequestSizePerTopLevelFrame`: zero for an unknown frame.
    pub fn get_total_request_size_per_top_level_frame(
        &self,
        top_level_frame_id: &UnguessableToken,
    ) -> i32 {
        self.per_top_level_frame_records
            .get(top_level_frame_id)
            .map_or(0, |stats| stats.total_request_size)
    }

    /// `num_inflight_requests()`.
    pub fn num_inflight_requests(&self) -> i32 {
        self.num_inflight_requests
    }

    /// `peak_inflight_requests()`.
    pub fn peak_inflight_requests(&self) -> i32 {
        self.peak_inflight_requests
    }

    /// `AsWeakPtr`: a weak reference to the recorder, which must be shared
    /// through this `Rc`.
    pub fn as_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;

    fn token() -> UnguessableToken {
        UnguessableToken::create(&SystemRandom)
    }

    #[test]
    fn initial_state() {
        let r = KeepaliveStatisticsRecorder::default();
        assert_eq!(0, r.num_inflight_requests());
        assert_eq!(0, r.peak_inflight_requests());
        assert!(r.per_top_level_frame_records().is_empty());
    }

    #[test]
    fn register() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token = token();
        r.register(&token);
        assert_eq!(0, r.num_inflight_requests());
        assert_eq!(0, r.peak_inflight_requests());
        let map = r.per_top_level_frame_records();
        assert_eq!(1, map.len());
        let stats = map.get(&token).copied();
        assert_eq!(
            stats,
            Some(PerTopLevelFrameStats {
                num_registrations: 1,
                num_inflight_requests: 0,
                peak_inflight_requests: 0,
                total_request_size: 0,
            })
        );
    }

    #[test]
    fn unregister() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token = token();
        r.register(&token);
        assert!(!r.per_top_level_frame_records().is_empty());
        r.unregister(&token);
        assert!(r.per_top_level_frame_records().is_empty());
    }

    #[test]
    fn multiple_registration() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token1 = token();
        let token2 = token();
        let token3 = token();
        r.register(&token1);
        r.register(&token2);
        r.register(&token3);
        r.register(&token1);
        r.register(&token2);
        r.unregister(&token1);
        r.unregister(&token3);
        let map = r.per_top_level_frame_records();
        assert_eq!(2, map.len());
        let stats1 = map.get(&token1).expect("token1 is registered");
        assert_eq!(1, stats1.num_registrations);
        assert_eq!(0, stats1.num_inflight_requests);
        assert_eq!(0, stats1.peak_inflight_requests);
        let stats2 = map.get(&token2).expect("token2 is registered");
        assert_eq!(2, stats2.num_registrations);
        assert_eq!(0, stats2.num_inflight_requests);
        assert_eq!(0, stats2.peak_inflight_requests);
        assert!(!map.contains_key(&token3));
    }

    #[test]
    fn issue_one_request() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token = token();
        r.register(&token);
        r.on_load_started(&token, 12);
        {
            let map = r.per_top_level_frame_records();
            assert_eq!(1, map.len());
            let stats = map.get(&token).expect("token is registered");
            assert_eq!(1, stats.num_registrations);
            assert_eq!(1, stats.num_inflight_requests);
            assert_eq!(1, stats.peak_inflight_requests);
            assert_eq!(12, stats.total_request_size);
            assert_eq!(1, r.num_inflight_requests());
            assert_eq!(1, r.peak_inflight_requests());
        }
        r.on_load_finished(&token, 12);
        {
            let map = r.per_top_level_frame_records();
            assert_eq!(1, map.len());
            let stats = map.get(&token).expect("token is registered");
            assert_eq!(1, stats.num_registrations);
            assert_eq!(0, stats.num_inflight_requests);
            assert_eq!(1, stats.peak_inflight_requests);
            assert_eq!(0, stats.total_request_size);
            assert_eq!(0, r.num_inflight_requests());
            assert_eq!(1, r.peak_inflight_requests());
        }
    }

    #[test]
    fn issue_requests() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token1 = token();
        let token2 = token();
        let token3 = token();
        r.register(&token1);
        r.register(&token1);
        r.register(&token1);
        r.register(&token2);
        r.register(&token2);
        r.on_load_started(&token1, 13);
        r.on_load_started(&token1, 5);
        r.on_load_started(&token2, 8);
        r.on_load_started(&token2, 4);
        r.on_load_started(&token2, 82);
        r.on_load_started(&token2, 3);
        r.on_load_started(&token3, 1);
        r.on_load_finished(&token2, 4);
        r.on_load_finished(&token2, 8);
        r.on_load_finished(&token2, 82);
        r.on_load_started(&token2, 13);
        r.on_load_started(&token3, 4);
        r.on_load_started(&token3, 5);
        r.on_load_started(&token3, 6);
        r.on_load_started(&token3, 7);
        r.on_load_started(&token3, 8);
        r.on_load_finished(&token3, 6);
        let map = r.per_top_level_frame_records();
        assert_eq!(2, map.len());
        let stats1 = map.get(&token1).expect("token1 is registered");
        assert_eq!(3, stats1.num_registrations);
        assert_eq!(2, stats1.num_inflight_requests);
        assert_eq!(2, stats1.peak_inflight_requests);
        assert_eq!(18, stats1.total_request_size);
        let stats2 = map.get(&token2).expect("token2 is registered");
        assert_eq!(2, stats2.num_registrations);
        assert_eq!(2, stats2.num_inflight_requests);
        assert_eq!(4, stats2.peak_inflight_requests);
        assert_eq!(16, stats2.total_request_size);
        assert_eq!(9, r.num_inflight_requests());
        assert_eq!(10, r.peak_inflight_requests());
    }

    #[test]
    fn process_reuse() {
        let mut r = KeepaliveStatisticsRecorder::default();
        let token = token();
        r.register(&token);
        r.on_load_started(&token, 1);
        r.on_load_started(&token, 2);
        r.on_load_started(&token, 3);
        r.on_load_finished(&token, 2);
        r.on_load_finished(&token, 3);
        r.on_load_finished(&token, 1);
        r.unregister(&token);
        r.register(&token);
        let map = r.per_top_level_frame_records();
        assert_eq!(1, map.len());
        let stats = map.get(&token).expect("token is registered");
        assert_eq!(1, stats.num_registrations);
        assert_eq!(0, stats.num_inflight_requests);
        assert_eq!(0, stats.peak_inflight_requests);
        assert_eq!(0, stats.total_request_size);
    }

    #[test]
    fn as_weak_ptr_follows_the_recorder() {
        let recorder = Rc::new(KeepaliveStatisticsRecorder::default());
        let weak = recorder.as_weak_ptr();
        assert!(weak.upgrade().is_some());
        drop(recorder);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    #[should_panic]
    fn unregister_unknown_frame_panics() {
        let mut r = KeepaliveStatisticsRecorder::default();
        r.unregister(&token());
    }
}
