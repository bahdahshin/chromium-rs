// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/timing/performance_timeline_entry_id_generator.{h,cc}`.

use chromium_base::token::{Random, SystemRandom};
use std::fmt;

/// `blink::PerformanceTimelineEntryIdInfo`: the ID that a performance timeline
/// entry shows to the page, and the ordinal counter behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PerformanceTimelineEntryIdInfo {
    /// Pseudo-random looking ID. The page sees this value.
    pub web_exposed_id: u64,
    /// Monotonic ordinal counter for this entry, without obfuscation. Used for
    /// internal metrics and Mojo IPC.
    pub non_web_exposed_id: u64,
}

impl PerformanceTimelineEntryIdInfo {
    /// The minimum ID is 100, to avoid treatment as a counter.
    pub const MIN_ID: u64 = 100;
    /// The max ID is 2^53 - 1, which is Number.MAX_SAFE_INTEGER in JavaScript.
    pub const MAX_ID: u64 = (1 << 53) - 1;
    /// When an ID is randomly assigned, it is in the range between `MIN_ID` and
    /// `MAX_ID_FOR_RESET`, inclusive.
    pub const MAX_ID_FOR_RESET: u64 = 10000;
    /// IDs grow by a small increment to avoid treatment as a counter while
    /// preserving order.
    pub const ID_INCREMENT: u64 = 7;

    /// `PerformanceTimelineEntryIdInfo::kNone`: no ID assigned.
    pub const NONE: Self = Self {
        web_exposed_id: 0,
        non_web_exposed_id: 0,
    };
}

impl fmt::Display for PerformanceTimelineEntryIdInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{web_exposed_id: {}, non_web_exposed_id: {}}}",
            self.web_exposed_id, self.non_web_exposed_id
        )
    }
}

/// `blink::PerformanceTimelineEntryIdGenerator`. The random source is a
/// parameter, so that tests can fix it. `new()` uses the system random numbers.
#[derive(Debug)]
pub struct PerformanceTimelineEntryIdGenerator<R: Random = SystemRandom> {
    random: R,
    current_value: PerformanceTimelineEntryIdInfo,
}

impl PerformanceTimelineEntryIdGenerator<SystemRandom> {
    /// The default constructor: the first `non_web_exposed_id` is 1, and the
    /// `web_exposed_id` is random.
    pub fn new() -> Self {
        Self::with_random(SystemRandom)
    }
}

impl Default for PerformanceTimelineEntryIdGenerator<SystemRandom> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Random> PerformanceTimelineEntryIdGenerator<R> {
    /// Like `new()`, with the given random source.
    pub fn with_random(random: R) -> Self {
        let mut generator = Self {
            random,
            current_value: PerformanceTimelineEntryIdInfo {
                web_exposed_id: 0,
                non_web_exposed_id: 1,
            },
        };
        generator.reset_web_exposed_id();
        generator
    }

    /// Advances to the next IDs and returns them. The `web_exposed_id` is
    /// reset to a new random value when it passes `MAX_ID`.
    pub fn increment_id(&mut self) -> PerformanceTimelineEntryIdInfo {
        // Unsigned wrap-around, as in the C++.
        self.current_value.non_web_exposed_id =
            self.current_value.non_web_exposed_id.wrapping_add(1);
        self.current_value.web_exposed_id = self
            .current_value
            .web_exposed_id
            .wrapping_add(PerformanceTimelineEntryIdInfo::ID_INCREMENT);

        // Check for overflow, and reset if it happens.
        if self.current_value.web_exposed_id > PerformanceTimelineEntryIdInfo::MAX_ID {
            self.reset_web_exposed_id();
        }
        self.current_value
    }

    /// The current IDs.
    pub fn get_value(&self) -> PerformanceTimelineEntryIdInfo {
        self.current_value
    }

