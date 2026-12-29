// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/metrics_collector/
//! safe_browsing_metrics_collector.{h,cc}`.
//!
//! The collector records Safe Browsing events in the pref
//! `safebrowsing.event_timestamps`, logs daily histograms, and logs the
//! enhanced protection metrics when the user turns enhanced protection off.
//!
//! The C++ class uses `base::OneShotTimer` for its daily logging, and it
//! records histograms with the `UMA_HISTOGRAM_*` macros. Here, the timer is a
//! deadline that the host reads with [`SafeBrowsingMetricsCollector::logging_timer_deadline`]
//! and runs with [`SafeBrowsingMetricsCollector::run_logging_timer_if_due`].
//! The histograms go to a [`Histograms`] handle, which keeps the samples.
//!
//! `base::Time::Now()` is read from the [`Clock`] that the caller passes in.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_password_manager_s1::common::password_manager_pref_names::PASSWORD_LEAK_DETECTION_ENABLED;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{int64_to_value, value_to_int64};
use components_safe_browsing_s3::safe_browsing_prefs::{
    self as sb_prefs, prefs, SafeBrowsingState,
};
use components_signin_s1::threat_enums::ThreatSource;

/// `kMetricsLoggingIntervalDay`.
const METRICS_LOGGING_INTERVAL_DAY: i64 = 1;
/// `kTimestampsMaxLength`: the max length of event timestamps stored in pref.
const TIMESTAMPS_MAX_LENGTH: usize = 30;
/// `kEsbDisabledMetricsQuota`: the ESB disabled metrics are not logged more
/// than this many times in a week.
const ESB_DISABLED_METRICS_QUOTA: i32 = 3;
/// `kEventMaxDurationDay`: events older than this are removed from pref.
const EVENT_MAX_DURATION_DAY: i64 = 30;
/// `kEsbShortEnabledUpperBoundHours`.
const ESB_SHORT_ENABLED_UPPER_BOUND_HOURS: i64 = 1;
/// `kEsbLongEnabledLowerBoundHours`.
const ESB_LONG_ENABLED_LOWER_BOUND_HOURS: i64 = 24;

/// `NotificationRevocationSource`. The values are persisted to logs. Entries
/// should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum NotificationRevocationSource {
    SocialEngineeringBlocklist = 0,
    SafeBrowsingUnwantedRevocation = 1,
    StandardOneTapUnsubscribe = 2,
    SuspiciousWarningOneTapUnsubscribe = 3,
    DisruptiveAutoRevocation = 4,
    UserManuallyChangedSiteSetting = 5,
    Unknown = 6,
    SuspiciousContentAutoRevocation = 7,
}

impl NotificationRevocationSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SuspiciousContentAutoRevocation;
}

/// `SafeBrowsingMetricsCollector::EventType`. The values are used as keys of
/// the `SafeBrowsingEventTimestamps` pref and for histograms. They must not be
/// removed or reordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum EventType {
    /// The user state is disabled.
    UserStateDisabled = 0,
    /// The user state is enabled.
    UserStateEnabled = 1,
    /// The user bypasses the interstitial that is triggered by the Safe
    /// Browsing database.
    DatabaseInterstitialBypass = 2,
    /// The user bypasses the interstitial that is triggered by client-side
    /// detection.
    CsdInterstitialBypass = 3,
    /// The user bypasses the interstitial that is triggered by real time URL
    /// check.
    UrlRealTimeInterstitialBypass = 4,
    /// The user bypasses the dangerous download warning based on server
    /// verdicts.
    DangerousDownloadBypass = 5,
    /// The user bypasses the password reuse modal warning.
    PasswordReuseModalBypass = 6,
    /// The user accepts the extension install friction dialog.
    ExtensionAllowlistInstallBypass = 7,
    /// The user acknowledges and re-enables the extension that is not on the
    /// allowlist.
    NonAllowlistedExtensionReEnabled = 8,
    /// User committed a security sensitive action, and was shown a Safe
    /// Browsing interstitial.
    SecuritySensitiveSafeBrowsingInterstitial = 9,
    /// User committed a security sensitive action, and was shown a SSL
    /// interstitial.
    SecuritySensitiveSslInterstitial = 10,
    /// User received a non-safe verdict from phishguard, because of an on
    /// focus ping or a password reuse ping.
    SecuritySensitivePasswordProtection = 11,
    /// User committed a security sensitive action related to downloads, as
    /// checked by Safe Browsing.
    SecuritySensitiveDownload = 12,
    /// The user bypasses an interstitial that is triggered by the hash-prefix
    /// real-time lookup.
    HashPrefixRealTimeInterstitialBypass = 13,
    /// The user bypasses an interstitial that is triggered by the hash-prefix
    /// real-time lookup through Android Safe Browsing API.
    AndroidSafebrowsingRealTimeInterstitialBypass = 14,
    /// The user bypasses an interstitial that is triggered by the local Safe
    /// Browsing database through Android Safe Browsing API.
    AndroidSafebrowsingInterstitialBypass = 15,
    /// The user started a download deep scan.
    DownloadDeepScan = 16,
    /// The user bypasses an interstitial triggered by Glic Counter Abuse.
    GlicCounterAbuseInterstitialBypass = 17,
}

