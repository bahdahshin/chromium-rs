// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/upstream_replay_buffer.h` and
//! `upstream_replay_buffer.cc`.
//!
//! The C++ buffer holds `browser_actuator::ActuatorUpstreamMessage`, a
//! generated protocol buffer that is not in `chromium-proto`. The buffer is
//! generic over the envelope type, which only needs its client sequence number
//! and its serialized size (`ByteSizeLong()` in C++).
//!
//! `ControlCommand::UpstreamUnavailable::Reason` is a generated enum too; its
//! three values are [`UnavailableReason`] here.
//!
//! Logging is not ported. The clock is a [`Clock`] trait object, which must
//! stay alive as long as the buffer (the C++ holds a non-owning pointer).

use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_page_content_annotations_s1::stream_transport_features::{
    UPSTREAM_REPLAY_BUFFER_MAX_AGE, UPSTREAM_REPLAY_BUFFER_MAX_BYTES,
    UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES,
};
use components_page_content_annotations_s1::stream_transport_metrics_utils::{
    record_upstream_replay_buffer_size, record_upstream_replay_eviction,
    UpstreamReplayEvictionReason,
};

/// An envelope that the buffer keeps: `ActuatorUpstreamMessage` in C++.
pub trait UpstreamEnvelope {
    /// Returns `client_sequence_number()`.
    fn client_sequence_number(&self) -> i64;
    /// Returns the serialized size, `ByteSizeLong()` in C++.
    fn byte_size(&self) -> usize;
}

/// `ControlCommand::UpstreamUnavailable::Reason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnavailableReason {
    /// `REASON_OVERSIZED`: the envelope was larger than `max_bytes`.
    Oversized,
    /// `REASON_EVICTED`: the envelope was evicted by a cap or by age.
    Evicted,
    /// `REASON_NOT_BUFFERED`: no reason is known.
    NotBuffered,
}

/// Bounded, per-session in-memory replay buffer of sent envelopes.
///
/// Invariants: entries are sorted by `client_sequence_number`; the entry and
/// byte caps hold after every `add()`; age expiration is evaluated lazily on
/// buffer operations (there is no timer).
pub struct UpstreamReplayBuffer<M> {
    config: Config,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    entries: VecDeque<Entry<M>>,
    total_bytes: usize,
    // Highest sequence number acknowledged through `ack_through()`, or 0.
    acked_through_sequence_number: i64,
    evicted_entries: usize,
    // Highest sequence number evicted due to a cap or age, or 0.
    max_evicted_sequence_number: i64,
    // Bounded set of sequence numbers skipped on `add()` because their
    // serialized size exceeded `config.max_bytes`.
    oversized_sequences: BTreeSet<i64>,
}

/// `UpstreamReplayBuffer::Config`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub max_entries: usize,
    pub max_bytes: usize,
    /// Non-positive values disable retention (fail closed).
    pub max_age: TimeDelta,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_entries: 64,
            max_bytes: 1024 * 1024,
            max_age: TimeDelta::from_hours(1),
        }
    }
}

impl Config {
    /// `Config::FromFeatureParams()`: reads the three feature parameters.
    /// Negative counts become 0, and a negative age becomes zero.
    pub fn from_feature_params(features: &FeatureList) -> Self {
        Self {
            max_entries: usize::try_from(UPSTREAM_REPLAY_BUFFER_MAX_ENTRIES.get(features).max(0))
                .unwrap_or(usize::MAX),
            max_bytes: usize::try_from(UPSTREAM_REPLAY_BUFFER_MAX_BYTES.get(features).max(0))
                .unwrap_or(usize::MAX),
            max_age: std::cmp::max(
                TimeDelta::default(),
                UPSTREAM_REPLAY_BUFFER_MAX_AGE.get(features),
            ),
        }
    }
}

/// `UpstreamReplayBuffer::Stats`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub buffered_entries: usize,
    pub buffered_bytes: usize,
    /// `0` when `buffered_entries == 0` (valid sequence numbers are positive).
    pub oldest_sequence_number: i64,
    pub newest_sequence_number: i64,
    pub acked_through_sequence_number: i64,
    pub evicted_entries: usize,
}

/// `UpstreamReplayBuffer::kMaxTrackedOversizedSequences`.
pub const MAX_TRACKED_OVERSIZED_SEQUENCES: usize = 64;
/// `UpstreamReplayBuffer::kMaxSequencesPerLookup`.
pub const MAX_SEQUENCES_PER_LOOKUP: usize = 256;

/// Bounded inclusive window resolved by [`UpstreamReplayBuffer::requested_window`].
///
/// The default is empty (`first > last`, `size() == 0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SequenceWindow {
    pub first: i64,
    pub last: i64,
    pub truncated: bool,
}

impl Default for SequenceWindow {
    fn default() -> Self {
        Self {
            first: 1,
            last: 0,
            truncated: false,
        }
    }
}

