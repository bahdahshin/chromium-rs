// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/audio/input_glitch_counter.h` and
//! `services/audio/input_glitch_counter.cc`.
//!
//! The C++ class records to the global UMA histograms. Here the histograms are
//! passed to the constructor as a [`chromium_base::metrics::Histograms`], which
//! records each value under the histogram name. The `UmaHistogramCounts1000` and
//! `UmaHistogramEnumeration` calls become a plain record of the value.

use chromium_base::metrics::Histograms;
use chromium_base::token::{Random, UnguessableToken};

/// `kSampleInterval`: the number of write calls in one sample period. For 10 ms
/// buffers this is 10 seconds.
const SAMPLE_INTERVAL: usize = 1000;

const DROPPED_DATA_10S_INTERVALS: &str = "Media.AudioCapturerDroppedData10sIntervals";
const MISSED_READ_DEADLINE_10S_INTERVALS: &str =
    "Media.AudioCapturerMissedReadDeadline10sIntervals";
const DROPPED_DATA_BELOW_10S: &str = "Media.AudioCapturerDroppedDataBelow10s";
const MISSED_READ_DEADLINE_BELOW_10S: &str = "Media.AudioCapturerMissedReadDeadlineBelow10s";
const AUDIO_GLITCHES: &str = "Media.AudioCapturerAudioGlitches";

/// `AudioGlitchResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudioGlitchResult {
    NoGlitches = 0,
    Glitches = 1,
}

/// `InputGlitchCounter::Sample`: counts over a 10 second interval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Sample {
    /// Counts the number of times `InputSyncWriter::Write()` was called and the
    /// shared memory was full.
    missed_read_deadline_count: usize,
    /// Counts the number of times data was dropped, because the fifo or the socket
    /// buffer was full.
    dropped_data_count: usize,
}

/// `InputGlitchCounter::GlobalSample`: the counts for the whole stream, with the
/// trailing errors that are subtracted when the stream is torn down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct GlobalSample {
    sample: Sample,
    /// Error counts that occur while the renderer process is being shut down.
    trailing_missed_read_deadline_count: usize,
    trailing_dropped_data_count: usize,
}

/// `InputGlitchCounter`: logs audio glitch data at 10 second intervals. When it
/// is dropped, it logs how much data was dropped to `log_callback`.
pub struct InputGlitchCounter {
    /// `write_count_`: the number of calls to `ReportMissedReadDeadline()`.
    write_count: usize,
    /// `current_sample_`: the current, incomplete sample.
    current_sample: Sample,
    /// `complete_samples_`: samples that are ready to be uploaded, once they are
    /// sure to contain no trailing errors.
    complete_samples: Vec<Sample>,
    /// `global_sample_`: the data for the whole lifetime of the stream.
    global_sample: GlobalSample,
    /// `id_`.
    id: UnguessableToken,
    /// `log_callback_`.
    log_callback: Box<dyn Fn(&str)>,
    /// The histograms that the C++ code records to globally.
    histograms: Histograms,
}

impl InputGlitchCounter {
    /// Creates the counter. `random` makes the token that identifies the stream in
    /// the log. The C++ code calls `UnguessableToken::Create()`.
    pub fn new(
        log_callback: Box<dyn Fn(&str)>,
        histograms: Histograms,
        random: &dyn Random,
    ) -> Self {
        Self {
            write_count: 0,
            current_sample: Sample::default(),
            // Reserve one minute of complete samples (assuming 10 ms buffers).
            complete_samples: Vec::with_capacity(6),
            global_sample: GlobalSample::default(),
            id: UnguessableToken::create(random),
            log_callback,
            histograms,
        }
    }

    /// `ReportDroppedData()`. `dropped_data` is `false` when the data was written
    /// to shared memory. `true` means data was dropped, typically because the fifo
    /// or socket buffer is full.
    pub fn report_dropped_data(&mut self, dropped_data: bool) {
        if dropped_data {
            self.current_sample.dropped_data_count += 1;
            self.global_sample.sample.dropped_data_count += 1;
            self.global_sample.trailing_dropped_data_count += 1;
        } else {
            // Since data was just successfully written, the receiver is still alive, so
            // there should not be any trailing errors. Upload any complete samples.
            self.global_sample.trailing_dropped_data_count = 0;
            self.global_sample.trailing_missed_read_deadline_count = 0;
            self.upload_complete_samples();
        }
    }

