// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/upstream_replay_buffer_unittest.cc`.

use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, TimeDelta};
use components_page_content_annotations_s1::stream_transport_metrics_utils::UpstreamReplayEvictionReason;

use crate::upstream_replay_buffer::{
    Config, SequenceWindow, UnavailableReason, UpstreamEnvelope, UpstreamReplayBuffer,
    MAX_SEQUENCES_PER_LOOKUP, MAX_TRACKED_OVERSIZED_SEQUENCES,
};

const EVICTION_REASON_HISTOGRAM: &str = "StreamTransport.UpstreamReplay.EvictionReason";
const BUFFER_ENTRIES_HISTOGRAM: &str = "StreamTransport.UpstreamReplay.BufferEntries";
const BUFFER_BYTES_HISTOGRAM: &str = "StreamTransport.UpstreamReplay.BufferBytes";

/// Stands in for `browser_actuator::ActuatorUpstreamMessage`. The serialized
/// size models the proto: the session id, the payload and a fixed overhead.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TestEnvelope {
    sequence_number: i64,
    session_id: String,
    payload: Vec<u8>,
}

impl UpstreamEnvelope for TestEnvelope {
    fn client_sequence_number(&self) -> i64 {
        self.sequence_number
    }

    fn byte_size(&self) -> usize {
        self.session_id.len() + self.payload.len() + 10
    }
}

fn make_envelope(sequence_number: i64, payload_bytes: usize) -> TestEnvelope {
    make_envelope_in_session(sequence_number, payload_bytes, "s1")
}

fn make_envelope_in_session(
    sequence_number: i64,
    payload_bytes: usize,
    session_id: &str,
) -> TestEnvelope {
    TestEnvelope {
        sequence_number,
        session_id: session_id.to_owned(),
        payload: vec![b'a'; payload_bytes],
    }
}

/// Fixture: a clock at 100 seconds and the histograms that the buffer records.
struct Fixture {
    histograms: Histograms,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        clock.advance(TimeDelta::from_secs(100));
        Self {
            histograms: Histograms::default(),
            clock,
        }
    }

    fn make_buffer(&self, config: Config) -> UpstreamReplayBuffer<TestEnvelope> {
        UpstreamReplayBuffer::new(config, Rc::new(self.clock.clone()), self.histograms.clone())
    }

    fn expect_stats(
        &self,
        buffer: &UpstreamReplayBuffer<TestEnvelope>,
        entries: usize,
        bytes: usize,
        oldest: i64,
        newest: i64,
        evicted: usize,
    ) {
        let stats = buffer.stats();
        assert_eq!(stats.buffered_entries, entries);
        assert_eq!(stats.buffered_bytes, bytes);
        assert_eq!(stats.oldest_sequence_number, oldest);
        assert_eq!(stats.newest_sequence_number, newest);
        assert_eq!(stats.evicted_entries, evicted);
    }

    fn expect_buffered_sequences(
        &self,
        buffer: &mut UpstreamReplayBuffer<TestEnvelope>,
        from: i64,
        to: i64,
        expected_present: &[i64],
    ) {
        buffer.prune_expired();
        let mut present = Vec::new();
        for seq in from..=to {
            if buffer.contains(seq) {
                let found = buffer.find(seq).expect("contained sequence is found");
                assert_eq!(found.client_sequence_number(), seq);
                present.push(seq);
            } else {
                assert!(buffer.find(seq).is_none());
            }
        }
        assert_eq!(present, expected_present);
    }
}

fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(histograms.samples(name), vec![sample], "histogram {name}");
}

fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count, "histogram {name}");
}

fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(histograms.count(name, sample), count, "histogram {name}");
}

/// Checks that `sample` is the only value recorded under `name`, `count` times,
/// as a `HistogramTester::ExpectUniqueSample` with a count does.
fn expect_only_count(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(histograms.total(name), count, "histogram {name}");
    assert_eq!(histograms.count(name, sample), count, "histogram {name}");
}