    /// Sets `web_exposed_id` to a random value between `MIN_ID` and
    /// `MAX_ID_FOR_RESET`, inclusive.
    fn reset_web_exposed_id(&mut self) {
        // The bounds fit in i32, so the conversion is exact.
        let value = self.random.int_in(
            PerformanceTimelineEntryIdInfo::MIN_ID as i32,
            PerformanceTimelineEntryIdInfo::MAX_ID_FOR_RESET as i32,
        );
        self.current_value.web_exposed_id = u64::try_from(value).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    #[test]
    fn initial_value_is_random() {
        // Default constructor initializes with non_web_exposed_id = 1.
        let generator = PerformanceTimelineEntryIdGenerator::new();
        let value = generator.get_value();
        assert_ne!(value, PerformanceTimelineEntryIdInfo::NONE);
        assert!(value.web_exposed_id >= PerformanceTimelineEntryIdInfo::MIN_ID);
        assert!(value.web_exposed_id <= PerformanceTimelineEntryIdInfo::MAX_ID_FOR_RESET);
        assert_eq!(value.non_web_exposed_id, 1);
    }

    #[test]
    fn reset_values() {
        let mut ids = Vec::new();
        for _ in 0..100 {
            ids.push(
                PerformanceTimelineEntryIdGenerator::new()
                    .get_value()
                    .web_exposed_id,
            );
        }
        // The ids are mostly unique: 10 collisions are allowed, since they are
        // random between 100 and 10000.
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        let num_collisions = before - ids.len();
        assert!(num_collisions < 10);
        // All ids are in the expected range.
        for id in ids {
            assert!(id >= PerformanceTimelineEntryIdInfo::MIN_ID);
            assert!(id <= PerformanceTimelineEntryIdInfo::MAX_ID_FOR_RESET);
        }
    }

    #[test]
    fn increment_values() {
        let mut generator = PerformanceTimelineEntryIdGenerator::new();
        let mut ids = vec![generator.get_value().web_exposed_id];
        assert_eq!(generator.get_value().non_web_exposed_id, 1);
        for i in 2..=100u64 {
            generator.increment_id();
            ids.push(generator.get_value().web_exposed_id);
            assert_eq!(generator.get_value().non_web_exposed_id, i);
        }
        // All ids are unique.
        let mut unique = ids.clone();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        // All ids are in the expected range.
        for id in &ids {
            assert!(*id >= PerformanceTimelineEntryIdInfo::MIN_ID);
            assert!(*id <= PerformanceTimelineEntryIdInfo::MAX_ID);
        }
        // The ids appear in order.
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, ids);
    }

    #[test]
    fn id_overflow() {
        let mut generator = PerformanceTimelineEntryIdGenerator::new();
        // Test what happens when the id grows up to the limit of allowed values.
        generator.current_value.web_exposed_id = PerformanceTimelineEntryIdInfo::MAX_ID - 1;
        generator.current_value.non_web_exposed_id = 0;
        assert_eq!(
            generator.get_value().web_exposed_id,
            PerformanceTimelineEntryIdInfo::MAX_ID - 1
        );

        generator.increment_id();

        // Should reset id, because MAX_ID - 1 + 7 > MAX_ID.
        let value = generator.get_value();
        assert!(value.web_exposed_id >= PerformanceTimelineEntryIdInfo::MIN_ID);
        assert!(value.web_exposed_id <= PerformanceTimelineEntryIdInfo::MAX_ID_FOR_RESET);
        // But the non_web_exposed_id still increments without resetting.
        assert_eq!(value.non_web_exposed_id, 1);

        generator.increment_id();

        assert!(generator.get_value().web_exposed_id > value.web_exposed_id);
        assert_eq!(generator.get_value().non_web_exposed_id, 2);
    }

    #[test]
    fn fixed_random_source_gives_the_same_ids() {
        let first = PerformanceTimelineEntryIdGenerator::with_random(TestRandom(Cell::new(7)));
        let second = PerformanceTimelineEntryIdGenerator::with_random(TestRandom(Cell::new(7)));
        assert_eq!(first.get_value(), second.get_value());
        assert!(first.get_value().web_exposed_id >= PerformanceTimelineEntryIdInfo::MIN_ID);
    }
}