    /// `ReportMissedReadDeadline()`. Reports a call to `InputSyncWriter::Write()`,
    /// and whether the reader met the read deadline.
    pub fn report_missed_read_deadline(&mut self, missed_read_deadline: bool) {
        self.write_count += 1;
        if missed_read_deadline {
            self.current_sample.missed_read_deadline_count += 1;
            self.global_sample.sample.missed_read_deadline_count += 1;
            self.global_sample.trailing_missed_read_deadline_count += 1;
        }
        // At the end of the sample window, the current sample is queued to be
        // uploaded, and a new sample is started.
        if self.write_count.is_multiple_of(SAMPLE_INTERVAL) {
            // The sample is uploaded once it is known to contain no trailing errors.
            self.complete_samples.push(self.current_sample);
            self.current_sample = Sample::default();
        }
    }

    /// `UploadCompleteSamples()`.
    fn upload_complete_samples(&mut self) {
        for sample in &self.complete_samples {
            self.histograms
                .record(DROPPED_DATA_10S_INTERVALS, sample.dropped_data_count as i64);
            self.histograms.record(
                MISSED_READ_DEADLINE_10S_INTERVALS,
                sample.missed_read_deadline_count as i64,
            );
        }
        self.complete_samples.clear();
    }
}

impl Drop for InputGlitchCounter {
    /// The C++ destructor. It subtracts the trailing errors of the teardown period,
    /// then logs and records the totals.
    fn drop(&mut self) {
        // The C++ `DCHECK_GE`s hold, because trailing counts are only ever
        // incremented together with the totals they belong to.
        debug_assert!(self.write_count >= self.global_sample.trailing_missed_read_deadline_count);
        debug_assert!(
            self.global_sample.sample.missed_read_deadline_count
                >= self.global_sample.trailing_missed_read_deadline_count
        );
        debug_assert!(
            self.global_sample.sample.dropped_data_count
                >= self.global_sample.trailing_dropped_data_count
        );
        self.write_count -= self.global_sample.trailing_missed_read_deadline_count;
        self.global_sample.sample.missed_read_deadline_count -=
            self.global_sample.trailing_missed_read_deadline_count;
        self.global_sample.sample.dropped_data_count -=
            self.global_sample.trailing_dropped_data_count;

        // Log whether or not there was any dropped data at all (before the teardown
        // period).
        let result = if self.global_sample.sample.dropped_data_count == 0 {
            AudioGlitchResult::NoGlitches
        } else {
            AudioGlitchResult::Glitches
        };
        self.histograms.record(AUDIO_GLITCHES, result as i64);

        let log_string = format!(
            "AISW::~InputGlitchCounter => (number of detected audio glitches: {} out of {}) [id={}]",
            self.global_sample.sample.dropped_data_count, self.write_count, self.id
        );
        (self.log_callback)(&log_string);

        if self.write_count < SAMPLE_INTERVAL {
            // The stream without trailing glitches is shorter than SAMPLE_INTERVAL
            // callbacks, so UploadCompleteSamples() has never uploaded anything.
            self.histograms.record(
                DROPPED_DATA_BELOW_10S,
                self.global_sample.sample.dropped_data_count as i64,
            );
            self.histograms.record(
                MISSED_READ_DEADLINE_BELOW_10S,
                self.global_sample.sample.missed_read_deadline_count as i64,
            );
        }
        // All remaining complete samples are dropped without a record, since they
        // consist of trailing glitches.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A fixed random source for the token.
    struct FixedRandom;

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            0x0123_4567_89ab_cdef
        }
    }

    fn counter_with(histograms: &Histograms) -> InputGlitchCounter {
        InputGlitchCounter::new(Box::new(|_s: &str| {}), histograms.clone(), &FixedRandom)
    }

    #[test]
    fn interval_histograms() {
        let histograms = Histograms::default();
        let mut counter = counter_with(&histograms);
        for i in 0..1000 {
            // Miss 5 of the first 1000 deadlines.
            counter.report_missed_read_deadline(i % (1000 / 5) == 0);
            // Drop 2 of the first 1000 data blocks.
            counter.report_dropped_data(i % (1000 / 2) == 0);
        }
        assert_eq!(histograms.samples(DROPPED_DATA_10S_INTERVALS), vec![2]);
        assert_eq!(
            histograms.samples(MISSED_READ_DEADLINE_10S_INTERVALS),
            vec![5]
        );
        for i in 0..1000 {
            // Miss 10 of the second 1000 deadlines.
            counter.report_missed_read_deadline(i % (1000 / 10) == 0);
            // Drop 4 of the second 1000 data blocks.
            counter.report_dropped_data(i % (1000 / 4) == 0);
        }
        assert_eq!(histograms.total(DROPPED_DATA_10S_INTERVALS), 2);
        assert_eq!(histograms.count(DROPPED_DATA_10S_INTERVALS, 4), 1);
        assert_eq!(histograms.total(MISSED_READ_DEADLINE_10S_INTERVALS), 2);
        assert_eq!(histograms.count(MISSED_READ_DEADLINE_10S_INTERVALS, 10), 1);

        // Since the stream lasted for longer than 10 seconds, no histograms for less
        // than 10 seconds are uploaded.
        drop(counter);
        assert_eq!(histograms.total(DROPPED_DATA_BELOW_10S), 0);
        assert_eq!(histograms.total(MISSED_READ_DEADLINE_BELOW_10S), 0);
    }

    #[test]
    fn below_10s_histograms() {
        let histograms = Histograms::default();
        let mut counter = counter_with(&histograms);
        for i in 0..100 {
            // Miss 5 of the first 100 deadlines.
            counter.report_missed_read_deadline(i % (100 / 5) == 0);
            // Drop 2 of the first 100 data blocks.
            counter.report_dropped_data(i % (100 / 2) == 0);
        }
        // Report 30 seconds of trailing errors. They are not reflected in the
        // histograms.
        for _ in 0..3000 {
            counter.report_dropped_data(true);
            counter.report_missed_read_deadline(true);
        }
        assert_eq!(histograms.total(DROPPED_DATA_BELOW_10S), 0);
        assert_eq!(histograms.total(MISSED_READ_DEADLINE_BELOW_10S), 0);
        drop(counter);
        assert_eq!(histograms.samples(DROPPED_DATA_BELOW_10S), vec![2]);
        assert_eq!(histograms.samples(MISSED_READ_DEADLINE_BELOW_10S), vec![5]);
        // The stream was shorter than 10 seconds, so no 10 second data is logged.
        assert_eq!(histograms.total(DROPPED_DATA_10S_INTERVALS), 0);
        assert_eq!(histograms.total(MISSED_READ_DEADLINE_10S_INTERVALS), 0);
    }

    #[test]
    fn binary_glitch_metric_true() {
        let histograms = Histograms::default();
        let mut counter = counter_with(&histograms);
        counter.report_dropped_data(true);
        counter.report_dropped_data(false);
        drop(counter);
        assert_eq!(histograms.samples(AUDIO_GLITCHES), vec![1]);
    }

    #[test]
    fn binary_glitch_metric_false() {
        let histograms = Histograms::default();
        let mut counter = counter_with(&histograms);
        // This drop is considered trailing.
        counter.report_dropped_data(true);
        drop(counter);
        assert_eq!(histograms.samples(AUDIO_GLITCHES), vec![0]);
    }

    #[test]
    fn log_callback_receives_summary() {
        let histograms = Histograms::default();
        let logs = Rc::new(RefCell::new(Vec::new()));
        let logs2 = Rc::clone(&logs);
        let mut counter = InputGlitchCounter::new(
            Box::new(move |s: &str| logs2.borrow_mut().push(s.to_string())),
            histograms,
            &FixedRandom,
        );
        counter.report_missed_read_deadline(false);
        drop(counter);
        let logs = logs.borrow();
        assert_eq!(logs.len(), 1);
        assert!(logs[0].contains("out of 1)"), "{}", logs[0]);
    }
}