fn reason_sample(reason: UpstreamReplayEvictionReason) -> i64 {
    reason as i64
}

#[test]
fn default_config_reads_feature_params() {
    use components_page_content_annotations_s1::stream_transport_features::{
        BROWSER_ACTUATOR_UPSTREAM_REPLAY, UPSTREAM_REPLAY_BUFFER_MAX_AGE,
        UPSTREAM_REPLAY_BUFFER_MAX_BYTES, UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES,
    };
    let mut features = FeatureList::default();
    features.set_enabled(&BROWSER_ACTUATOR_UPSTREAM_REPLAY, true);
    features.set_param(
        &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
        UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES.name,
        "12",
    );
    features.set_param(
        &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
        UPSTREAM_REPLAY_BUFFER_MAX_BYTES.name,
        "4096",
    );
    features.set_param(
        &BROWSER_ACTUATOR_UPSTREAM_REPLAY,
        UPSTREAM_REPLAY_BUFFER_MAX_AGE.name,
        "5m",
    );
    let config = Config::from_feature_params(&features);
    assert_eq!(config.max_entries, 12);
    assert_eq!(config.max_bytes, 4096);
    assert_eq!(config.max_age, TimeDelta::from_minutes(5));
}

#[test]
fn entry_count_cap_evicts_oldest() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config {
        max_entries: 3,
        ..Config::default()
    });
    let env1 = make_envelope(1, 16);
    let env2 = make_envelope(2, 16);
    let env3 = make_envelope(3, 16);
    let env4 = make_envelope(4, 16);
    for env in [&env1, &env2, &env3, &env4] {
        buffer.add(env.clone());
    }
    fixture.expect_stats(
        &buffer,
        3,
        env2.byte_size() + env3.byte_size() + env4.byte_size(),
        2,
        4,
        1,
    );
    fixture.expect_buffered_sequences(&mut buffer, 1, 4, &[2, 3, 4]);
    expect_unique_sample(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::CountCap),
    );
    expect_total_count(&fixture.histograms, BUFFER_ENTRIES_HISTOGRAM, 4);
    expect_total_count(&fixture.histograms, BUFFER_BYTES_HISTOGRAM, 4);
}

#[test]
fn byte_cap_evicts_oldest_entries_until_under_limit() {
    let fixture = Fixture::new();
    let env1 = make_envelope(1, 100);
    let env2 = make_envelope(2, 100);
    let env3 = make_envelope(3, 200);
    let cap = env2.byte_size() + env3.byte_size();
    let mut buffer = fixture.make_buffer(Config {
        max_bytes: cap,
        ..Config::default()
    });
    buffer.add(env1);
    buffer.add(env2);
    assert_eq!(buffer.stats().buffered_entries, 2);
    // Adding env3 pushes total bytes over `cap`, evicting env1 (oldest).
    buffer.add(env3);
    fixture.expect_stats(&buffer, 2, cap, 2, 3, 1);
    expect_unique_sample(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::ByteCap),
    );
}

#[test]
fn oversized_single_envelope_is_not_kept() {
    let fixture = Fixture::new();
    let small = make_envelope(1, 32);
    let huge = make_envelope(2, 512);
    let mut buffer = fixture.make_buffer(Config {
        max_bytes: small.byte_size() + 64,
        ..Config::default()
    });
    buffer.add(small.clone());
    buffer.add(huge);
    // Existing valid entry must remain buffered intact.
    fixture.expect_stats(&buffer, 1, small.byte_size(), 1, 1, 1);
    fixture.expect_buffered_sequences(&mut buffer, 1, 2, &[1]);
    expect_unique_sample(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Oversized),
    );
}