impl SequenceWindow {
    /// Returns the number of sequence numbers in the window.
    ///
    /// # Panics
    ///
    /// Panics if the window has more than `usize::MAX` sequence numbers.
    pub fn size(&self) -> usize {
        if self.last < self.first {
            return 0;
        }
        let count = i128::from(self.last) - i128::from(self.first) + 1;
        usize::try_from(count).expect("sequence window size fits in usize")
    }
}

/// `TimeDelta::is_positive()`.
fn is_positive(delta: TimeDelta) -> bool {
    delta > TimeDelta::default()
}

struct Entry<M> {
    envelope: M,
    byte_size: usize,
    added_at: TimeTicks,
}

impl<M: UpstreamEnvelope> UpstreamReplayBuffer<M> {
    /// Returns the window `[from, min(max_sent, from + max_sequences - 1)]`, or
    /// `None` when `from <= 0` or `from > max_sent`.
    ///
    /// # Panics
    ///
    /// Panics if the window end does not fit in `i64`. It always does for the
    /// inputs that `None` does not reject.
    pub fn requested_window(
        from_sequence_number: i64,
        max_sent_sequence_number: i64,
        max_sequences: usize,
    ) -> Option<SequenceWindow> {
        if from_sequence_number <= 0 || from_sequence_number > max_sent_sequence_number {
            return None;
        }
        // `1 <= from <= max_sent <= i64::MAX`, so the difference fits in `u64`.
        let available = (max_sent_sequence_number - from_sequence_number) as u64 + 1;
        let max_sequences = max_sequences as u64;
        let truncated = available > max_sequences;
        let count = if truncated { max_sequences } else { available };
        if count == 0 {
            return Some(SequenceWindow {
                first: from_sequence_number,
                last: from_sequence_number - 1,
                truncated: true,
            });
        }
        let last = i64::try_from(count - 1)
            .ok()
            .and_then(|offset| from_sequence_number.checked_add(offset))
            .expect("window end fits in i64");
        Some(SequenceWindow {
            first: from_sequence_number,
            last,
            truncated,
        })
    }

