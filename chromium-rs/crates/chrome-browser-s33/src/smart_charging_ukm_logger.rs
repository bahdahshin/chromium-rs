// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/power/smart_charging/smart_charging_ukm_logger.{h,cc}`.
//!
//! The protocol buffers `power_manager.UserChargingEvent` and
//! `power_manager.ChargeHistoryState` are not in the source tree and not in
//! `chromium-proto`, so they are modelled here by their fields as the C++ reads
//! them. Each `has_*()` of the C++ is an `Option`. The UKM entries are built with
//! `UkmEntryBuilder`, and the event and metric names are the names of the C++
//! builder classes and setters, since `ukm.xml` is not in the source tree.
//! `ukm::UkmRecorder::Get()` is the `recorder` argument, and `time_of_call` is
//! the `time_of_call` argument.

use chromium_base::time::{Time, TimeDelta};
use services_metrics_s1::ukm_source_id::no_url_source_id;
use services_network_s8::metrics::public::cpp::ukm_entry_builder::UkmEntryBuilder;
use services_network_s8::metrics::public::cpp::ukm_recorder::UkmRecorder;
use services_tracing_s4::metrics_utils::get_linear_bucket_min;

/// The bucket size of the minute and the day metrics.
const BUCKET_SIZE: i32 = 15;

/// `power_manager.UserChargingEvent.Event`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Event {
    pub event_id: i64,
    pub reason: i64,
}

/// `power_manager.UserChargingEvent.Features`. Each field is set only if the
/// message has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Features {
    pub battery_percentage: Option<i64>,
    pub time_since_last_charge_minutes: Option<i64>,
    pub duration_of_last_charge_minutes: Option<i64>,
    pub battery_percentage_of_last_charge: Option<i64>,
    pub battery_percentage_before_last_charge: Option<i64>,
    pub time_of_the_day_minutes: Option<i64>,
    pub day_of_week: Option<i64>,
    pub day_of_month: Option<i64>,
    pub month: Option<i64>,
    pub timezone_difference_from_last_charge_hours: Option<i64>,
    pub device_type: Option<i64>,
    pub device_mode: Option<i64>,
    pub num_recent_key_events: Option<i64>,
    pub num_recent_mouse_events: Option<i64>,
    pub num_recent_touch_events: Option<i64>,
    pub num_recent_stylus_events: Option<i64>,
    pub duration_recent_video_playing_minutes: Option<i64>,
    pub duration_recent_audio_playing_minutes: Option<i64>,
    pub screen_brightness_percent: Option<i64>,
    pub voltage_mv: Option<i64>,
    pub halt_from_last_charge: Option<bool>,
    pub is_charging: Option<bool>,
}

/// `power_manager.UserChargingEvent`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UserChargingEvent {
    pub event: Event,
    pub features: Features,
}

/// `power_manager.ChargeHistoryState.ChargeEvent`. Times are in microseconds
/// since the Windows epoch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChargeEvent {
    pub start_time: Option<i64>,
    /// In microseconds.
    pub duration: Option<i64>,
}

/// `power_manager.ChargeHistoryState.DailyChargeHistory`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DailyChargeHistory {
    /// UTC midnight, in microseconds since the Windows epoch.
    pub utc_midnight: Option<i64>,
    /// In microseconds.
    pub time_on_ac: Option<i64>,
    pub time_full_on_ac: Option<i64>,
    pub hold_time_on_ac: Option<i64>,
}

/// `power_manager.ChargeHistoryState`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChargeHistoryState {
    pub charge_event: Vec<ChargeEvent>,
    pub daily_history: Vec<DailyChargeHistory>,
}