#[test]
fn age_eviction_with_clock() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config {
        max_age: TimeDelta::from_minutes(10),
        ..Config::default()
    });
    buffer.add(make_envelope(1, 16));
    fixture.clock.advance(TimeDelta::from_minutes(5));
    let env2 = make_envelope(2, 16);
    buffer.add(env2.clone());
    // Just before env1 expires, both are still present.
    fixture
        .clock
        .advance(TimeDelta::from_minutes(5) - TimeDelta::from_secs(1));
    fixture.expect_buffered_sequences(&mut buffer, 1, 2, &[1, 2]);
    // At exact `max_age` (10m since env1), `prune_expired()` lazily evicts env1
    // only.
    fixture.clock.advance(TimeDelta::from_secs(1));
    buffer.prune_expired();
    assert!(buffer.find(1).is_none());
    assert!(buffer.find(2).is_some());
    fixture.expect_stats(&buffer, 1, env2.byte_size(), 2, 2, 1);
    expect_unique_sample(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Age),
    );
    // Advancing another 5 minutes expires env2 on the next `add()`.
    fixture.clock.advance(TimeDelta::from_minutes(5));
    let env3 = make_envelope(3, 16);
    buffer.add(env3.clone());
    fixture.expect_stats(&buffer, 1, env3.byte_size(), 3, 3, 2);
    expect_only_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Age),
        2,
    );
}

#[test]
fn contains_and_find_handle_non_positive_and_missing() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config::default());
    buffer.add(make_envelope(1, 16));
    buffer.add(make_envelope(3, 16));
    for seq in [i64::MIN, -1, 0, 2, 4] {
        assert!(!buffer.contains(seq));
        assert!(buffer.find(seq).is_none());
    }
    assert!(buffer.contains(1));
    assert!(buffer.contains(3));
    let found3 = buffer.find(3).expect("sequence 3 is buffered");
    assert_eq!(found3.client_sequence_number(), 3);
}

#[test]
fn prune_expired_evicts_before_contains_checks() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config {
        max_age: TimeDelta::from_minutes(10),
        ..Config::default()
    });
    buffer.add(make_envelope(1, 16));
    fixture.clock.advance(TimeDelta::from_minutes(6));
    buffer.add(make_envelope(2, 16));
    // Neither `contains()` nor `find()` mutates; `prune_expired()` lazily evicts
    // expired rows.
    fixture.clock.advance(TimeDelta::from_minutes(5));
    assert!(buffer.contains(1));
    assert!(buffer.find(1).is_some());
    buffer.prune_expired();
    assert!(!buffer.contains(1));
    assert!(buffer.find(1).is_none());
    assert!(buffer.contains(2));
    assert!(buffer.find(2).is_some());
}

#[test]
fn ack_through_drops_in_order_and_ignores_lower_ack() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config::default());
    let env3 = make_envelope(3, 16);
    let env4 = make_envelope(4, 16);
    for seq in 1..=4 {
        buffer.add(make_envelope(seq, 16));
    }
    // Non-positive ack is ignored.
    buffer.ack_through(0);
    buffer.ack_through(-3);
    assert_eq!(buffer.stats().buffered_entries, 4);
    expect_total_count(&fixture.histograms, EVICTION_REASON_HISTOGRAM, 0);
    // Ack through 2 drops seqs 1..2 without bumping `evicted_entries`.
    buffer.ack_through(2);
    fixture.expect_stats(&buffer, 2, env3.byte_size() + env4.byte_size(), 3, 4, 0);
    assert_eq!(buffer.stats().acked_through_sequence_number, 2);
    expect_only_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Acked),
        2,
    );
    // Lower/equal ack and adding an already-acked seq are ignored.
    buffer.ack_through(1);
    buffer.ack_through(2);
    buffer.add(make_envelope(2, 16));
    assert_eq!(buffer.stats().acked_through_sequence_number, 2);
    assert_eq!(buffer.stats().buffered_entries, 2);
    assert_eq!(buffer.stats().oldest_sequence_number, 3);
    // Acking past the end empties the buffer and clears oldest/newest.
    buffer.ack_through(10);
    fixture.expect_stats(&buffer, 0, 0, 0, 0, 0);
    assert_eq!(buffer.stats().acked_through_sequence_number, 10);
    expect_only_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Acked),
        4,
    );
}