impl EventType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GlicCounterAbuseInterstitialBypass;

    /// Every event type, in the order of their values. The C++ loops run from
    /// 0 to `kMaxValue`, which this list has.
    pub const ALL: [EventType; 18] = [
        Self::UserStateDisabled,
        Self::UserStateEnabled,
        Self::DatabaseInterstitialBypass,
        Self::CsdInterstitialBypass,
        Self::UrlRealTimeInterstitialBypass,
        Self::DangerousDownloadBypass,
        Self::PasswordReuseModalBypass,
        Self::ExtensionAllowlistInstallBypass,
        Self::NonAllowlistedExtensionReEnabled,
        Self::SecuritySensitiveSafeBrowsingInterstitial,
        Self::SecuritySensitiveSslInterstitial,
        Self::SecuritySensitivePasswordProtection,
        Self::SecuritySensitiveDownload,
        Self::HashPrefixRealTimeInterstitialBypass,
        Self::AndroidSafebrowsingRealTimeInterstitialBypass,
        Self::AndroidSafebrowsingInterstitialBypass,
        Self::DownloadDeepScan,
        Self::GlicCounterAbuseInterstitialBypass,
    ];
}

/// `SafeBrowsingMetricsCollector::UserState`. The values are keys of the
/// `SafeBrowsingEventTimestamps` pref and parts of histogram names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UserState {
    /// Standard protection is enabled.
    StandardProtection = 0,
    /// Enhanced protection is enabled.
    EnhancedProtection = 1,
    /// Safe Browsing is managed.
    Managed = 2,
}

/// `SafeBrowsingMetricsCollector::ProtegoPingType`. The type of Protego ping
/// that an enhanced protection user sent. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProtegoPingType {
    /// `kUnknownType`.
    Unknown = 0,
    /// `kNone`: no ping was sent.
    NoPing = 1,
    /// `kWithToken`.
    WithToken = 2,
    /// `kWithoutToken`.
    WithoutToken = 3,
}

/// `SafeBrowsingMetricsCollector::Event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub event_type: EventType,
    pub timestamp: Time,
}

/// An event type filter, as the C++ `EventTypeFilter` callback.
pub type EventTypeFilter<'a> = &'a dyn Fn(&EventType) -> bool;

/// `SafeBrowsingMetricsCollector::LogSafeBrowsingNotificationRevocationSourceHistogram`.
pub fn log_safe_browsing_notification_revocation_source_histogram(
    histograms: &Histograms,
    source: NotificationRevocationSource,
) {
    histograms.record("SafeBrowsing.NotificationRevocationSource", source as i64);
}

/// `SafeBrowsingMetricsCollector::IsBypassEventType`.
pub fn is_bypass_event_type(event_type: &EventType) -> bool {
    !matches!(
        event_type,
        EventType::UserStateDisabled
            | EventType::UserStateEnabled
            | EventType::SecuritySensitiveSafeBrowsingInterstitial
            | EventType::SecuritySensitiveSslInterstitial
            | EventType::SecuritySensitivePasswordProtection
            | EventType::SecuritySensitiveDownload
            | EventType::DownloadDeepScan
    )
}