/// `base::Time::FromDeltaSinceWindowsEpoch`. `Time` counts from the Windows
/// epoch too.
fn time_from_delta_since_windows_epoch(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

/// `Time::UTCMidnight()`. The Windows epoch is a UTC midnight, so the UTC
/// midnight is the start of the day that counts from it.
fn utc_midnight(time: Time) -> Time {
    const DAY_MICROS: i64 = 24 * 60 * 60 * 1_000_000;
    let micros = time.since_origin().in_micros();
    Time::from_origin(TimeDelta::from_micros(
        micros.div_euclid(DAY_MICROS) * DAY_MICROS,
    ))
}

/// `SmartChargingUkmLogger`. It has no state.
#[derive(Debug, Default)]
pub struct SmartChargingUkmLogger;

impl SmartChargingUkmLogger {
    pub fn new() -> Self {
        Self
    }

    /// `LogEvent`. Records the event and the charge history with one source id
    /// and one event id.
    pub fn log_event(
        &self,
        recorder: &dyn UkmRecorder,
        user_charging_event: &UserChargingEvent,
        charge_history: &ChargeHistoryState,
        time_of_call: Time,
    ) {
        let source_id = no_url_source_id();
        // The same source id and event id link the event and the history.
        let event_id = user_charging_event.event.event_id;
        let mut smart_charging = UkmEntryBuilder::new(source_id, "SmartCharging");
        smart_charging.set_metric("EventId", event_id);
        smart_charging.set_metric("Reason", user_charging_event.event.reason);
        let features = &user_charging_event.features;
        let metrics: [(&str, Option<i64>); 20] = [
            ("BatteryPercentage", features.battery_percentage),
            (
                "TimeSinceLastCharge",
                features.time_since_last_charge_minutes,
            ),
            (
                "DurationOfLastCharge",
                features.duration_of_last_charge_minutes,
            ),
            (
                "BatteryPercentageOfLastCharge",
                features.battery_percentage_of_last_charge,
            ),
            (
                "BatteryPercentageBeforeLastCharge",
                features.battery_percentage_before_last_charge,
            ),
            ("TimeOfTheDay", features.time_of_the_day_minutes),
            ("DayOfWeek", features.day_of_week),
            ("DayOfMonth", features.day_of_month),
            ("Month", features.month),
            (
                "TimezoneDifferenceFromLastCharge",
                features.timezone_difference_from_last_charge_hours,
            ),
            ("DeviceType", features.device_type),
            ("DeviceMode", features.device_mode),
            ("NumRecentKeyEvents", features.num_recent_key_events),
            ("NumRecentMouseEvents", features.num_recent_mouse_events),
            ("NumRecentTouchEvents", features.num_recent_touch_events),
            ("NumRecentStylusEvents", features.num_recent_stylus_events),
            (
                "DurationRecentVideoPlaying",
                features.duration_recent_video_playing_minutes,
            ),
            (
                "DurationRecentAudioPlaying",
                features.duration_recent_audio_playing_minutes,
            ),
            (
                "ScreenBrightnessPercent",
                features.screen_brightness_percent,
            ),
            ("Voltage", features.voltage_mv),
        ];
        for (name, value) in metrics {
            if let Some(value) = value {
                smart_charging.set_metric(name, value);
            }
        }
        if let Some(halt) = features.halt_from_last_charge {
            smart_charging.set_metric("HaltFromLastCharge", i64::from(halt));
        }
        if let Some(charging) = features.is_charging {
            smart_charging.set_metric("IsCharging", i64::from(charging));
        }
        smart_charging.record(Some(recorder));

        let charge_event_size = charge_history.charge_event.len() as i64;
        for (i, charge_event) in charge_history.charge_event.iter().enumerate() {
            let mut charge_event_history = UkmEntryBuilder::new(source_id, "ChargeEventHistory");
            charge_event_history.set_metric("EventId", event_id);
            charge_event_history.set_metric("ChargeEventHistoryIndex", i as i64);
            charge_event_history.set_metric("ChargeEventHistorySize", charge_event_size);
            if let Some(start_time) = charge_event.start_time {
                let minutes =
                    (time_of_call - time_from_delta_since_windows_epoch(start_time)).in_minutes();
                charge_event_history.set_metric(
                    "ChargeEventHistoryStartTime",
                    get_linear_bucket_min(minutes, BUCKET_SIZE),
                );
            }
            if let Some(duration) = charge_event.duration {
                let minutes = TimeDelta::from_micros(duration).in_minutes();
                charge_event_history.set_metric(
                    "ChargeEventHistoryDuration",
                    get_linear_bucket_min(minutes, BUCKET_SIZE),
                );
            }
            charge_event_history.record(Some(recorder));
        }

        let daily_history_size = charge_history.daily_history.len() as i64;
        for (i, daily) in charge_history.daily_history.iter().enumerate() {
            let mut daily_summary = UkmEntryBuilder::new(source_id, "DailyChargeSummary");
            daily_summary.set_metric("EventId", event_id);
            daily_summary.set_metric("DailySummaryIndex", i as i64);
            daily_summary.set_metric("DailySummarySize", daily_history_size);
            if let Some(midnight) = daily.utc_midnight {
                let hours = (utc_midnight(time_of_call)
                    - time_from_delta_since_windows_epoch(midnight))
                .in_hours();
                daily_summary.set_metric("DailySummaryNumDaysDistance", hours / 24);
            }
            if let Some(time_on_ac) = daily.time_on_ac {
                let minutes = TimeDelta::from_micros(time_on_ac).in_minutes();
                daily_summary.set_metric(
                    "DailySummaryTimeOnAc",
                    get_linear_bucket_min(minutes, BUCKET_SIZE),
                );
            }
            if let Some(time_full_on_ac) = daily.time_full_on_ac {
                let minutes = TimeDelta::from_micros(time_full_on_ac).in_minutes();
                daily_summary.set_metric(
                    "DailySummaryTimeFullOnAc",
                    get_linear_bucket_min(minutes, BUCKET_SIZE),
                );
            }
            if let Some(hold_time_on_ac) = daily.hold_time_on_ac {
                let minutes = TimeDelta::from_micros(hold_time_on_ac).in_minutes();
                daily_summary.set_metric(
                    "DailySummaryHoldTimeOnAc",
                    get_linear_bucket_min(minutes, BUCKET_SIZE),
                );
            }
            daily_summary.record(Some(recorder));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};

    use chromium_base::metrics_hashes::hash_metric_name;
    use chromium_base::observers::ObserverList;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
    use services_metrics_s1::ukm_source_id::SourceId;
    use services_network_s8::metrics::public::cpp::ukm_recorder::{AppType, Observer, UkmRecorder};
    use services_tracing_s4::ukm_source::NavigationData;
    use url_s2::gurl::GURL;

    use super::*;

    const MINUTE: i64 = 60 * 1_000_000;
    const DAY: i64 = 24 * 60 * MINUTE;

    /// Stands in for the `ukm::UkmRecorder` of the test harness: it keeps the
    /// entries that are recorded, in order.
    #[derive(Default)]
    struct FakeRecorder {
        observers: ObserverList<dyn Observer>,
        entries: RefCell<Vec<UkmEntry>>,
    }

    impl UkmRecorder for FakeRecorder {
        fn observers(&self) -> &ObserverList<dyn Observer> {
            &self.observers
        }
        fn add_entry(&self, entry: Box<UkmEntry>) {
            self.entries.borrow_mut().push(*entry);
        }
        fn record_web_dx_features(&self, _: SourceId, _: &BTreeSet<i32>, _: usize) {}
        fn update_source_url(&self, _: SourceId, _: &GURL) {}
        fn update_app_url(&self, _: SourceId, _: &GURL, _: AppType) {}
        fn record_navigation(&self, _: SourceId, _: &NavigationData) {}
        fn mark_source_for_deletion(&self, _: SourceId) {}
    }

    impl FakeRecorder {
        /// `NumNewEntriesRecorded`: the entries of one event name.
        fn entries_named(&self, event_name: &str) -> Vec<BTreeMap<u64, i64>> {
            self.entries
                .borrow()
                .iter()
                .filter(|entry| entry.event_hash == hash_metric_name(event_name))
                .map(|entry| entry.metrics.clone())
                .collect()
        }
    }

    /// `ExpectNewEntry`: each expected metric has its value in the entry.
    fn assert_metrics(metrics: &BTreeMap<u64, i64>, expected: &[(&str, i64)]) {
        for (name, value) in expected {
            assert_eq!(
                Some(value),
                metrics.get(&hash_metric_name(name)),
                "metric {name}"
            );
        }
    }

    /// The time of the call, at 10:00 UTC on day 400 after the Windows epoch.
    fn time_of_call() -> Time {
        Time::from_origin(TimeDelta::from_micros(400 * DAY + 10 * 60 * MINUTE))
    }

    fn event(event_id: i64, reason: i64) -> UserChargingEvent {
        UserChargingEvent {
            event: Event { event_id, reason },
            features: Features::default(),
        }
    }

    #[test]
    fn test_record_correctly() {
        let mut user_charging_event = event(5, 1);
        user_charging_event.features = Features {
            battery_percentage: Some(35),
            time_since_last_charge_minutes: Some(128),
            duration_of_last_charge_minutes: Some(47),
            battery_percentage_of_last_charge: Some(80),
            battery_percentage_before_last_charge: Some(19),
            time_of_the_day_minutes: Some(620),
            day_of_week: Some(3),
            day_of_month: Some(27),
            month: Some(8),
            timezone_difference_from_last_charge_hours: Some(-5),
            device_type: Some(4),
            device_mode: Some(3),
            num_recent_key_events: Some(75),
            num_recent_mouse_events: Some(235),
            num_recent_touch_events: Some(139),
            num_recent_stylus_events: Some(92),
            duration_recent_video_playing_minutes: Some(4),
            duration_recent_audio_playing_minutes: Some(8),
            screen_brightness_percent: Some(23),
            voltage_mv: Some(3500),
            halt_from_last_charge: Some(true),
            is_charging: Some(true),
        };
        let now = time_of_call().since_origin().in_micros();
        let charge_history = ChargeHistoryState {
            charge_event: vec![ChargeEvent {
                start_time: Some(now - 2_100_000_000),
                duration: Some(7_200_000_000),
            }],
            daily_history: vec![DailyChargeHistory {
                utc_midnight: Some(now - now.rem_euclid(DAY) - 172_800_000_000),
                time_on_ac: Some(5_700_000_000),
                time_full_on_ac: Some(1_900_000_000),
                hold_time_on_ac: Some(4_000_000_000),
            }],
        };
        let recorder = FakeRecorder::default();

        SmartChargingUkmLogger::new().log_event(
            &recorder,
            &user_charging_event,
            &charge_history,
            time_of_call(),
        );

        let smart_charging = recorder.entries_named("SmartCharging");
        let charge_events = recorder.entries_named("ChargeEventHistory");
        let daily_summaries = recorder.entries_named("DailyChargeSummary");
        assert_eq!(1, smart_charging.len());
        assert_eq!(1, charge_events.len());
        assert_eq!(1, daily_summaries.len());

        assert_metrics(
            &smart_charging[0],
            &[
                ("EventId", 5),
                ("Reason", 1),
                ("BatteryPercentage", 35),
                ("TimeSinceLastCharge", 128),
                ("DurationOfLastCharge", 47),
                ("BatteryPercentageOfLastCharge", 80),
                ("BatteryPercentageBeforeLastCharge", 19),
                ("TimeOfTheDay", 620),
                ("DayOfWeek", 3),
                ("DayOfMonth", 27),
                ("Month", 8),
                ("TimezoneDifferenceFromLastCharge", -5),
                ("DeviceType", 4),
                ("DeviceMode", 3),
                ("NumRecentKeyEvents", 75),
                ("NumRecentMouseEvents", 235),
                ("NumRecentTouchEvents", 139),
                ("NumRecentStylusEvents", 92),
                ("DurationRecentVideoPlaying", 4),
                ("DurationRecentAudioPlaying", 8),
                ("ScreenBrightnessPercent", 23),
                ("HaltFromLastCharge", 1),
                ("IsCharging", 1),
            ],
        );
        // The voltage is set by the C++ too.
        assert_metrics(&smart_charging[0], &[("Voltage", 3500)]);
        assert_metrics(
            &charge_events[0],
            &[
                ("EventId", 5),
                ("ChargeEventHistorySize", 1),
                ("ChargeEventHistoryIndex", 0),
                ("ChargeEventHistoryDuration", 120),
                ("ChargeEventHistoryStartTime", 30),
            ],
        );
        assert_metrics(
            &daily_summaries[0],
            &[
                ("EventId", 5),
                ("DailySummarySize", 1),
                ("DailySummaryIndex", 0),
                ("DailySummaryHoldTimeOnAc", 60),
                ("DailySummaryTimeOnAc", 90),
                ("DailySummaryTimeFullOnAc", 30),
                ("DailySummaryNumDaysDistance", 2),
            ],
        );
    }

    #[test]
    fn test_record_with_multiple_items() {
        let user_charging_event = event(101, 1);
        let now = time_of_call().since_origin().in_micros();
        let charge_history = ChargeHistoryState {
            charge_event: (0..50)
                .map(|_| ChargeEvent {
                    start_time: Some(now - 1_800_000_000),
                    duration: Some(7_200_000_000),
                })
                .collect(),
            daily_history: (0..30)
                .map(|_| DailyChargeHistory {
                    utc_midnight: Some(now - now.rem_euclid(DAY) - 172_800_000_000),
                    time_on_ac: Some(5_400_000_000),
                    time_full_on_ac: Some(1_800_000_000),
                    hold_time_on_ac: Some(3_600_000_000),
                })
                .collect(),
        };
        let recorder = FakeRecorder::default();

        SmartChargingUkmLogger::new().log_event(
            &recorder,
            &user_charging_event,
            &charge_history,
            time_of_call(),
        );

        let smart_charging = recorder.entries_named("SmartCharging");
        let charge_events = recorder.entries_named("ChargeEventHistory");
        let daily_summaries = recorder.entries_named("DailyChargeSummary");
        assert_eq!(1, smart_charging.len());
        assert_eq!(50, charge_events.len());
        assert_eq!(30, daily_summaries.len());
        assert_metrics(&smart_charging[0], &[("EventId", 101), ("Reason", 1)]);
        for (i, metrics) in charge_events.iter().enumerate() {
            assert_metrics(
                metrics,
                &[
                    ("EventId", 101),
                    ("ChargeEventHistorySize", 50),
                    ("ChargeEventHistoryIndex", i as i64),
                    ("ChargeEventHistoryDuration", 120),
                    ("ChargeEventHistoryStartTime", 30),
                ],
            );
        }
        for (i, metrics) in daily_summaries.iter().enumerate() {
            assert_metrics(
                metrics,
                &[
                    ("EventId", 101),
                    ("DailySummarySize", 30),
                    ("DailySummaryIndex", i as i64),
                    ("DailySummaryHoldTimeOnAc", 60),
                    ("DailySummaryTimeOnAc", 90),
                    ("DailySummaryTimeFullOnAc", 30),
                    ("DailySummaryNumDaysDistance", 2),
                ],
            );
        }
    }
}