#[test]
fn ignores_non_positive_sequence_and_maintains_order() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config::default());
    buffer.add(make_envelope(0, 16));
    buffer.add(make_envelope(-1, 16));
    fixture.expect_stats(&buffer, 0, 0, 0, 0, 0);
    expect_total_count(&fixture.histograms, EVICTION_REASON_HISTOGRAM, 0);
    // Out-of-order inserts stay sorted by `client_sequence_number`.
    let env3 = make_envelope(3, 16);
    let env1 = make_envelope(1, 16);
    let env2 = make_envelope(2, 16);
    buffer.add(env3.clone());
    buffer.add(env1.clone());
    buffer.add(env2.clone());
    fixture.expect_buffered_sequences(&mut buffer, 1, 3, &[1, 2, 3]);
    // Non-positive sequences remain pure no-ops even after existing entries age
    // out, without triggering lazy expiration or eviction histograms.
    fixture.clock.advance(TimeDelta::from_hours(2));
    buffer.add(make_envelope(0, 16));
    buffer.add(make_envelope(-5, 16));
    fixture.expect_stats(
        &buffer,
        3,
        env1.byte_size() + env2.byte_size() + env3.byte_size(),
        1,
        3,
        0,
    );
    expect_total_count(&fixture.histograms, EVICTION_REASON_HISTOGRAM, 0);
}

#[test]
fn rejects_when_retention_cap_is_zero_or_non_positive() {
    struct Case {
        config: Config,
        expected_reason: UpstreamReplayEvictionReason,
    }
    let cases = [
        Case {
            config: Config {
                max_entries: 0,
                ..Config::default()
            },
            expected_reason: UpstreamReplayEvictionReason::CountCap,
        },
        Case {
            config: Config {
                max_age: TimeDelta::default(),
                ..Config::default()
            },
            expected_reason: UpstreamReplayEvictionReason::Age,
        },
        Case {
            config: Config {
                max_age: -TimeDelta::from_secs(5),
                ..Config::default()
            },
            expected_reason: UpstreamReplayEvictionReason::Age,
        },
    ];
    for case in cases {
        let fixture = Fixture::new();
        let mut buffer = fixture.make_buffer(case.config);
        buffer.add(make_envelope(1, 16));
        fixture.expect_stats(&buffer, 0, 0, 0, 0, 1);
        expect_unique_sample(
            &fixture.histograms,
            EVICTION_REASON_HISTOGRAM,
            reason_sample(case.expected_reason),
        );
    }
}

#[test]
fn duplicate_sequence_replaces_envelope_refreshes_age_and_enforces_byte_cap() {
    let fixture = Fixture::new();
    let env1 = make_envelope(1, 50);
    let env2_small = make_envelope(2, 50);
    let env2_large = make_envelope(2, 120);
    let cap = env1.byte_size() + env2_small.byte_size() + 10;
    let mut buffer = fixture.make_buffer(Config {
        max_bytes: cap,
        max_age: TimeDelta::from_minutes(10),
        ..Config::default()
    });
    buffer.add(env1.clone());
    buffer.add(env2_small);
    // Replacing seq 2 with a larger envelope after 6 minutes updates `added_at`
    // and evicts seq 1 to stay under `max_bytes`.
    fixture.clock.advance(TimeDelta::from_minutes(6));
    buffer.add(env2_large.clone());
    fixture.expect_stats(&buffer, 1, env2_large.byte_size(), 2, 2, 1);
    expect_unique_sample(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::ByteCap),
    );
    // Advancing 5 more minutes (11m total since initial add, 5m since replace)
    // keeps seq 2 alive because replacement refreshed its timestamp.
    fixture.clock.advance(TimeDelta::from_minutes(5));
    buffer.prune_expired();
    let found = buffer.find(2).expect("sequence 2 is still buffered");
    assert_eq!(found.byte_size(), env2_large.byte_size());
}

