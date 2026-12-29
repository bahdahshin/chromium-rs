// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_udp_tracker.h` and `net/dns/dns_udp_tracker.cc`.
//!
//! The tracker looks at the random UDP ports and DNS query IDs of recent
//! queries, and sets `low_entropy` when they look predictable. The C++
//! `base::TickClock` is [`chromium_base::time::Clock`], and the UMA histogram
//! is written to [`chromium_base::metrics::Histograms`]. The default clock is
//! [`DefaultTickClock`], which reads the monotonic clock of the operating
//! system.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s2::net_error_list::{Error, ERR_INSUFFICIENT_RESOURCES};

/// The UMA histogram that records why the low entropy flag was set.
const LOW_ENTROPY_REASON_HISTOGRAM: &str = "Net.DNS.DnsTransaction.UDP.LowEntropyReason";

/// `base::DefaultTickClock`: the monotonic time of the operating system, from a
/// fixed origin in this process.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultTickClock;

fn process_origin() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    *ORIGIN.get_or_init(Instant::now)
}

impl Clock for DefaultTickClock {
    /// The wall clock, to the microsecond. The C++ tick clock has no wall
    /// clock, and the tracker reads only `now_ticks`. This is the `Clock` of
    /// `base::Clock`, which the C++ `DefaultClock` gives.
    fn now(&self) -> Time {
        let since_unix_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_unix_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        let elapsed = process_origin().elapsed();
        let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        TimeTicks::from_origin(TimeDelta::from_micros(micros))
    }
}

/// `DnsUdpTracker::LowEntropyReason`, the values of the UMA histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LowEntropyReason {
    PortReuse = 0,
    RecognizedIdMismatch = 1,
    UnrecognizedIdMismatch = 2,
    SocketLimitExhaustion = 3,
}

impl LowEntropyReason {
    /// `kMaxValue`, the largest value of the enum.
    const MAX_VALUE: i64 = LowEntropyReason::SocketLimitExhaustion as i64;
}

/// `DnsUdpTracker::QueryData`.
#[derive(Clone, Copy, Debug)]
struct QueryData {
    port: u16,
    query_id: u16,
    time: TimeTicks,
}

/// `net::DnsUdpTracker`.
pub struct DnsUdpTracker {
    low_entropy: bool,
    recent_queries: VecDeque<QueryData>,
    // Times of recent ID mismatches, separated by whether or not the ID was
    // recognized from recent queries.
    recent_unrecognized_id_hits: VecDeque<TimeTicks>,
    recent_recognized_id_hits: VecDeque<TimeTicks>,
    tick_clock: Rc<dyn Clock>,
    histograms: Histograms,
}

impl DnsUdpTracker {
    /// `kMaxAge`.
    pub const MAX_AGE: TimeDelta = TimeDelta::from_minutes(10);
    /// `kMaxRecordedQueries`.
    pub const MAX_RECORDED_QUERIES: usize = 256;
    /// `kMaxRecognizedIdAge`. How recently an ID needs to be recorded in a
    /// recent query to be considered "recognized".
    pub const MAX_RECOGNIZED_ID_AGE: TimeDelta = TimeDelta::from_secs(15);
    /// `kUnrecognizedIdMismatchThreshold`. Numbers of ID mismatches required to
    /// set the `low_entropy` flag. Also serves as the max number of mismatches
    /// to be recorded, as no more entries are recorded after setting the flag.
    pub const UNRECOGNIZED_ID_MISMATCH_THRESHOLD: usize = 8;
    /// `kRecognizedIdMismatchThreshold`.
    pub const RECOGNIZED_ID_MISMATCH_THRESHOLD: usize = 128;
    /// `kPortReuseThreshold`. Number of reuses of the same port required to set
    /// the `low_entropy` flag. The value is 3, not 2, because of
    /// crbug.com/1413620: the UDP port range on Windows is small, so a port is
    /// reused often.
    pub const PORT_REUSE_THRESHOLD: i32 = 3;

