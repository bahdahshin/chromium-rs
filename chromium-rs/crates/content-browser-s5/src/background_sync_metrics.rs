// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_sync/background_sync_metrics`: the usage metrics
//! of the Background Sync API. The class is stateless, so it is only functions.

use chromium_base::metrics::Histograms;

/// The histogram of the results of one-shot sync events.
pub const ONE_SHOT_RESULT_PATTERN_HISTOGRAM: &str = "BackgroundSync.Event.OneShotResultPattern";

/// `BackgroundSyncMetrics::ResultPattern`. The histograms record these values, so
/// new entries are appended at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultPattern {
    SuccessForeground = 0,
    SuccessBackground = 1,
    FailedForeground = 2,
    FailedBackground = 3,
}

/// `RESULT_PATTERN_MAX`: the last value of the enum.
pub const RESULT_PATTERN_MAX: i64 = ResultPattern::FailedBackground as i64;

impl ResultPattern {
    /// The value that is recorded for the pattern.
    pub fn value(self) -> i64 {
        self as i64
    }
}

/// `EventResultToResultPattern`: the pattern of the result of one event.
fn event_result_to_result_pattern(success: bool, finished_in_foreground: bool) -> ResultPattern {
    match (success, finished_in_foreground) {
        (true, true) => ResultPattern::SuccessForeground,
        (true, false) => ResultPattern::SuccessBackground,
        (false, true) => ResultPattern::FailedForeground,
        (false, false) => ResultPattern::FailedBackground,
    }
}

/// `BackgroundSyncMetrics::RecordOneShotEventResult`: records the result of one
/// one-shot sync event in the histogram. The histograms are passed in, since
/// there is no global histogram state.
pub fn record_one_shot_event_result(
    histograms: &Histograms,
    success: bool,
    finished_in_foreground: bool,
) {
    histograms.record(
        ONE_SHOT_RESULT_PATTERN_HISTOGRAM,
        event_result_to_result_pattern(success, finished_in_foreground).value(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_record_one_shot_event_result() {
        let histograms = Histograms::default();
        record_one_shot_event_result(&histograms, true, true);
        assert_eq!(
            1,
            histograms.count(
                "BackgroundSync.Event.OneShotResultPattern",
                ResultPattern::SuccessForeground.value()
            )
        );
        record_one_shot_event_result(&histograms, false, false);
        assert_eq!(
            1,
            histograms.count(
                "BackgroundSync.Event.OneShotResultPattern",
                ResultPattern::FailedBackground.value()
            )
        );
    }

    #[test]
    fn patterns_keep_their_values() {
        assert_eq!(0, ResultPattern::SuccessForeground.value());
        assert_eq!(1, ResultPattern::SuccessBackground.value());
        assert_eq!(2, ResultPattern::FailedForeground.value());
        assert_eq!(3, ResultPattern::FailedBackground.value());
        assert_eq!(3, RESULT_PATTERN_MAX);
    }
}