/// `SafeBrowsingMetricsCollector::IsSecuritySensitiveEventType`.
pub fn is_security_sensitive_event_type(event_type: &EventType) -> bool {
    matches!(
        event_type,
        EventType::SecuritySensitiveSafeBrowsingInterstitial
            | EventType::SecuritySensitiveSslInterstitial
            | EventType::SecuritySensitivePasswordProtection
            | EventType::SecuritySensitiveDownload
            | EventType::DownloadDeepScan
    )
}

/// `SafeBrowsingMetricsCollector::GetUserStateMetricSuffix`.
pub fn get_user_state_metric_suffix(user_state: UserState) -> &'static str {
    match user_state {
        UserState::StandardProtection => "StandardProtection",
        UserState::EnhancedProtection => "EnhancedProtection",
        UserState::Managed => "Managed",
    }
}

/// The key of an event type or a user state in the event timestamps pref.
fn event_type_to_pref_key(event_type: EventType) -> String {
    (event_type as i32).to_string()
}

fn user_state_to_pref_key(user_state: UserState) -> String {
    (user_state as i32).to_string()
}

/// `TimeToPrefValue`: the seconds since the origin of [`Time`], as a number
/// in the pref. The sub-second part is dropped.
fn time_to_pref_value(time: Time) -> Value {
    int64_to_value(time.since_origin().in_secs())
}

/// `PrefValueToTime`: a value that is not a number gives the origin.
fn pref_value_to_time(value: &Value) -> Time {
    Time::from_origin(TimeDelta::from_secs(value_to_int64(value).unwrap_or(0)))
}

/// `Time::FromDeltaSinceWindowsEpoch` of whole seconds.
fn time_from_secs(seconds: i64) -> Time {
    Time::from_origin(TimeDelta::from_secs(seconds))
}

/// The state of the collector, which the pref observer also uses.
struct Inner {
    pref_service: Rc<PrefService>,
    features: FeatureList,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    pref_change_registrar: PrefChangeRegistrar,
    /// The deadline of `metrics_collector_timer_` on the tick clock, or `None`
    /// when the timer is not running.
    logging_deadline: Option<TimeTicks>,
}

impl Inner {
    fn now(&self) -> Time {
        self.clock.now()
    }

    fn prefs(&self) -> &PrefService {
        &self.pref_service
    }

    fn safe_browsing_state(&self) -> SafeBrowsingState {
        sb_prefs::get_safe_browsing_state(self.prefs())
    }

    /// `StartLogging`.
    fn start_logging(&mut self) {
        let log_interval = TimeDelta::from_days(METRICS_LOGGING_INTERVAL_DAY);
        let last_log_time = time_from_secs(
            self.prefs()
                .get_int64(prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME),
        );
        let delay = self.now() - last_log_time;
        if delay >= log_interval {
            self.log_metrics_and_schedule_next_logging();
        } else {
            self.schedule_next_logging_after_interval(log_interval - delay);
        }
    }

    /// `LogMetricsAndScheduleNextLogging`.
    fn log_metrics_and_schedule_next_logging(&mut self) {
        self.log_daily_opt_in_metrics();
        self.log_daily_event_metrics();
        self.maybe_log_daily_esb_protego_ping_sent();
        self.remove_old_events_from_pref();

        let now_seconds = self.now().since_origin().in_secs();
        self.prefs()
            .set_int64(prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME, now_seconds);
        self.schedule_next_logging_after_interval(TimeDelta::from_days(
            METRICS_LOGGING_INTERVAL_DAY,
        ));
    }

    /// `GetMostRecentPingType`.
    fn get_most_recent_ping_type(
        &self,
        last_ping_with_token: Time,
        last_ping_without_token: Time,
        time_delta: TimeDelta,
    ) -> ProtegoPingType {
        // A ping with a token is preferred over one without a token, because
        // a token means that the account was signed in when the ping was sent.
        let now = self.now();
        if now - last_ping_with_token < time_delta {
            ProtegoPingType::WithToken
        } else if now - last_ping_without_token < time_delta {
            ProtegoPingType::WithoutToken
        } else {
            ProtegoPingType::NoPing
        }
    }

