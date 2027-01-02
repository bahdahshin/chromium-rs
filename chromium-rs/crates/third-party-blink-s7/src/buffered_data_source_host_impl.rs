// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/media/buffered_data_source_host_impl.h`
//! and `.cc`.
//!
//! `BufferedDataSourceHostImpl` turns the byte ranges that a media data source
//! has loaded into estimated time ranges, and estimates the download rate and
//! whether playback can go on until the end without stalling. The unit tests are
//! in `buffered_data_source_host_impl/tests.rs`.
//!
//! The C++ keeps a `base::TickClock` pointer that the caller owns. Here the
//! clock is owned by the host, and a `TestClock` from `chromium-base` can be
//! kept by the test and shares its time with the copy in the host.

use std::collections::VecDeque;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use media_base_s1::timestamp_constants::{INFINITE_DURATION, NO_TIMESTAMP};
use media_base_s14::interval_map::{Interval, IntervalMap};
use media_base_s4::ranges::Ranges;

/// `BufferedDataSourceHost`: the interface of the data source that the host
/// gets the size and the loaded byte ranges through. Kept as a trait for the
/// tests.
pub trait BufferedDataSourceHost {
    /// `SetTotalBytes(int64_t)`: the total size of the media file.
    fn set_total_bytes(&mut self, total_bytes: i64);

    /// `AddBufferedByteRange(int64_t, int64_t)`: the byte range `[start, end]`
    /// has been buffered.
    fn add_buffered_byte_range(&mut self, start: i64, end: i64);
}

/// We want a relatively small window for estimating bandwidth, so that seeks
/// and pauses do not throw off the estimates.
const DOWNLOAD_HISTORY_WINDOW_SECONDS: TimeDelta = TimeDelta::from_secs(10);

/// Limits the number of entries in the rate estimator queue. 1024 entries
/// should be more than enough.
const DOWNLOAD_HISTORY_MAX_ENTRIES: usize = 1024;

/// If progress comes one byte at a time, progress updates are aggregated until
/// there are at least this many bytes.
const DOWNLOAD_HISTORY_MIN_BYTES_PER_ENTRY: u64 = 1000;

/// `BufferedDataSourceHostImpl`.
pub struct BufferedDataSourceHostImpl {
    /// Total size of the data source.
    total_bytes: i64,
    /// Buffered byte ranges, for estimating buffered time. The value is 1 for
    /// bytes that are buffered, 0 otherwise.
    buffered_byte_ranges: IntervalMap<i64, i32>,
    /// True when `add_buffered_byte_range` has been called more recently than
    /// `did_loading_progress`.
    loading_progress: bool,
    /// How much had been downloaded at a given time. Pruned to contain roughly
    /// the last 10 seconds of data.
    download_history: VecDeque<(TimeTicks, u64)>,
    progress_cb: Box<dyn FnMut()>,
    tick_clock: Box<dyn Clock>,
}

impl BufferedDataSourceHostImpl {
    /// `BufferedDataSourceHostImpl(base::RepeatingClosure, const base::TickClock*)`.
    pub fn new(progress_cb: Box<dyn FnMut()>, tick_clock: Box<dyn Clock>) -> Self {
        Self {
            total_bytes: 0,
            buffered_byte_ranges: IntervalMap::new(),
            loading_progress: false,
            download_history: VecDeque::new(),
            progress_cb,
            tick_clock,
        }
    }

    /// `AddBufferedTimeRanges(media::Ranges<base::TimeDelta>*, base::TimeDelta)`:
    /// translates the buffered byte ranges into time ranges and adds them to
    /// `buffered_time_ranges`.
    pub fn add_buffered_time_ranges(
        &self,
        buffered_time_ranges: &mut Ranges<TimeDelta>,
        media_duration: TimeDelta,
    ) {
        debug_assert!(media_duration != NO_TIMESTAMP);
        debug_assert!(media_duration != INFINITE_DURATION);
        if self.total_bytes != 0 && !self.buffered_byte_ranges.empty() {
            for (interval, value) in self.buffered_byte_ranges.iter() {
                if value != 0 {
                    buffered_time_ranges.add(
                        time_for_byte_offset(interval.begin, self.total_bytes, media_duration),
                        time_for_byte_offset(interval.end, self.total_bytes, media_duration),
                    );
                }
            }
        }
    }

    /// `DidLoadingProgress()`: whether bytes were loaded since the last call.
    /// The flag is cleared by the call.
    pub fn did_loading_progress(&mut self) -> bool {
        let ret = self.loading_progress;
        self.loading_progress = false;
        ret
    }

    /// `CanPlayThrough(base::TimeDelta, base::TimeDelta, double)`: whether there
    /// are enough buffered bytes to play from `current_position` to the end of
    /// the media without stalling, at `playback_rate`.
    pub fn can_play_through(
        &self,
        current_position: TimeDelta,
        media_duration: TimeDelta,
        playback_rate: f64,
    ) -> bool {
        debug_assert!(playback_rate >= 0.0);
        if self.total_bytes == 0
            || media_duration <= TimeDelta::ZERO
            || media_duration == INFINITE_DURATION
        {
            return false;
        }
        if current_position > media_duration {
            return true;
        }

        // `TimeDelta / TimeDelta` is a double ratio of the two microsecond
        // counts.
        let ratio = current_position.in_micros() as f64 / media_duration.in_micros() as f64;
        let byte_pos = ((self.total_bytes as f64 * ratio) as i64).max(0);
        let unloaded_bytes =
            self.unloaded_bytes_in_interval(&Interval::new(byte_pos, self.total_bytes));
        if unloaded_bytes == 0 {
            return true;
        }

        let download_rate = self.download_rate();
        download_rate > 0.0
            && ((unloaded_bytes as f64 / download_rate)
                < ((media_duration - current_position).in_secs_f64() / playback_rate))
    }

