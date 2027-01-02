// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feature_engagement/public/stats.h` and `stats.cc`.

use chromium_base::metrics::Histograms;

/// `feature_engagement::stats::ConfigParsingEvent`: the metrics of the
/// configuration parsing. The values are persisted to logs: do not renumber
/// them or reuse a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ConfigParsingEvent {
    /// The configuration is parsed correctly.
    Success = 0,
    /// The configuration is invalid after parsing.
    Failure = 1,
    /// Fails to parse the feature config because no field trial is found,
    /// and there was no checked in configuration.
    FailureNoFieldTrial = 2,
    /// Fails to parse the used event.
    FailureUsedEventParse = 3,
    /// Used event is missing.
    FailureUsedEventMissing = 4,
    /// Fails to parse the trigger event.
    FailureTriggerEventParse = 5,
    /// Trigger event is missing.
    FailureTriggerEventMissing = 6,
    /// Fails to parse other events.
    FailureOtherEventParse = 7,
    /// Fails to parse the session rate comparator.
    FailureSessionRateParse = 8,
    /// Fails to parse the availability comparator.
    FailureAvailabilityParse = 9,
    /// UnKnown key in configuration parameters.
    FailureUnknownKey = 10,
    /// Fails to parse the session rate impact.
    FailureSessionRateImpactParse = 11,
    /// Fails to parse the session rate impact.
    FailureSessionRateImpactUnknownFeature = 12,
    /// Fails to parse the tracking only flag.
    FailureTrackingOnlyParse = 13,
    /// Successfully read checked in configuration.
    SuccessFromSource = 14,
    /// Fails to parse the snooze parameters.
    FailureSnoozeParamsParse = 15,
    /// Fails to parse the blocked_by parameters.
    FailureBlockedByParse = 16,
    /// Fails to parse the blocked_by feature list.
    FailureBlockedByUnknownFeature = 17,
    /// Fails to parse the blocking parameters.
    FailureBlockingParse = 18,
    /// Fails to pare the groups parameter.
    FailureGroupsParse = 19,
    /// Fails to parse the groups parameter groups list.
    FailureGroupsUnknownGroup = 20,
    /// Fails to parse the `storage_type` parameter.
    FailureStorageTypeParse = 21,
}

impl ConfigParsingEvent {
    /// `ConfigParsingEvent::COUNT`: one past the last value.
    pub const COUNT: i32 = 22;
}

/// The name of the histogram of [`record_config_parsing_event`].
pub const CONFIG_PARSING_EVENT_HISTOGRAM: &str = "InProductHelp.Config.ParsingEvent";

/// `feature_engagement::stats::RecordConfigParsingEvent`.
pub fn record_config_parsing_event(histograms: &Histograms, event: ConfigParsingEvent) {
    histograms.record(CONFIG_PARSING_EVENT_HISTOGRAM, event as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_the_event_value() {
        let histograms = Histograms::default();
        record_config_parsing_event(&histograms, ConfigParsingEvent::FailureGroupsParse);
        record_config_parsing_event(&histograms, ConfigParsingEvent::Success);
        assert_eq!(1, histograms.count(CONFIG_PARSING_EVENT_HISTOGRAM, 19));
        assert_eq!(1, histograms.count(CONFIG_PARSING_EVENT_HISTOGRAM, 0));
        assert_eq!(2, histograms.total(CONFIG_PARSING_EVENT_HISTOGRAM));
        assert_eq!(22, ConfigParsingEvent::COUNT);
    }
}