#[test]
fn out_of_order_add_evicts_oldest_at_count_and_byte_caps() {
    let env1 = make_envelope(1, 80);
    let env2 = make_envelope(2, 80);
    let env3 = make_envelope(3, 80);
    let two_bytes = env2.byte_size() + env3.byte_size();
    let cases = [
        (
            Config {
                max_entries: 2,
                ..Config::default()
            },
            UpstreamReplayEvictionReason::CountCap,
        ),
        (
            Config {
                max_bytes: two_bytes,
                ..Config::default()
            },
            UpstreamReplayEvictionReason::ByteCap,
        ),
    ];
    for (config, expected_reason) in cases {
        let fixture = Fixture::new();
        let mut buffer = fixture.make_buffer(config);
        buffer.add(env2.clone());
        buffer.add(env3.clone());
        buffer.add(env1.clone());
        fixture.expect_stats(&buffer, 2, two_bytes, 2, 3, 1);
        expect_unique_sample(
            &fixture.histograms,
            EVICTION_REASON_HISTOGRAM,
            reason_sample(expected_reason),
        );
    }
}

#[test]
fn byte_cap_evicts_multiple_entries_and_allows_exact_boundary() {
    let fixture = Fixture::new();
    let exact_cap_env = make_envelope(4, 200);
    let over_cap_env = make_envelope(5, 201);
    let cap = exact_cap_env.byte_size();
    let mut buffer = fixture.make_buffer(Config {
        max_bytes: cap,
        ..Config::default()
    });
    for seq in 1..=3 {
        buffer.add(make_envelope(seq, 40));
    }
    assert_eq!(buffer.stats().buffered_entries, 3);
    // Exact `max_bytes` envelope is accepted and evicts all 3 older entries.
    buffer.add(exact_cap_env.clone());
    fixture.expect_stats(&buffer, 1, cap, 4, 4, 3);
    expect_bucket_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::ByteCap),
        3,
    );
    // `max_bytes + 1` envelope is rejected as oversized without disturbing seq 4.
    buffer.add(over_cap_env);
    fixture.expect_stats(&buffer, 1, cap, 4, 4, 4);
    expect_bucket_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Oversized),
        1,
    );
}

#[test]
fn requested_window_handles_boundaries_int64_max_and_zero_limit() {
    assert_eq!(SequenceWindow::default().size(), 0);
    let max = i64::MAX;
    let min = i64::MIN;
    let default_limit = MAX_SEQUENCES_PER_LOOKUP;
    type B = UpstreamReplayBuffer<TestEnvelope>;
    for (from, max_sent, limit) in [
        (0, 5, 10),
        (-1, 5, 10),
        (min, 5, 10),
        (6, 5, 10),
        (1, 0, 10),
        (1, -5, 10),
        (0, 5, 0),
        (6, 5, 0),
    ] {
        assert!(B::requested_window(from, max_sent, limit).is_none());
    }
    // (from, max_sent, limit, first, last, size, truncated)
    let valid: [(i64, i64, usize, i64, i64, usize, bool); 6] = [
        (3, 7, 5, 3, 7, 5, false),
        (3, 10, 4, 3, 6, 4, true),
        (1, 5, 0, 1, 0, 0, true),
        (max, max, 10, max, max, 1, false),
        (max - 2, max, 2, max - 2, max - 1, 2, true),
        (
            1,
            max,
            default_limit,
            1,
            i64::try_from(default_limit).expect("limit fits"),
            default_limit,
            true,
        ),
    ];
    for (from, max_sent, limit, first, last, size, truncated) in valid {
        let window = B::requested_window(from, max_sent, limit).expect("window is valid");
        assert_eq!(window.first, first);
        assert_eq!(window.last, last);
        assert_eq!(window.size(), size);
        assert_eq!(window.truncated, truncated);
    }
}

