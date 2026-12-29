// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Stands in for the `UMA_HISTOGRAM_*` macros and `base::Uma*` functions.
//!
//! Each call records one sample, as the value that C++ would record: 0 or 1
//! for a boolean, the numeric value for an enum, milliseconds for a time. The
//! samples are kept per thread, so that tests of a thread see only their own
//! samples. [`histograms`] returns them.
//!
//! The samples are stored raw. The C++ `UMA_HISTOGRAM_CUSTOM_COUNTS` and
//! `UMA_HISTOGRAM_CUSTOM_TIMES` macros have a minimum and a maximum. The
//! enumeration and percentage macros have a boundary. Each puts a sample
//! outside its range into an underflow or overflow bucket, so bucket counts
//! here can differ from C++, although the sample values are the same. The
//! boolean and sparse histograms do not clamp.

use std::cell::RefCell;

use chromium_base::metrics::Histograms;

thread_local! {
    static HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// Records one sample in the histogram `name`.
pub fn record(name: &str, sample: i64) {
    HISTOGRAMS.with(|histograms| histograms.borrow().record(name, sample));
}

/// The samples of this thread. The clones share the samples, so later calls
/// to [`record`] on this thread also show in the returned value.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Records a boolean sample: 1 for true, 0 for false.
pub fn record_bool(name: &str, sample: bool) {
    record(name, i64::from(sample));
}

/// Converts a count to a sample, saturating at `i64::MAX`.
pub fn count_sample(count: usize) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_per_thread() {
        record("uma.test.Sample", 3);
        record_bool("uma.test.Bool", true);
        assert_eq!(vec![3], histograms().samples("uma.test.Sample"));
        assert_eq!(vec![1], histograms().samples("uma.test.Bool"));
        let other = std::thread::spawn(|| histograms().total("uma.test.Sample"));
        assert_eq!(0, other.join().unwrap_or(usize::MAX));
    }

    #[test]
    fn count_saturates() {
        assert_eq!(7, count_sample(7));
        assert_eq!(i64::MAX, count_sample(usize::MAX));
    }
}