    /// `UpstreamReplayBuffer(config, clock)`. `histograms` receives the samples
    /// that the C++ records with `RecordUpstreamReplay*()`.
    pub fn new(config: Config, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            config,
            clock,
            histograms,
            entries: VecDeque::new(),
            total_bytes: 0,
            acked_through_sequence_number: 0,
            evicted_entries: 0,
            max_evicted_sequence_number: 0,
            oversized_sequences: BTreeSet::new(),
        }
    }

    /// Prunes expired entries and inserts or replaces `envelope`, evicting the
    /// oldest entries to hold the count and byte caps. Ignores non-positive
    /// sequence numbers and sequence numbers at or below the ack watermark.
    pub fn add(&mut self, envelope: M) {
        let seq = envelope.client_sequence_number();
        if seq <= 0 || seq <= self.acked_through_sequence_number {
            return;
        }

        let now = self.clock.now_ticks();
        self.evict_expired(now);

        let entry_bytes = envelope.byte_size();
        let mut reject_reason = None;
        if entry_bytes > self.config.max_bytes {
            self.oversized_sequences.insert(seq);
            if self.oversized_sequences.len() > MAX_TRACKED_OVERSIZED_SEQUENCES {
                if let Some(&first) = self.oversized_sequences.iter().next() {
                    self.oversized_sequences.remove(&first);
                }
            }
            reject_reason = Some(UpstreamReplayEvictionReason::Oversized);
        } else if self.config.max_entries == 0 {
            self.max_evicted_sequence_number = self.max_evicted_sequence_number.max(seq);
            reject_reason = Some(UpstreamReplayEvictionReason::CountCap);
        } else if !is_positive(self.config.max_age) {
            self.max_evicted_sequence_number = self.max_evicted_sequence_number.max(seq);
            reject_reason = Some(UpstreamReplayEvictionReason::Age);
        }

        if let Some(reason) = reject_reason {
            self.evicted_entries += 1;
            record_upstream_replay_eviction(&self.histograms, reason);
            self.record_size();
            return;
        }

        let new_entry = Entry {
            envelope,
            byte_size: entry_bytes,
            added_at: now,
        };
        let appends = match self.entries.back() {
            None => true,
            Some(back) => seq > back.envelope.client_sequence_number(),
        };
        if appends {
            self.entries.push_back(new_entry);
        } else {
            let index = self
                .entries
                .partition_point(|entry| entry.envelope.client_sequence_number() < seq);
            let same_sequence = self
                .entries
                .get(index)
                .is_some_and(|entry| entry.envelope.client_sequence_number() == seq);
            if same_sequence {
                let old_bytes = self.entries[index].byte_size;
                assert!(self.total_bytes >= old_bytes);
                self.total_bytes -= old_bytes;
                self.entries[index] = new_entry;
            } else {
                self.entries.insert(index, new_entry);
            }
        }
        self.total_bytes += entry_bytes;

        while self.entries.len() > self.config.max_entries {
            self.evict_front(UpstreamReplayEvictionReason::CountCap);
        }
        while self.total_bytes > self.config.max_bytes {
            self.evict_front(UpstreamReplayEvictionReason::ByteCap);
        }
        assert!(self.entries.len() <= self.config.max_entries);
        assert!(self.total_bytes <= self.config.max_bytes);

        self.record_size();
        self.oversized_sequences.remove(&seq);
    }

    /// Prunes expired entries from the buffer using the current clock reading.
    pub fn prune_expired(&mut self) {
        let now = self.clock.now_ticks();
        self.evict_expired(now);
    }

    /// Returns true if `sequence_number` is buffered, without pruning expired
    /// entries. Call [`Self::prune_expired`] first when the age limit matters.
    pub fn contains(&self, sequence_number: i64) -> bool {
        self.find_entry(sequence_number).is_some()
    }

    /// Returns the buffered envelope for `sequence_number`, or `None`, without
    /// pruning expired entries.
    pub fn find(&self, sequence_number: i64) -> Option<&M> {
        self.find_entry(sequence_number)
            .map(|entry| &entry.envelope)
    }

    /// Drops buffered entries with `client_sequence_number <= sequence_number`
    /// and advances the ack watermark monotonically. Lower values are ignored.
    pub fn ack_through(&mut self, sequence_number: i64) {
        if sequence_number <= self.acked_through_sequence_number {
            return;
        }
        self.acked_through_sequence_number = sequence_number;
        self.oversized_sequences
            .retain(|&seq| seq > sequence_number);
        while let Some(front) = self.entries.front() {
            if front.envelope.client_sequence_number() > sequence_number {
                break;
            }
            let bytes = front.byte_size;
            assert!(self.total_bytes >= bytes);
            self.total_bytes -= bytes;
            self.entries.pop_front();
            record_upstream_replay_eviction(&self.histograms, UpstreamReplayEvictionReason::Acked);
        }
    }

    /// Returns the best-effort reason that `sequence_number` is absent.
    pub fn classify_missing(&self, sequence_number: i64) -> UnavailableReason {
        if self.oversized_sequences.contains(&sequence_number) {
            return UnavailableReason::Oversized;
        }
        if sequence_number > 0 && sequence_number <= self.max_evicted_sequence_number {
            return UnavailableReason::Evicted;
        }
        UnavailableReason::NotBuffered
    }

    /// Returns the counters of the buffer.
    pub fn stats(&self) -> Stats {
        let mut stats = Stats {
            buffered_entries: self.entries.len(),
            buffered_bytes: self.total_bytes,
            acked_through_sequence_number: self.acked_through_sequence_number,
            evicted_entries: self.evicted_entries,
            ..Stats::default()
        };
        if let (Some(front), Some(back)) = (self.entries.front(), self.entries.back()) {
            stats.oldest_sequence_number = front.envelope.client_sequence_number();
            stats.newest_sequence_number = back.envelope.client_sequence_number();
        }
        stats
    }

    fn find_entry(&self, sequence_number: i64) -> Option<&Entry<M>> {
        if sequence_number <= 0 {
            return None;
        }
        let index = self
            .entries
            .partition_point(|entry| entry.envelope.client_sequence_number() < sequence_number);
        self.entries
            .get(index)
            .filter(|entry| entry.envelope.client_sequence_number() == sequence_number)
    }

    fn evict_front(&mut self, reason: UpstreamReplayEvictionReason) {
        let Some(front) = self.entries.pop_front() else {
            panic!("evict_front called on an empty buffer");
        };
        assert!(self.total_bytes >= front.byte_size);
        self.max_evicted_sequence_number = self
            .max_evicted_sequence_number
            .max(front.envelope.client_sequence_number());
        self.total_bytes -= front.byte_size;
        self.evicted_entries += 1;
        record_upstream_replay_eviction(&self.histograms, reason);
    }

    fn evict_expired(&mut self, now: TimeTicks) {
        let mut index = 0;
        while index < self.entries.len() {
            let expired = !is_positive(self.config.max_age)
                || now - self.entries[index].added_at >= self.config.max_age;
            if !expired {
                index += 1;
                continue;
            }
            if let Some(entry) = self.entries.remove(index) {
                assert!(self.total_bytes >= entry.byte_size);
                self.max_evicted_sequence_number = self
                    .max_evicted_sequence_number
                    .max(entry.envelope.client_sequence_number());
                self.total_bytes -= entry.byte_size;
                self.evicted_entries += 1;
                record_upstream_replay_eviction(
                    &self.histograms,
                    UpstreamReplayEvictionReason::Age,
                );
            }
        }
    }

    fn record_size(&self) {
        record_upstream_replay_buffer_size(&self.histograms, self.entries.len(), self.total_bytes);
    }
}
