// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/time_measurements.h` and
//! `.cc`.
//!
//! The C++ macros are functions here. The histograms are passed in, since there
//! is no global histogram registry. The bucket limits of the C++ histograms are
//! not kept, because [`Histograms`] records every sample. The C++ macros also
//! keep one histogram pointer per call site, which is not needed here.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

use std::ops::Deref;

use super::scoped_timers::{
    ScopedThreadTimers, ScopedTimerImpl, ScopedTimerImplFactory, ThreadTicksProvider,
    TimeTicksProvider,
};

/// Creates a sample as `int32_t` as C++ does when it passes an `int64_t` to
/// `HistogramBase::Add(Sample32)`: the value is cut to 32 bits.
fn add_sample_truncated(value: i64) -> i64 {
    i64::from(value as i32)
}

/// `ExportTimeDeltaToHistogram<is_microsec_precision>`: puts measurements into a
/// UMA histogram. With `MICROSECONDS` the sample is in microseconds, otherwise
/// in milliseconds.
pub struct ExportTimeDeltaToHistogram<const MICROSECONDS: bool> {
    histograms: Histograms,
    name: String,
}

impl<const MICROSECONDS: bool> ExportTimeDeltaToHistogram<MICROSECONDS> {
    /// Reports to the histogram `name` in `histograms`.
    pub fn new(histograms: &Histograms, name: &str) -> Self {
        Self {
            histograms: histograms.clone(),
            name: name.to_owned(),
        }
    }

    /// `operator()`: adds `duration` to the histogram.
    pub fn call(&self, duration: TimeDelta) {
        let sample = if MICROSECONDS {
            add_sample_truncated(duration.in_micros())
        } else {
            add_sample_truncated(duration.in_millis())
        };
        self.histograms.record(&self.name, sample);
    }
}

/// `ExportMillisecondsToHistogram`.
pub type ExportMillisecondsToHistogram = ExportTimeDeltaToHistogram<false>;

/// `ExportMicrosecondsToHistogram`.
pub type ExportMicrosecondsToHistogram = ExportTimeDeltaToHistogram<true>;

/// `ScopedUmaHistogramThreadTimer`: measures the thread time of its lifetime, in
/// milliseconds, and reports it to the histogram `name`.
pub struct ScopedUmaHistogramThreadTimer {
    scoped_uma_histogram_thread_timer:
        ScopedTimerImpl<ThreadTicksProvider, Box<dyn FnOnce(TimeDelta)>>,
}

impl ScopedUmaHistogramThreadTimer {
    /// `ScopedUmaHistogramThreadTimer(const std::string& name)`.
    pub fn new(histograms: &Histograms, name: &str) -> Self {
        let exporter = ExportMillisecondsToHistogram::new(histograms, name);
        Self {
            scoped_uma_histogram_thread_timer: ScopedThreadTimers::start(Box::new(move |d| {
                exporter.call(d)
            })),
        }
    }
}

/// `ScopedUmaHistogramMicroThreadTimer`: like [`ScopedUmaHistogramThreadTimer`],
/// but reports microseconds.
pub struct ScopedUmaHistogramMicroThreadTimer {
    scoped_uma_histogram_micro_thread_timer:
        ScopedTimerImpl<ThreadTicksProvider, Box<dyn FnOnce(TimeDelta)>>,
}

impl ScopedUmaHistogramMicroThreadTimer {
    /// `ScopedUmaHistogramMicroThreadTimer(const std::string& name)`.
    pub fn new(histograms: &Histograms, name: &str) -> Self {
        let exporter = ExportMicrosecondsToHistogram::new(histograms, name);
        Self {
            scoped_uma_histogram_micro_thread_timer: ScopedThreadTimers::start(Box::new(
                move |d| exporter.call(d),
            )),
        }
    }
}

impl Deref for ScopedUmaHistogramThreadTimer {
    type Target = ScopedTimerImpl<ThreadTicksProvider, Box<dyn FnOnce(TimeDelta)>>;

    fn deref(&self) -> &Self::Target {
        &self.scoped_uma_histogram_thread_timer
    }
}

impl Deref for ScopedUmaHistogramMicroThreadTimer {
    type Target = ScopedTimerImpl<ThreadTicksProvider, Box<dyn FnOnce(TimeDelta)>>;

    fn deref(&self) -> &Self::Target {
        &self.scoped_uma_histogram_micro_thread_timer
    }
}

/// `SCOPED_UMA_HISTOGRAM_THREAD_TIMER(name)`: a timer for the rest of the
/// scope, in milliseconds, with thread time.
pub fn scoped_uma_histogram_thread_timer(
    histograms: &Histograms,
    name: &str,
) -> ScopedUmaHistogramThreadTimer {
    ScopedUmaHistogramThreadTimer::new(histograms, name)
}