    /// `MaybeLogDailyEsbProtegoPingSent`.
    fn maybe_log_daily_esb_protego_ping_sent(&mut self) {
        if self.safe_browsing_state() != SafeBrowsingState::EnhancedProtection {
            return;
        }

        let last_ping_with_token = self
            .prefs()
            .get_time(prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITH_TOKEN_LAST_LOG_TIME);
        let last_ping_without_token = self
            .prefs()
            .get_time(prefs::SAFE_BROWSING_ESB_PROTEGO_PING_WITHOUT_TOKEN_LAST_LOG_TIME);
        let most_recent_ping_type = if last_ping_with_token > last_ping_without_token {
            ProtegoPingType::WithToken
        } else {
            ProtegoPingType::WithoutToken
        };
        let most_recent_ping_time = last_ping_with_token.max(last_ping_without_token);

        let most_recent_collector_run_time = pref_value_to_time(
            &self
                .prefs()
                .get_value(prefs::SAFE_BROWSING_METRICS_LAST_LOG_TIME),
        );

        let sent_ping_since_last_collector_run =
            most_recent_ping_time > most_recent_collector_run_time;
        self.histograms.record(
            "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours",
            if sent_ping_since_last_collector_run {
                most_recent_ping_type
            } else {
                ProtegoPingType::NoPing
            } as i64,
        );

        let logged_ping_last_24_hours_type = self.get_most_recent_ping_type(
            last_ping_with_token,
            last_ping_without_token,
            TimeDelta::from_hours(24),
        );
        self.histograms.record(
            "SafeBrowsing.Enhanced.ProtegoRequestSentInLast24Hours2",
            logged_ping_last_24_hours_type as i64,
        );

        let logged_ping_last_7_days_type = self.get_most_recent_ping_type(
            last_ping_with_token,
            last_ping_without_token,
            TimeDelta::from_days(7),
        );
        self.histograms.record(
            "SafeBrowsing.Enhanced.ProtegoRequestSentInLast7Days",
            logged_ping_last_7_days_type as i64,
        );

        let logged_ping_last_28_days_type = self.get_most_recent_ping_type(
            last_ping_with_token,
            last_ping_without_token,
            TimeDelta::from_days(28),
        );
        self.histograms.record(
            "SafeBrowsing.Enhanced.ProtegoRequestSentInLast28Days",
            logged_ping_last_28_days_type as i64,
        );
    }

    /// `ScheduleNextLoggingAfterInterval`: restarts the timer.
    fn schedule_next_logging_after_interval(&mut self, interval: TimeDelta) {
        self.logging_deadline = Some(self.clock.now_ticks() + interval);
    }

    /// `LogDailyOptInMetrics`.
    fn log_daily_opt_in_metrics(&self) {
        self.histograms.record(
            "SafeBrowsing.Pref.Daily.SafeBrowsingState",
            self.safe_browsing_state() as i64,
        );
        self.histograms.record(
            "SafeBrowsing.Pref.Daily.Extended",
            sb_prefs::is_extended_reporting_enabled(self.prefs(), &self.features) as i64,
        );
        self.histograms.record(
            "SafeBrowsing.Pref.Daily.SafeBrowsingModeManaged",
            sb_prefs::is_safe_browsing_policy_managed(self.prefs()) as i64,
        );
        self.histograms.record(
            "SafeBrowsing.Pref.Daily.PasswordLeakToggle",
            self.prefs().get_boolean(PASSWORD_LEAK_DETECTION_ENABLED) as i64,
        );
    }

    /// `LogDailyEventMetrics`.
    fn log_daily_event_metrics(&self) {
        if self.safe_browsing_state() == SafeBrowsingState::NoSafeBrowsing {
            return;
        }
        let user_state = self.get_user_state();

        let since = self.now() - TimeDelta::from_days(28);
        let mut total_bypass_count: i64 = 0;
        let mut total_security_sensitive_event_count: i64 = 0;
        for event_type in EventType::ALL {
            if is_bypass_event_type(&event_type) {
                total_bypass_count +=
                    i64::from(self.get_event_count_since(user_state, event_type, since));
            }
            if is_security_sensitive_event_type(&event_type) {
                total_security_sensitive_event_count +=
                    i64::from(self.get_event_count_since(user_state, event_type, since));
            }
        }
        let suffix = get_user_state_metric_suffix(user_state);
        self.histograms.record(
            &format!("SafeBrowsing.Daily.BypassCountLast28Days.{suffix}.AllEvents"),
            total_bypass_count,
        );
        self.histograms.record(
            &format!("SafeBrowsing.Daily.SecuritySensitiveCountLast28Days.{suffix}.AllEvents"),
            total_security_sensitive_event_count,
        );
    }