    /// `DnsUdpTracker::DnsUdpTracker()`. The clock is the operating system's
    /// monotonic clock, and the histograms are the ones given here.
    pub fn new(histograms: Histograms) -> Self {
        Self::with_clock(Rc::new(DefaultTickClock), histograms)
    }

    /// Creates a tracker that reads its times from `tick_clock`.
    pub fn with_clock(tick_clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            low_entropy: false,
            recent_queries: VecDeque::new(),
            recent_unrecognized_id_hits: VecDeque::new(),
            recent_recognized_id_hits: VecDeque::new(),
            tick_clock,
            histograms,
        }
    }

    /// `DnsUdpTracker::RecordQuery`.
    pub fn record_query(&mut self, port: u16, query_id: u16) {
        self.purge_old_records();

        let reused_port_count = self
            .recent_queries
            .iter()
            .filter(|query| query.port == port)
            .count();
        // A count that does not fit in an int is an error in C++
        // (`checked_cast`). Such a count cannot be reached, because the
        // number of recent queries is at most MAX_RECORDED_QUERIES.
        let reused_port_count = i32::try_from(reused_port_count).unwrap_or(i32::MAX);
        if reused_port_count >= Self::PORT_REUSE_THRESHOLD && !self.low_entropy {
            self.low_entropy = true;
            self.record_low_entropy_uma(LowEntropyReason::PortReuse);
        }

        let time = self.tick_clock.now_ticks();
        self.save_query(QueryData {
            port,
            query_id,
            time,
        });
    }

    /// `DnsUdpTracker::RecordResponseId`.
    pub fn record_response_id(&mut self, query_id: u16, response_id: u16) {
        self.purge_old_records();
        if query_id != response_id {
            self.save_id_mismatch(response_id);
        }
    }

    /// `DnsUdpTracker::RecordConnectionError`.
    pub fn record_connection_error(&mut self, connection_error: Error) {
        if !self.low_entropy && connection_error == ERR_INSUFFICIENT_RESOURCES {
            // On UDP connection, this error signifies that the process is using
            // an unreasonably large number of UDP sockets, potentially a
            // deliberate attack to reduce DNS port entropy.
            self.low_entropy = true;
            self.record_low_entropy_uma(LowEntropyReason::SocketLimitExhaustion);
        }
    }

    /// If true, the entropy from random UDP port and DNS ID has been detected
    /// to potentially be low, e.g. due to exhaustion of the port pool or
    /// mismatches on IDs.
    pub fn low_entropy(&self) -> bool {
        self.low_entropy
    }

    /// `set_tick_clock_for_testing`.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Rc<dyn Clock>) {
        self.tick_clock = tick_clock;
    }

    /// The histogram samples that this tracker records.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    fn record_low_entropy_uma(&self, reason: LowEntropyReason) {
        debug_assert!((reason as i64) <= LowEntropyReason::MAX_VALUE);
        self.histograms
            .record(LOW_ENTROPY_REASON_HISTOGRAM, reason as i64);
    }

    fn purge_old_records(&mut self) {
        let now = self.tick_clock.now_ticks();
        while let Some(front) = self.recent_queries.front() {
            if now - front.time > Self::MAX_AGE {
                self.recent_queries.pop_front();
            } else {
                break;
            }
        }
        while let Some(front) = self.recent_unrecognized_id_hits.front() {
            if now - *front > Self::MAX_AGE {
                self.recent_unrecognized_id_hits.pop_front();
            } else {
                break;
            }
        }
        while let Some(front) = self.recent_recognized_id_hits.front() {
            if now - *front > Self::MAX_AGE {
                self.recent_recognized_id_hits.pop_front();
            } else {
                break;
            }
        }
    }

    fn save_query(&mut self, query: QueryData) {
        if self.recent_queries.len() == Self::MAX_RECORDED_QUERIES {
            self.recent_queries.pop_front();
        }
        debug_assert!(self.recent_queries.len() < Self::MAX_RECORDED_QUERIES);
        debug_assert!(self
            .recent_queries
            .back()
            .is_none_or(|back| query.time >= back.time));
        self.recent_queries.push_back(query);
    }

    fn save_id_mismatch(&mut self, id: u16) {
        // No need to track mismatches if already flagged for low entropy.
        if self.low_entropy {
            return;
        }

        let now = self.tick_clock.now_ticks();
        let time_cutoff = now - Self::MAX_RECOGNIZED_ID_AGE;
        let is_recognized = self
            .recent_queries
            .iter()
            .any(|recent_query| recent_query.query_id == id && recent_query.time >= time_cutoff);

        if is_recognized {
            debug_assert!(
                self.recent_recognized_id_hits.len() < Self::RECOGNIZED_ID_MISMATCH_THRESHOLD
            );
            if self.recent_recognized_id_hits.len() == Self::RECOGNIZED_ID_MISMATCH_THRESHOLD - 1 {
                self.low_entropy = true;
                self.record_low_entropy_uma(LowEntropyReason::RecognizedIdMismatch);
                return;
            }
            debug_assert!(self
                .recent_recognized_id_hits
                .back()
                .is_none_or(|back| now >= *back));
            self.recent_recognized_id_hits.push_back(now);
        } else {
            debug_assert!(
                self.recent_unrecognized_id_hits.len() < Self::UNRECOGNIZED_ID_MISMATCH_THRESHOLD
            );
            if self.recent_unrecognized_id_hits.len()
                == Self::UNRECOGNIZED_ID_MISMATCH_THRESHOLD - 1
            {
                self.low_entropy = true;
                self.record_low_entropy_uma(LowEntropyReason::UnrecognizedIdMismatch);
                return;
            }
            debug_assert!(self
                .recent_unrecognized_id_hits
                .back()
                .is_none_or(|back| now >= *back));
            self.recent_unrecognized_id_hits.push_back(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;

    struct Fixture {
        clock: TestClock,
        tracker: DnsUdpTracker,
    }

    impl Fixture {
        fn new() -> Self {
            let clock = TestClock::default();
            let mut tracker = DnsUdpTracker::new(Histograms::default());
            tracker.set_tick_clock_for_testing(Rc::new(clock.clone()));
            Self { clock, tracker }
        }
    }

    #[test]
    fn matching_id() {
        let mut f = Fixture::new();
        let mut port: u16 = 416;
        let mut id: u16 = 56;
        for _ in 0..DnsUdpTracker::RECOGNIZED_ID_MISMATCH_THRESHOLD {
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, id);
            assert!(!f.tracker.low_entropy());
        }
    }

    #[test]
    fn reused_mismatches() {
        let mut f = Fixture::new();
        let old_id: u16 = 786;
        f.tracker.record_query(123, old_id);
        let mut port: u16 = 3889;
        let mut id: u16 = 3456;
        for _ in 0..DnsUdpTracker::RECOGNIZED_ID_MISMATCH_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, old_id);
        }
        assert!(f.tracker.low_entropy());
    }

    #[test]
    fn reused_mismatches_expired() {
        let mut f = Fixture::new();
        let old_id: u16 = 786;
        f.tracker.record_query(123, old_id);
        f.clock
            .advance(DnsUdpTracker::MAX_AGE + TimeDelta::from_millis(1));
        let mut port: u16 = 3889;
        let mut id: u16 = 3456;
        // Because the query record has expired, the ID should be treated as
        // unrecognized.
        for _ in 0..DnsUdpTracker::UNRECOGNIZED_ID_MISMATCH_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, old_id);
        }
        assert!(f.tracker.low_entropy());
    }

    #[test]
    fn reused_mismatches_old() {
        let mut f = Fixture::new();
        let old_id: u16 = 786;
        f.tracker.record_query(123, old_id);
        f.clock
            .advance(DnsUdpTracker::MAX_RECOGNIZED_ID_AGE + TimeDelta::from_millis(1));
        let mut port: u16 = 3889;
        let mut id: u16 = 3456;
        // Expect the ID to be treated as unrecognized.
        for _ in 0..DnsUdpTracker::UNRECOGNIZED_ID_MISMATCH_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, old_id);
        }
        assert!(f.tracker.low_entropy());
    }

    #[test]
    fn reused_mismatches_full() {
        let mut f = Fixture::new();
        let old_id: u16 = 786;
        f.tracker.record_query(123, old_id);
        let mut port: u16 = 124;
        let mut id: u16 = 3457;
        for _ in 0..DnsUdpTracker::MAX_RECORDED_QUERIES {
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
        }
        // Expect the ID to be treated as unrecognized.
        for _ in 0..DnsUdpTracker::UNRECOGNIZED_ID_MISMATCH_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            f.tracker.record_response_id(id, old_id);
        }
        assert!(f.tracker.low_entropy());
    }

    #[test]
    fn unknown_mismatches() {
        let mut f = Fixture::new();
        let mut port: u16 = 10014;
        let mut id: u16 = 4332;
        for _ in 0..DnsUdpTracker::UNRECOGNIZED_ID_MISMATCH_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            port += 1;
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, 743);
        }
        assert!(f.tracker.low_entropy());
    }

    #[test]
    fn reused_port() {
        let mut f = Fixture::new();
        let port: u16 = 2135;
        f.tracker.record_query(port, 579);
        let mut id: u16 = 580;
        for _ in 0..DnsUdpTracker::PORT_REUSE_THRESHOLD {
            assert!(!f.tracker.low_entropy());
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, id);
        }
        assert!(f.tracker.low_entropy());
        assert_eq!(
            f.tracker.histograms().samples(LOW_ENTROPY_REASON_HISTOGRAM),
            vec![LowEntropyReason::PortReuse as i64]
        );
    }

    #[test]
    fn reused_port_expired() {
        let mut f = Fixture::new();
        let port: u16 = 2135;
        f.tracker.record_query(port, 579);
        f.clock
            .advance(DnsUdpTracker::MAX_AGE + TimeDelta::from_millis(1));
        assert!(!f.tracker.low_entropy());
        let mut id: u16 = 580;
        for _ in 0..DnsUdpTracker::PORT_REUSE_THRESHOLD {
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, id);
            assert!(!f.tracker.low_entropy());
        }
    }

    #[test]
    fn reused_port_full() {
        let mut f = Fixture::new();
        let port: u16 = 2135;
        f.tracker.record_query(port, 579);
        let mut other_port: u16 = 124;
        let mut id: u16 = 3457;
        for _ in 0..DnsUdpTracker::MAX_RECORDED_QUERIES {
            other_port += 1;
            id += 1;
            f.tracker.record_query(other_port, id);
        }
        assert!(!f.tracker.low_entropy());
        for _ in 0..DnsUdpTracker::PORT_REUSE_THRESHOLD {
            id += 1;
            f.tracker.record_query(port, id);
            f.tracker.record_response_id(id, id);
            assert!(!f.tracker.low_entropy());
        }
    }

    #[test]
    fn connection_error() {
        let mut f = Fixture::new();
        f.tracker
            .record_connection_error(net_base_s2::net_error_list::ERR_FAILED);
        assert!(!f.tracker.low_entropy());
    }

    #[test]
    fn connection_error_insufficient_resources() {
        let mut f = Fixture::new();
        f.tracker
            .record_connection_error(ERR_INSUFFICIENT_RESOURCES);
        assert!(f.tracker.low_entropy());
        assert_eq!(
            f.tracker.histograms().samples(LOW_ENTROPY_REASON_HISTOGRAM),
            vec![LowEntropyReason::SocketLimitExhaustion as i64]
        );
    }
}
