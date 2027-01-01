// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Unit tests of `buffered_data_source_host_impl.cc`, from
//! `buffered_data_source_host_impl_unittest.cc`.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::{TestClock, TimeDelta};
use media_base_s14::interval_map::Interval;
use media_base_s4::ranges::Ranges;

use super::{BufferedDataSourceHost, BufferedDataSourceHostImpl};

/// `BufferedDataSourceHostImplTest`.
struct Fixture {
    progress_callback_calls: Rc<Cell<i32>>,
    host: BufferedDataSourceHostImpl,
    ranges: Ranges<TimeDelta>,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let progress_callback_calls = Rc::new(Cell::new(0));
        let calls = Rc::clone(&progress_callback_calls);
        let host = BufferedDataSourceHostImpl::new(
            Box::new(move || calls.set(calls.get() + 1)),
            Box::new(clock.clone()),
        );
        Self {
            progress_callback_calls,
            host,
            ranges: Ranges::default(),
            clock,
        }
    }

    fn add(&mut self) {
        self.host
            .add_buffered_time_ranges(&mut self.ranges, TimeDelta::from_secs(10));
    }

    fn progress_calls(&self) -> i32 {
        self.progress_callback_calls.get()
    }

    fn unloaded(&self, begin: i64, end: i64) -> i64 {
        self.host
            .unloaded_bytes_in_interval(&Interval::new(begin, end))
    }

    fn can_play(&self, position: TimeDelta, duration: TimeDelta, rate: f64) -> bool {
        self.host.can_play_through(position, duration, rate)
    }

    fn download_rate(&self) -> f64 {
        self.host.download_rate()
    }
}

#[test]
fn empty() {
    let mut f = Fixture::new();
    assert!(!f.host.did_loading_progress());
    f.add();
    assert_eq!(f.ranges.size(), 0);
}

#[test]
fn add_buffered_time_ranges() {
    let mut f = Fixture::new();
    f.host.add_buffered_byte_range(10, 20);
    f.host.set_total_bytes(100);
    f.add();
    assert_eq!(f.ranges.size(), 1);
    assert_eq!(f.ranges.start(0), Some(TimeDelta::from_secs(1)));
    assert_eq!(f.ranges.end(0), Some(TimeDelta::from_secs(2)));
}

#[test]
fn add_buffered_time_ranges_merges() {
    let mut f = Fixture::new();
    f.ranges
        .add(TimeDelta::from_secs(0), TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(10, 20);
    f.host.set_total_bytes(100);
    f.add();
    assert_eq!(f.ranges.size(), 1);
    assert_eq!(f.ranges.start(0), Some(TimeDelta::from_secs(0)));
    assert_eq!(f.ranges.end(0), Some(TimeDelta::from_secs(2)));
}

#[test]
fn add_buffered_time_ranges_snaps() {
    let mut f = Fixture::new();
    f.host.add_buffered_byte_range(5, 995);
    f.host.set_total_bytes(1000);
    f.add();
    assert_eq!(f.ranges.size(), 1);
    assert_eq!(f.ranges.start(0), Some(TimeDelta::from_secs(0)));
    assert_eq!(f.ranges.end(0), Some(TimeDelta::from_secs(10)));
}

#[test]
fn set_total_bytes() {
    let mut f = Fixture::new();
    f.host.add_buffered_byte_range(10, 20);
    f.add();
    assert_eq!(f.ranges.size(), 0);

    f.host.set_total_bytes(100);
    f.add();
    assert_eq!(f.ranges.size(), 1);
}

#[test]
fn did_loading_progress() {
    let mut f = Fixture::new();
    f.host.add_buffered_byte_range(10, 20);
    assert!(f.host.did_loading_progress());
    assert!(!f.host.did_loading_progress());
}

#[test]
fn can_play_through() {
    let mut f = Fixture::new();
    f.host.set_total_bytes(100_000);
    assert_eq!(f.unloaded(0, 100_000), 100_000);
    f.host.add_buffered_byte_range(0, 10_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(10_000, 20_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(20_000, 30_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(30_000, 40_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(40_000, 50_000);
    f.clock.advance(TimeDelta::from_secs(1));
    assert_eq!(f.unloaded(0, 100_000), 50_000);
    f.host.add_buffered_byte_range(50_000, 60_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(60_000, 70_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(70_000, 80_000);
    f.clock.advance(TimeDelta::from_secs(1));
    f.host.add_buffered_byte_range(80_000, 90_000);
    // The download rate is allowed to be estimated low, but not high.
    assert!(f.download_rate() <= 10_000.0);
    assert!(f.download_rate() >= 9_000.0);
    assert_eq!(f.unloaded(0, 100_000), 10_000);
    assert_eq!(f.progress_calls(), 9);
    // If the video is 0.1 s long, playback cannot go on.
    assert!(!f.can_play(TimeDelta::ZERO, TimeDelta::from_secs_f64(0.01), 1.0));
    // If the video is 1000 s long, playback can go on.
    assert!(f.can_play(TimeDelta::ZERO, TimeDelta::from_secs(1000), 1.0));
    // No more downloads for 1000 seconds.
    f.clock.advance(TimeDelta::from_secs(1000));
    // Playback cannot go on.
    assert!(!f.can_play(TimeDelta::ZERO, TimeDelta::from_secs(100), 1.0));
    f.host.add_buffered_byte_range(90_000, 100_000);
    f.clock.advance(TimeDelta::from_secs(1));
    assert_eq!(f.unloaded(0, 100_000), 0);

    // The media is fully downloaded, so playback can go on, even if there are
    // only 0.01 s to do it.
    assert!(f.can_play(TimeDelta::ZERO, TimeDelta::from_secs_f64(0.01), 1.0));
}

#[test]
fn can_play_through_small_advances() {
    let mut f = Fixture::new();
    f.host.set_total_bytes(20_000);
    assert_eq!(f.unloaded(0, 20_000), 20_000);
    for j in 1..=100 {
        f.host.add_buffered_byte_range(0, j * 100);
        f.clock.advance(TimeDelta::from_secs_f64(0.01));
    }
    // The download rate is allowed to be estimated low, but not high.
    assert!(f.download_rate() <= 10_000.0);
    assert!(f.download_rate() >= 9_000.0);
    assert_eq!(f.unloaded(0, 20_000), 10_000);
    assert_eq!(f.progress_calls(), 100);
    // If the video is 0.1 s long, playback cannot go on.
    assert!(!f.can_play(TimeDelta::ZERO, TimeDelta::from_secs_f64(0.01), 1.0));
    // If the video is 1000 s long, playback can go on.
    assert!(f.can_play(TimeDelta::ZERO, TimeDelta::from_secs(1000), 1.0));
}