    /// `RemoveOldEventsFromPref`.
    fn remove_old_events_from_pref(&self) {
        let now = self.now();
        let mut update =
            ScopedDictPrefUpdate::new(self.prefs(), prefs::SAFE_BROWSING_EVENT_TIMESTAMPS);
        update.get(|state_dict: &mut Dict| {
            for state_value in state_dict.values_mut() {
                let Some(event_dict) = state_value.as_dict_mut() else {
                    continue;
                };
                for event_value in event_dict.values_mut() {
                    if let Value::List(timestamps) = event_value {
                        timestamps.retain(|timestamp| {
                            now - pref_value_to_time(timestamp)
                                <= TimeDelta::from_days(EVENT_MAX_DURATION_DAY)
                        });
                    }
                }
            }
        });
    }

    /// `AddSafeBrowsingEventToPref`.
    fn add_safe_browsing_event_to_pref(&self, event_type: EventType) {
        // Skip the event if Safe Browsing is disabled.
        if self.safe_browsing_state() == SafeBrowsingState::NoSafeBrowsing {
            return;
        }
        self.add_safe_browsing_event_and_user_state_to_pref(self.get_user_state(), event_type);
    }

    /// `AddBypassEventToPref`.
    ///
    /// # Panics
    ///
    /// Panics on `ThreatSource::Unknown`, as the C++ `NOTREACHED` does.
    fn add_bypass_event_to_pref(&self, threat_source: ThreatSource) {
        let event_type = match threat_source {
            ThreatSource::LocalPver4 | ThreatSource::LocalPver5LocalBlocklist => {
                EventType::DatabaseInterstitialBypass
            }
            ThreatSource::ClientSideDetection => EventType::CsdInterstitialBypass,
            ThreatSource::UrlRealTimeCheck => EventType::UrlRealTimeInterstitialBypass,
            ThreatSource::NativePver5RealTime => EventType::HashPrefixRealTimeInterstitialBypass,
            ThreatSource::AndroidSafebrowsingRealTime => {
                EventType::AndroidSafebrowsingRealTimeInterstitialBypass
            }
            ThreatSource::AndroidSafebrowsing => EventType::AndroidSafebrowsingInterstitialBypass,
            ThreatSource::GlicCounterAbuse => EventType::GlicCounterAbuseInterstitialBypass,
            ThreatSource::Unknown => panic!("Unexpected threat source."),
        };
        self.add_safe_browsing_event_to_pref(event_type);
    }

    /// `GetLatestEventTimestamp(EventType)`: the filter is the event type.
    fn get_latest_event_timestamp(&self, event_type: EventType) -> Option<Time> {
        let filter = move |candidate: &EventType| *candidate == event_type;
        self.get_latest_event_timestamp_with_filter(&filter)
    }

    /// `GetLatestEventTimestamp(EventTypeFilter)`.
    fn get_latest_event_timestamp_with_filter(
        &self,
        event_type_filter: EventTypeFilter<'_>,
    ) -> Option<Time> {
        // Events are not logged when Safe Browsing is disabled.
        if self.safe_browsing_state() == SafeBrowsingState::NoSafeBrowsing {
            return None;
        }
        self.get_latest_event_from_event_type_filter(self.get_user_state(), event_type_filter)
            .map(|event| event.timestamp)
    }

    /// `GetLatestSecuritySensitiveEventTimestamp`.
    fn get_latest_security_sensitive_event_timestamp(&self) -> Option<Time> {
        self.get_latest_event_timestamp_with_filter(&is_security_sensitive_event_type)
    }