/// `SCOPED_UMA_HISTOGRAM_MICRO_THREAD_TIMER(name)`: like the function above, in
/// microseconds.
pub fn scoped_uma_histogram_micro_thread_timer(
    histograms: &Histograms,
    name: &str,
) -> ScopedUmaHistogramMicroThreadTimer {
    ScopedUmaHistogramMicroThreadTimer::new(histograms, name)
}

/// `SCOPED_UMA_HISTOGRAM_MICRO_TIMER(name)`: a timer for the rest of the scope,
/// in microseconds, with the monotonic clock.
pub fn scoped_uma_histogram_micro_timer(
    histograms: &Histograms,
    name: &str,
) -> ScopedTimerImpl<TimeTicksProvider, Box<dyn FnOnce(TimeDelta)>> {
    let exporter = ExportMicrosecondsToHistogram::new(histograms, name);
    ScopedTimerImplFactory::<TimeTicksProvider>::start(Box::new(move |d| exporter.call(d)))
}

/// `UMA_HISTOGRAM_MICRO_TIMES(name, sample)`.
pub fn uma_histogram_micro_times(histograms: &Histograms, name: &str, sample: TimeDelta) {
    uma_histogram_custom_micro_times(
        histograms,
        name,
        sample,
        TimeDelta::from_micros(1),
        TimeDelta::from_secs(1),
        50,
    );
}

/// `UMA_HISTOGRAM_CUSTOM_MICRO_TIMES(name, sample, min, max, bucket_count)`.
/// The bounds and bucket count are not kept, see the module documentation.
pub fn uma_histogram_custom_micro_times(
    histograms: &Histograms,
    name: &str,
    sample: TimeDelta,
    _min: TimeDelta,
    _max: TimeDelta,
    _bucket_count: usize,
) {
    histograms.record(name, add_sample_truncated(sample.in_micros()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subresource_filter::scoped_timers::ScopedTimers;

    #[test]
    fn thread_timer_reports_on_destruction() {
        let histograms = Histograms::default();
        {
            let _timer =
                ScopedUmaHistogramThreadTimer::new(&histograms, "ScopedTimers.ThreadTimer");
            assert_eq!(0, histograms.total("ScopedTimers.ThreadTimer"));
        }
        let expected = if ScopedThreadTimers::is_supported() {
            1
        } else {
            0
        };
        assert_eq!(expected, histograms.total("ScopedTimers.ThreadTimer"));
    }

    #[test]
    fn micro_thread_timer_reports_on_destruction() {
        let histograms = Histograms::default();
        {
            let _timer = ScopedUmaHistogramMicroThreadTimer::new(
                &histograms,
                "ScopedTimers.MicroThreadTimer",
            );
            assert_eq!(0, histograms.total("ScopedTimers.MicroThreadTimer"));
        }
        let expected = if ScopedThreadTimers::is_supported() {
            1
        } else {
            0
        };
        assert_eq!(expected, histograms.total("ScopedTimers.MicroThreadTimer"));
    }

    #[test]
    fn scoped_uma_histogram_macros() {
        let histograms = Histograms::default();
        {
            let _thread =
                scoped_uma_histogram_thread_timer(&histograms, "ScopedTimers.ThreadTimer");
            let _micro_thread = scoped_uma_histogram_micro_thread_timer(
                &histograms,
                "ScopedTimers.MicroThreadTimer",
            );
            let _micro = scoped_uma_histogram_micro_timer(&histograms, "ScopedTimers.MicroTimer");
            assert_eq!(0, histograms.total("ScopedTimers.ThreadTimer"));
            assert_eq!(0, histograms.total("ScopedTimers.MicroThreadTimer"));
            assert_eq!(0, histograms.total("ScopedTimers.MicroTimer"));
        }
        let expected = if ScopedTimers::is_supported() { 1 } else { 0 };
        assert_eq!(expected, histograms.total("ScopedTimers.MicroTimer"));
        let expected = if ScopedThreadTimers::is_supported() {
            1
        } else {
            0
        };
        assert_eq!(expected, histograms.total("ScopedTimers.ThreadTimer"));
        assert_eq!(expected, histograms.total("ScopedTimers.MicroThreadTimer"));
    }

    #[test]
    fn uma_histogram_micro_times_from_export_functor() {
        let histograms = Histograms::default();
        let export_histograms = histograms.clone();
        {
            let _timer = ScopedTimers::start(move |delta: TimeDelta| {
                uma_histogram_micro_times(&export_histograms, "ScopedTimers.MicroTimes", delta);
            });
            assert_eq!(0, histograms.total("ScopedTimers.MicroTimes"));
        }
        assert_eq!(1, histograms.total("ScopedTimers.MicroTimes"));
    }

    #[test]
    fn uma_histogram_micro_times_truncates_to_32_bits() {
        let histograms = Histograms::default();
        // 2^32 + 5 microseconds is cut to 5, as an int32 conversion does.
        let sample = TimeDelta::from_micros((1i64 << 32) + 5);
        uma_histogram_micro_times(&histograms, "A", sample);
        assert_eq!(vec![5], histograms.samples("A"));
    }
}
