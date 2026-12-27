// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the tests of this crate: a clock, a random source and a text
//! service with a fixed lower-casing rule.

use std::cell::Cell;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::Random;
use third_party_api::icu::{TextServices, WordSegment};

/// A clock that always says the same thing: `Time` is one Unix second after
/// the epoch, and `TimeTicks` is zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeClock;

impl Clock for FakeClock {
    fn now(&self) -> Time {
        Time::from_time_t(1)
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// A random source that counts up from a seed, so tests are repeatable.
#[derive(Debug)]
pub struct FakeRandom {
    next: Cell<u64>,
}

impl FakeRandom {
    /// A source whose first value is `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            next: Cell::new(seed),
        }
    }
}

impl Random for FakeRandom {
    fn next_u64(&self) -> u64 {
        let value = self.next.get();
        self.next.set(value.wrapping_add(0x9E37_79B9_7F4A_7C15));
        value
    }
}

/// A text service that lower-cases ASCII letters only.
#[derive(Clone, Copy, Debug, Default)]
pub struct AsciiTextServices;

impl TextServices for AsciiTextServices {
    fn word_segments(&self, _text: &[u16]) -> Option<Vec<WordSegment>> {
        None
    }

    fn to_lower(&self, text: &[u16]) -> Vec<u16> {
        text.iter()
            .map(|&c| {
                if (0x41..=0x5A).contains(&c) {
                    c + 0x20
                } else {
                    c
                }
            })
            .collect()
    }

    fn string_search_ignoring_case_and_accents(
        &self,
        _find_this: &[u16],
        _in_this: &[u16],
    ) -> Option<(usize, usize)> {
        None
    }
}

/// `base::Time::FromSecondsSinceUnixEpoch(secs)`.
pub fn time_at(secs: i64) -> Time {
    Time::from_time_t(secs)
}

/// `base::TimeTicks() + base::Seconds(secs)`.
pub fn arrival_at(secs: i64) -> TimeTicks {
    TimeTicks::default() + TimeDelta::from_secs(secs)
}