    /// `AddSafeBrowsingEventAndUserStateToPref`.
    fn add_safe_browsing_event_and_user_state_to_pref(
        &self,
        user_state: UserState,
        event_type: EventType,
    ) {
        let now = self.now();
        let state_key = user_state_to_pref_key(user_state);
        let event_key = event_type_to_pref_key(event_type);
        let mut update =
            ScopedDictPrefUpdate::new(self.prefs(), prefs::SAFE_BROWSING_EVENT_TIMESTAMPS);
        update.get(|state_dict: &mut Dict| {
            // EnsureDict and EnsureList: a value of another type is replaced.
            let mut event_dict = match state_dict.remove(&state_key) {
                Some(Value::Dict(dict)) => dict,
                _ => Dict::new(),
            };
            let mut timestamps: List = match event_dict.remove(&event_key) {
                Some(Value::List(list)) => list,
                _ => List::new(),
            };

            // Remove the oldest timestamp if the length of the timestamps hits
            // the limit.
            while timestamps.len() >= TIMESTAMPS_MAX_LENGTH {
                timestamps.remove(0);
            }
            timestamps.push(time_to_pref_value(now));

            event_dict.insert(event_key.clone(), Value::List(timestamps));
            state_dict.insert(state_key.clone(), Value::Dict(event_dict));
        });
    }

    /// `OnEnhancedProtectionPrefChanged`.
    fn on_enhanced_protection_pref_changed(&mut self) {
        // A pref changed by policy is not initiated by users, so it is ignored.
        if sb_prefs::is_safe_browsing_policy_managed(self.prefs()) {
            return;
        }

        if !self.prefs().get_boolean(prefs::SAFE_BROWSING_ENHANCED) {
            self.add_safe_browsing_event_and_user_state_to_pref(
                UserState::EnhancedProtection,
                EventType::UserStateDisabled,
            );
            self.log_enhanced_protection_disabled_metrics();
        } else {
            self.add_safe_browsing_event_and_user_state_to_pref(
                UserState::EnhancedProtection,
                EventType::UserStateEnabled,
            );
        }
    }

    /// `GetSafeBrowsingEventDictionary`: a copy of the dictionary of the user
    /// state, or `None` when there is none.
    fn get_safe_browsing_event_dictionary(&self, user_state: UserState) -> Option<Dict> {
        let state_dict = self.prefs().get_dict(prefs::SAFE_BROWSING_EVENT_TIMESTAMPS);
        match state_dict.get(&user_state_to_pref_key(user_state)) {
            Some(Value::Dict(event_dict)) => Some(event_dict.clone()),
            _ => None,
        }
    }

    /// `GetLatestEventFromEventType`.
    fn get_latest_event_from_event_type(
        &self,
        user_state: UserState,
        event_type: EventType,
    ) -> Option<Event> {
        let event_dict = self.get_safe_browsing_event_dictionary(user_state)?;
        match event_dict.get(&event_type_to_pref_key(event_type)) {
            Some(Value::List(timestamps)) => timestamps.last().map(|last| Event {
                event_type,
                timestamp: pref_value_to_time(last),
            }),
            _ => None,
        }
    }

    /// `GetLatestEventFromEventTypeFilter`. Among equal times, the first event
    /// type wins, as `std::max_element` does.
    fn get_latest_event_from_event_type_filter(
        &self,
        user_state: UserState,
        event_type_filter: EventTypeFilter<'_>,
    ) -> Option<Event> {
        let mut latest: Option<Event> = None;
        for event_type in EventType::ALL {
            if !event_type_filter(&event_type) {
                continue;
            }
            let Some(candidate) = self.get_latest_event_from_event_type(user_state, event_type)
            else {
                continue;
            };
            match latest {
                Some(best) if best.timestamp >= candidate.timestamp => {}
                _ => latest = Some(candidate),
            }
        }
        latest
    }

    /// `LogEnhancedProtectionDisabledMetrics`.
    fn log_enhanced_protection_disabled_metrics(&self) {
        let now = self.now();
        let times_disabled_name = format!(
            "SafeBrowsing.EsbDisabled.TimesDisabledLast28Days.{}",
            self.get_times_disabled_suffix()
        );
        let count_last_28_days = self.get_event_count_since(
            UserState::EnhancedProtection,
            EventType::UserStateDisabled,
            now - TimeDelta::from_days(28),
        );
        self.histograms
            .record(&times_disabled_name, i64::from(count_last_28_days));

        let disabled_times_last_week = self.get_event_count_since(
            UserState::EnhancedProtection,
            EventType::UserStateDisabled,
            now - TimeDelta::from_days(7),
        );
        if disabled_times_last_week <= ESB_DISABLED_METRICS_QUOTA {
            self.log_throttled_enhanced_protection_disabled_metrics();
        }
    }