    /// `SetTickClockForTest(const base::TickClock*)`.
    pub fn set_tick_clock_for_test(&mut self, tick_clock: Box<dyn Clock>) {
        self.tick_clock = tick_clock;
    }

    /// `UnloadedBytesInInterval`: the number of bytes of `interval` that are not
    /// loaded yet.
    fn unloaded_bytes_in_interval(&self, interval: &Interval<i64>) -> i64 {
        let mut bytes: i64 = 0;
        let end = self.buffered_byte_ranges.end();
        let mut it = self.buffered_byte_ranges.find(interval.begin);
        while it != end {
            if it.interval_begin() >= interval.end {
                break;
            }
            if it.value() == 0 {
                let intersection = it.interval().intersect(interval);
                if !intersection.empty() {
                    bytes = bytes.wrapping_add(intersection.end.wrapping_sub(intersection.begin));
                }
            }
            it.increment();
        }
        bytes
    }

    /// `DownloadRate()`: an estimate of the download rate in bytes per second,
    /// or `0.0` when no estimate can be made.
    fn download_rate(&self) -> f64 {
        // With a very small history, any estimate is wildly inaccurate.
        if self.download_history.len() < 5 {
            return 0.0;
        }
        let back_bytes = match self.download_history.back() {
            Some(&(_, bytes)) => bytes,
            None => return 0.0,
        };

        // The data is bursty, so several points are very close together, and
        // they lead to an over-estimate. The point with the lowest download rate
        // among the first ones is used, which avoids the over-estimate.
        const VERY_LARGE_RATE: f64 = 1.0e20;
        let mut download_rate = VERY_LARGE_RATE;
        let count = (self.download_history.len() - 3).min(20);
        for i in 0..count {
            let (first_time, first_bytes) = match self.download_history.get(i) {
                Some(&entry) => entry,
                None => continue,
            };
            let downloaded_bytes = back_bytes.wrapping_sub(first_bytes) as i64;
            let now = self.tick_clock.now_ticks();
            let download_time = now - first_time;
            if download_time <= TimeDelta::ZERO {
                continue;
            }
            let rate = downloaded_bytes as f64 / download_time.in_secs_f64();
            // `std::min(download_rate, rate)`.
            if rate < download_rate {
                download_rate = rate;
            }
        }
        if download_rate == VERY_LARGE_RATE {
            0.0
        } else {
            download_rate
        }
    }

    /// `history_window` is exceeded: the oldest entry is more than the window
    /// before the newest.
    fn download_history_too_old(&self) -> bool {
        match (self.download_history.back(), self.download_history.front()) {
            (Some(&(newest, _)), Some(&(oldest, _))) => {
                newest - oldest > DOWNLOAD_HISTORY_WINDOW_SECONDS
            }
            _ => false,
        }
    }
}

/// `BufferedDataSourceHostImpl::AddBufferedByteRange` and the loading
/// progress that it records.
impl BufferedDataSourceHost for BufferedDataSourceHostImpl {
    fn set_total_bytes(&mut self, total_bytes: i64) {
        self.total_bytes = total_bytes;
    }

    fn add_buffered_byte_range(&mut self, start: i64, end: i64) {
        let new_bytes = self.unloaded_bytes_in_interval(&Interval::new(start, end));
        if new_bytes > 0 {
            self.loading_progress = true;
        }
        self.buffered_byte_ranges.set_interval(start, end, 1);

        let now = self.tick_clock.now_ticks();
        let mut bytes_so_far: i64 = 0;
        if let Some(&(_, bytes)) = self.download_history.back() {
            bytes_so_far = bytes as i64;
        }
        bytes_so_far = bytes_so_far.wrapping_add(new_bytes);

        // If the difference between the last entry and the one before it is
        // less than the minimum, the last entry is overwritten.
        let len = self.download_history.len();
        let overwrite_last = len > 1
            && match (
                self.download_history.back(),
                self.download_history.get(len - 2),
            ) {
                (Some(&(_, last_bytes)), Some(&(_, previous_bytes))) => {
                    last_bytes.wrapping_sub(previous_bytes) < DOWNLOAD_HISTORY_MIN_BYTES_PER_ENTRY
                }
                _ => false,
            };
        if overwrite_last {
            if let Some(last) = self.download_history.back_mut() {
                *last = (now, bytes_so_far as u64);
            }
        } else {
            self.download_history.push_back((now, bytes_so_far as u64));
        }
        debug_assert!(!self.download_history.is_empty());

        // Drop the entries that are too old.
        while self.download_history.len() > DOWNLOAD_HISTORY_MAX_ENTRIES
            || self.download_history_too_old()
        {
            self.download_history.pop_front();
        }
        (self.progress_cb)();
    }
}

/// `TimeForByteOffset`: the time at which the byte `byte_offset` of a file of
/// `total_bytes` is played, for a media of `duration`. The two ends are snapped,
/// where the approximation is poor.
fn time_for_byte_offset(byte_offset: i64, total_bytes: i64, duration: TimeDelta) -> TimeDelta {
    let position = byte_offset as f64 / total_bytes as f64;
    if position < 0.01 {
        return TimeDelta::ZERO;
    }
    if position > 0.99 {
        return duration;
    }
    TimeDelta::from_millis((position * duration.in_millis() as f64) as i64)
}

#[cfg(test)]
mod tests;