#[test]
fn find_and_contains_handle_int64_max_bounds() {
    let max = i64::MAX;
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config::default());
    buffer.add(make_envelope(max - 1, 16));
    buffer.add(make_envelope(max, 16));
    assert!(!buffer.contains(max - 2));
    assert!(buffer.contains(max - 1));
    assert!(buffer.contains(max));
    let found = buffer.find(max).expect("sequence i64::MAX is buffered");
    assert_eq!(found.client_sequence_number(), max);
}

#[test]
fn classify_missing_distinguishes_oversized_evicted_and_not_buffered() {
    let fixture = Fixture::new();
    let small = make_envelope(1, 16);
    let huge = make_envelope(2, 512);
    let mut buffer = fixture.make_buffer(Config {
        max_entries: 2,
        max_bytes: small.byte_size() * 3,
        max_age: TimeDelta::from_minutes(10),
    });
    assert_eq!(buffer.classify_missing(1), UnavailableReason::NotBuffered);
    // Seq 1 buffered, seq 2 oversized, seqs 3..4 buffered (evicting seq 1).
    buffer.add(small);
    buffer.add(huge);
    buffer.add(make_envelope(3, 16));
    buffer.add(make_envelope(4, 16));
    assert_eq!(buffer.classify_missing(1), UnavailableReason::Evicted);
    assert_eq!(buffer.classify_missing(2), UnavailableReason::Oversized);
    assert_eq!(buffer.classify_missing(5), UnavailableReason::NotBuffered);
    // Age-evicting seqs 3..4 advances max_evicted to 4; seq 2 stays oversized.
    fixture.clock.advance(TimeDelta::from_minutes(10));
    buffer.prune_expired();
    assert_eq!(buffer.stats().buffered_entries, 0);
    assert_eq!(buffer.classify_missing(2), UnavailableReason::Oversized);
    assert_eq!(buffer.classify_missing(3), UnavailableReason::Evicted);
    assert_eq!(buffer.classify_missing(4), UnavailableReason::Evicted);
    assert_eq!(buffer.classify_missing(5), UnavailableReason::NotBuffered);
}

#[test]
fn oversized_tracking_is_bounded_and_pruned_on_ack() {
    let fixture = Fixture::new();
    let mut buffer = fixture.make_buffer(Config {
        max_bytes: 8,
        ..Config::default()
    });
    let total = i64::try_from(MAX_TRACKED_OVERSIZED_SEQUENCES).expect("fits") + 5;
    for seq in 1..=total {
        buffer.add(make_envelope(seq, 64));
    }
    fixture.expect_stats(&buffer, 0, 0, 0, 0, usize::try_from(total).expect("fits"));
    expect_only_count(
        &fixture.histograms,
        EVICTION_REASON_HISTOGRAM,
        reason_sample(UpstreamReplayEvictionReason::Oversized),
        MAX_TRACKED_OVERSIZED_SEQUENCES + 5,
    );
    // Oldest 5 fell off the bounded tracking set; newest 64 remain tracked.
    assert_eq!(buffer.classify_missing(1), UnavailableReason::NotBuffered);
    assert_eq!(buffer.classify_missing(5), UnavailableReason::NotBuffered);
    assert_eq!(buffer.classify_missing(6), UnavailableReason::Oversized);
    assert_eq!(buffer.classify_missing(total), UnavailableReason::Oversized);
    // `ack_through()` prunes tracked oversized seqs up through the watermark.
    buffer.ack_through(10);
    assert_eq!(buffer.classify_missing(10), UnavailableReason::NotBuffered);
    assert_eq!(buffer.classify_missing(11), UnavailableReason::Oversized);
}