    /// `LogThrottledEnhancedProtectionDisabledMetrics`.
    fn log_throttled_enhanced_protection_disabled_metrics(&self) {
        if self
            .get_safe_browsing_event_dictionary(UserState::EnhancedProtection)
            .is_none()
        {
            return;
        }

        if let Some(latest_bypass_event) = self.get_latest_event_from_event_type_filter(
            UserState::EnhancedProtection,
            &is_bypass_event_type,
        ) {
            self.histograms.record(
                "SafeBrowsing.EsbDisabled.LastBypassEventType",
                latest_bypass_event.event_type as i64,
            );
        }

        if let Some(latest_security_sensitive_event) = self.get_latest_event_from_event_type_filter(
            UserState::EnhancedProtection,
            &is_security_sensitive_event_type,
        ) {
            self.histograms.record(
                "SafeBrowsing.EsbDisabled.LastSecuritySensitiveEventType",
                latest_security_sensitive_event.event_type as i64,
            );
        }

        if let Some(latest_enabled_event) = self.get_latest_event_from_event_type(
            UserState::EnhancedProtection,
            EventType::UserStateEnabled,
        ) {
            let days_since_enabled = (self.now() - latest_enabled_event.timestamp).in_days();
            self.histograms.record(
                "SafeBrowsing.EsbDisabled.LastEnabledInterval",
                days_since_enabled,
            );
        }
    }

    /// `GetEventCountSince`.
    fn get_event_count_since(
        &self,
        user_state: UserState,
        event_type: EventType,
        since_time: Time,
    ) -> i32 {
        let Some(event_dict) = self.get_safe_browsing_event_dictionary(user_state) else {
            return 0;
        };
        let Some(Value::List(timestamps)) = event_dict.get(&event_type_to_pref_key(event_type))
        else {
            return 0;
        };
        let count = timestamps
            .iter()
            .filter(|timestamp| pref_value_to_time(timestamp) > since_time)
            .count();
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    /// `GetUserState`.
    ///
    /// # Panics
    ///
    /// Panics when Safe Browsing is off, as the C++ `NOTREACHED` does.
    fn get_user_state(&self) -> UserState {
        if sb_prefs::is_safe_browsing_policy_managed(self.prefs()) {
            return UserState::Managed;
        }
        match self.safe_browsing_state() {
            SafeBrowsingState::EnhancedProtection => UserState::EnhancedProtection,
            SafeBrowsingState::StandardProtection => UserState::StandardProtection,
            SafeBrowsingState::NoSafeBrowsing => panic!("Unexpected Safe Browsing state."),
        }
    }

    /// `GetTimesDisabledSuffix`.
    fn get_times_disabled_suffix(&self) -> &'static str {
        let Some(latest_enabled_event) = self.get_latest_event_from_event_type(
            UserState::EnhancedProtection,
            EventType::UserStateEnabled,
        ) else {
            // ESB may have been enabled by policy and later disabled by the
            // user, since policy changes are not tracked. It is also possible
            // that the latest enabled event is older than the retention time.
            return "NeverEnabled";
        };
        let hours_since_enabled = (self.now() - latest_enabled_event.timestamp).in_hours();
        if hours_since_enabled < ESB_SHORT_ENABLED_UPPER_BOUND_HOURS {
            "ShortEnabled"
        } else if hours_since_enabled < ESB_LONG_ENABLED_LOWER_BOUND_HOURS {
            "MediumEnabled"
        } else {
            "LongEnabled"
        }
    }
}

/// `SafeBrowsingMetricsCollector`: logs Safe Browsing metrics every day, and
/// keeps the Safe Browsing events in the prefs.
///
/// The collector is shared with its pref observer through a weak handle, so
/// the observer does not keep it alive.
pub struct SafeBrowsingMetricsCollector {
    inner: Rc<RefCell<Inner>>,
}

impl SafeBrowsingMetricsCollector {
    /// `SafeBrowsingMetricsCollector(PrefService*)`. `features` is the feature
    /// list that the C++ reads from the process, and `clock` is
    /// `base::Time::Now()` and `base::TimeTicks::Now()`.
    pub fn new(
        pref_service: Rc<PrefService>,
        features: FeatureList,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            pref_service: pref_service.clone(),
            features,
            clock,
            histograms,
            pref_change_registrar: PrefChangeRegistrar::default(),
            logging_deadline: None,
        }));
        {
            let state = inner.borrow();
            state.pref_change_registrar.init(&pref_service);
            let weak: Weak<RefCell<Inner>> = Rc::downgrade(&inner);
            state.pref_change_registrar.add_closure(
                prefs::SAFE_BROWSING_ENHANCED,
                Rc::new(move || {
                    if let Some(strong) = weak.upgrade() {
                        strong.borrow_mut().on_enhanced_protection_pref_changed();
                    }
                }),
            );
        }
        Self { inner }
    }

    /// `StartLogging`: logs now when the last logging is a day old or more,
    /// and otherwise schedules the next logging.
    pub fn start_logging(&self) {
        self.inner.borrow_mut().start_logging();
    }

    /// `AddSafeBrowsingEventToPref`.
    pub fn add_safe_browsing_event_to_pref(&self, event_type: EventType) {
        self.inner
            .borrow()
            .add_safe_browsing_event_to_pref(event_type);
    }

    /// `AddBypassEventToPref`.
    ///
    /// # Panics
    ///
    /// Panics on `ThreatSource::Unknown`.
    pub fn add_bypass_event_to_pref(&self, threat_source: ThreatSource) {
        self.inner.borrow().add_bypass_event_to_pref(threat_source);
    }

    /// `GetLatestEventTimestamp(EventType)`.
    pub fn get_latest_event_timestamp(&self, event_type: EventType) -> Option<Time> {
        self.inner.borrow().get_latest_event_timestamp(event_type)
    }

    /// `GetLatestEventTimestamp(EventTypeFilter)`.
    pub fn get_latest_event_timestamp_with_filter(
        &self,
        event_type_filter: EventTypeFilter<'_>,
    ) -> Option<Time> {
        self.inner
            .borrow()
            .get_latest_event_timestamp_with_filter(event_type_filter)
    }

    /// `GetLatestSecuritySensitiveEventTimestamp`.
    pub fn get_latest_security_sensitive_event_timestamp(&self) -> Option<Time> {
        self.inner
            .borrow()
            .get_latest_security_sensitive_event_timestamp()
    }

    /// `GetUserState`.
    ///
    /// # Panics
    ///
    /// Panics when Safe Browsing is off, as the C++ `NOTREACHED` does.
    pub fn get_user_state(&self) -> UserState {
        self.inner.borrow().get_user_state()
    }

    /// The deadline of the daily logging timer, on the tick clock. `None` when
    /// the timer does not run.
    pub fn logging_timer_deadline(&self) -> Option<TimeTicks> {
        self.inner.borrow().logging_deadline
    }

    /// Runs the daily logging timer when its deadline has passed. The host
    /// calls this when the time comes. It returns whether the timer ran.
    pub fn run_logging_timer_if_due(&self) -> bool {
        let due = {
            let state = self.inner.borrow();
            matches!(state.logging_deadline, Some(deadline) if deadline <= state.clock.now_ticks())
        };
        if !due {
            return false;
        }
        // The timer is not running while its callback runs, as in C++.
        self.inner.borrow_mut().logging_deadline = None;
        self.inner
            .borrow_mut()
            .log_metrics_and_schedule_next_logging();
        true
    }

    /// Replaces the histogram sink, as a new `HistogramTester` does: the samples
    /// recorded from now on go to `histograms`.
    #[cfg(test)]
    pub(crate) fn replace_histograms_for_test(&self, histograms: Histograms) {
        self.inner.borrow_mut().histograms = histograms;
    }
}

impl KeyedService for SafeBrowsingMetricsCollector {
    /// `Shutdown`: stops the pref observers.
    fn shutdown(&mut self) {
        self.inner.borrow().pref_change_registrar.remove_all();
    }
}

#[cfg(test)]
#[path = "safe_browsing_metrics_collector_tests.rs"]
mod tests;
