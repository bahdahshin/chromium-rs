// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/content/browser/triggers/trigger_throttler.{h,cc}`.
//!
//! The throttler keeps the times at which each trigger type fired, persists
//! them in local state, and refuses to fire a trigger once its daily quota is
//! used up.

use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::features::SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE;
use components_safe_browsing_s3::safe_browsing_prefs::prefs::SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS;

/// Default quota for ad sampler trigger.
pub const AD_SAMPLER_TRIGGER_DEFAULT_QUOTA: usize = 10;

/// Default quota for suspicious site trigger.
pub const SUSPICIOUS_SITE_TRIGGER_DEFAULT_QUOTA: usize = 5;

/// Param name of the finch param containing the quota for the suspicious site
/// trigger.
pub const SUSPICIOUS_SITE_TRIGGER_QUOTA_PARAM: &str = "suspicious_site_trigger_quota";

/// `kUnlimitedTriggerQuota`: the quota of a trigger that always fires.
const UNLIMITED_TRIGGER_QUOTA: usize = usize::MAX;

/// `kOneDayTimeDelta`.
const ONE_DAY_TIME_DELTA: TimeDelta = TimeDelta::from_days(1);

/// The trigger types. The values are stored in local state, so they must not
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TriggerType {
    SecurityInterstitial = 1,
    AdSample = 2,
    GaiaPasswordReuse = 3,
    SuspiciousSite = 4,
    ApkDownload = 5,
    /// Deprecated in M93.
    DeprecatedAdPopup = 6,
    /// Deprecated in M93.
    DeprecatedAdRedirect = 7,
    PhishySiteInteraction = 8,
}

impl TriggerType {
    /// `kMinTriggerType`.
    pub const MIN_TRIGGER_TYPE: TriggerType = TriggerType::SecurityInterstitial;
    /// `kMaxTriggerType`.
    pub const MAX_TRIGGER_TYPE: TriggerType = TriggerType::PhishySiteInteraction;

    /// The trigger type with the value `value`, if there is one.
    fn from_i32(value: i32) -> Option<TriggerType> {
        match value {
            1 => Some(TriggerType::SecurityInterstitial),
            2 => Some(TriggerType::AdSample),
            3 => Some(TriggerType::GaiaPasswordReuse),
            4 => Some(TriggerType::SuspiciousSite),
            5 => Some(TriggerType::ApkDownload),
            6 => Some(TriggerType::DeprecatedAdPopup),
            7 => Some(TriggerType::DeprecatedAdRedirect),
            8 => Some(TriggerType::PhishySiteInteraction),
            _ => None,
        }
    }
}

/// `TriggerTypeHash`: the hash of a trigger type, which is its value.
#[derive(Clone, Copy, Debug, Default)]
pub struct TriggerTypeHash;

impl TriggerTypeHash {
    /// `TriggerTypeHash::operator()`.
    pub fn call(&self, trigger_type: TriggerType) -> usize {
        trigger_type as usize
    }
}

/// A map for storing a list of event timestamps for different trigger types.
pub type TriggerTimestampMap = HashMap<TriggerType, Vec<Time>>;

/// A pair containing a TriggerType and its associated daily report quota.
pub type TriggerTypeAndQuotaItem = (TriggerType, usize);

/// `base::DefaultClock`: the system time, and the monotonic ticks since the
/// first call.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let start = START.get_or_init(std::time::Instant::now);
        let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `ParseTriggerTypeAndQuotaParam`: reads the quotas from the feature
/// parameters. Only the suspicious site trigger has one. A quota of zero or
/// less leaves the trigger out of the list.
fn parse_trigger_type_and_quota_param(features: &FeatureList) -> Vec<TriggerTypeAndQuotaItem> {
    let mut trigger_type_and_quota_list = Vec::new();
    // First, handle the trigger-specific features.
    let suspicious_site_quota = FeatureParam {
        feature: &SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE,
        name: SUSPICIOUS_SITE_TRIGGER_QUOTA_PARAM,
        default: SUSPICIOUS_SITE_TRIGGER_DEFAULT_QUOTA as i32,
    }
    .get(features);
    if suspicious_site_quota > 0 {
        trigger_type_and_quota_list
            .push((TriggerType::SuspiciousSite, suspicious_site_quota as usize));
    }
    trigger_type_and_quota_list
}

/// `Time::FromSecondsSinceUnixEpoch`. Zero and NaN give the null time, as in
/// the C++, which uses 0 to mean "no time".
fn time_from_seconds_since_unix_epoch(seconds: f64) -> Time {
    if seconds == 0.0 || seconds.is_nan() {
        Time::default()
    } else {
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
    }
}

/// `Time::InSecondsFSinceUnixEpoch`: the null time gives 0, as the C++ keeps
/// 0 for it. Other times give the seconds since the Unix epoch.
fn time_to_seconds_since_unix_epoch(time: Time) -> f64 {
    if time == Time::default() {
        0.0
    } else {
        (time - Time::UNIX_EPOCH).in_secs_f64()
    }
}

/// `TryFindQuotaForTrigger`: the configured quota of `trigger_type`, if the
/// list has one.
fn try_find_quota_for_trigger(
    trigger_type: TriggerType,
    trigger_quota_list: &[TriggerTypeAndQuotaItem],
) -> Option<usize> {
    trigger_quota_list
        .iter()
        .find(|(item_type, _)| *item_type == trigger_type)
        .map(|(_, quota)| *quota)
}

/// `TriggerThrottler`: keeps track of how often each type of trigger fires and
/// throttles them if they fire too often.
pub struct TriggerThrottler {
    /// Pref service for accessing local state prefs (ie: unsynced, tied to the
    /// browser not to a profile). Used to persist quota.
    local_state_prefs: Option<Rc<PrefService>>,
    /// Can be set for testing.
    clock: Rc<dyn Clock>,
    /// Stores each trigger type that fired along with the timestamps of when it
    /// fired.
    trigger_events: TriggerTimestampMap,
    /// List of trigger types and their quotas, controlled by the feature
    /// `kSuspiciousSiteTriggerQuotaFeature`.
    trigger_type_and_quota_list: Vec<TriggerTypeAndQuotaItem>,
}

impl TriggerThrottler {
    /// `TriggerThrottler(PrefService*)`. The quotas are read from `features`
    /// once, here, as the C++ reads the field trials in the constructor.
    pub fn new(local_state_prefs: Option<Rc<PrefService>>, features: &FeatureList) -> Self {
        let mut throttler = Self {
            local_state_prefs,
            clock: Rc::new(DefaultClock),
            trigger_events: HashMap::new(),
            trigger_type_and_quota_list: Vec::new(),
        };
        throttler.trigger_type_and_quota_list = parse_trigger_type_and_quota_param(features);
        throttler.load_trigger_events_from_pref();
        throttler
    }

    /// `TriggerThrottler::TriggerCanFire`. Checks if the specified
    /// `trigger_type` has quota available and is allowed to fire at this time.
    pub fn trigger_can_fire(&self, trigger_type: TriggerType) -> bool {
        // Lookup how many times this trigger is allowed to fire each day.
        let trigger_quota = self.get_daily_quota_for_trigger(trigger_type);

        // Some basic corner cases for triggers that always fire, or disabled
        // triggers that never fire.
        if trigger_quota == UNLIMITED_TRIGGER_QUOTA {
            return true;
        }
        if trigger_quota == 0 {
            return false;
        }

        // Other triggers are capped, see how many times this trigger has
        // already fired.
        let Some(timestamps) = self.trigger_events.get(&trigger_type) else {
            return true;
        };

        // More quota is available, so the trigger can fire again.
        if trigger_quota > timestamps.len() {
            return true;
        }

        // Otherwise, we have more events than quota, check which day they
        // occurred on. Newest events are at the end of vector so we can simply
        // look at the Nth-from-last entry (where N is the quota) to see if it
        // happened within the current day or earlier.
        let min_timestamp = self.clock.now() - ONE_DAY_TIME_DELTA;
        let pos = timestamps.len() - trigger_quota;
        match timestamps.get(pos) {
            Some(timestamp) => *timestamp < min_timestamp,
            // Not reached: the quota is not more than the number of events.
            None => true,
        }
    }

    /// `TriggerThrottler::TriggerFired`. Notifies the throttler that a trigger
    /// has just fired and quota should be updated.
    pub fn trigger_fired(&mut self, trigger_type: TriggerType) {
        // Lookup how many times this trigger is allowed to fire each day.
        let trigger_quota = self.get_daily_quota_for_trigger(trigger_type);

        // For triggers that always fire, don't bother tracking quota.
        if trigger_quota == UNLIMITED_TRIGGER_QUOTA {
            return;
        }

        // Otherwise, record that the trigger fired.
        let now = self.clock.now();
        self.trigger_events
            .entry(trigger_type)
            .or_default()
            .push(now);

        // Clean up the trigger events map.
        self.cleanup_old_events();

        // Update the pref.
        self.write_trigger_events_to_pref();
    }

    /// `TriggerThrottler::SetClockForTesting`.
    pub fn set_clock_for_testing(&mut self, test_clock: Rc<dyn Clock>) {
        self.clock = test_clock;
    }

    /// `TriggerThrottler::CleanupOldEvents`. Called to periodically clean-up
    /// the list of event timestamps.
    fn cleanup_old_events(&mut self) {
        let trigger_types: Vec<TriggerType> = self.trigger_events.keys().copied().collect();
        for trigger_type in trigger_types {
            let trigger_quota = self.get_daily_quota_for_trigger(trigger_type);
            let Some(trigger_times) = self.trigger_events.get(&trigger_type) else {
                continue;
            };

            // Skip the cleanup if we have quota room, quotas should generally
            // be small. As in the C++, this leaves the loop for all the other
            // trigger types too.
            if trigger_times.len() < trigger_quota {
                return;
            }

            // Keep the timestamps which are newer than `min_timestamp`.
            let min_timestamp = self.clock.now() - ONE_DAY_TIME_DELTA;
            let kept: Vec<Time> = trigger_times
                .iter()
                .copied()
                .filter(|timestamp| *timestamp > min_timestamp)
                .collect();
            self.trigger_events.insert(trigger_type, kept);
        }
    }

    /// `TriggerThrottler::LoadTriggerEventsFromPref`. Loads trigger events that
    /// have been stored in preferences and adds them to `trigger_events`.
    fn load_trigger_events_from_pref(&mut self) {
        self.trigger_events.clear();
        let Some(prefs) = self.local_state_prefs.clone() else {
            return;
        };

        let event_dict = prefs.get_dict(SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS);
        for (key, value) in &event_dict {
            // Check that the first item in the pair is convertible to a trigger
            // type and that the second item is a list.
            let Ok(trigger_type_int) = key.parse::<i32>() else {
                continue;
            };
            if trigger_type_int < TriggerType::MIN_TRIGGER_TYPE as i32
                || trigger_type_int > TriggerType::MAX_TRIGGER_TYPE as i32
            {
                continue;
            }
            let Value::List(timestamps) = value else {
                continue;
            };
            let Some(trigger_type) = TriggerType::from_i32(trigger_type_int) else {
                continue;
            };
            for timestamp in timestamps {
                if let Value::Double(seconds) = timestamp {
                    let time = time_from_seconds_since_unix_epoch(*seconds);
                    self.trigger_events
                        .entry(trigger_type)
                        .or_default()
                        .push(time);
                }
            }
        }
    }

    /// `TriggerThrottler::WriteTriggerEventsToPref`. Updates preferences with
    /// the current contents of `trigger_events`.
    fn write_trigger_events_to_pref(&self) {
        let Some(prefs) = self.local_state_prefs.as_ref() else {
            return;
        };

        let mut trigger_dict = Dict::new();
        for (trigger_type, timestamps) in &self.trigger_events {
            let list: List = timestamps
                .iter()
                .map(|timestamp| Value::Double(time_to_seconds_since_unix_epoch(*timestamp)))
                .collect();
            trigger_dict.insert((*trigger_type as i32).to_string(), Value::List(list));
        }
        prefs.set_dict(SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS, trigger_dict);
    }

    /// `TriggerThrottler::GetDailyQuotaForTrigger`. Returns the daily quota for
    /// the specified trigger.
    fn get_daily_quota_for_trigger(&self, trigger_type: TriggerType) -> usize {
        match trigger_type {
            TriggerType::SecurityInterstitial
            | TriggerType::ApkDownload
            | TriggerType::PhishySiteInteraction => UNLIMITED_TRIGGER_QUOTA,
            TriggerType::DeprecatedAdPopup
            | TriggerType::DeprecatedAdRedirect
            // Will be deprecated.
            | TriggerType::GaiaPasswordReuse => 0,
            // Check for non-default quota (needed for unit tests).
            TriggerType::AdSample => try_find_quota_for_trigger(
                trigger_type,
                &self.trigger_type_and_quota_list,
            )
            .unwrap_or(AD_SAMPLER_TRIGGER_DEFAULT_QUOTA),
            // Suspicious Sites are disabled unless they are configured through
            // Finch. Unhandled or unconfigured trigger types have no quota.
            TriggerType::SuspiciousSite => try_find_quota_for_trigger(
                trigger_type,
                &self.trigger_type_and_quota_list,
            )
            .unwrap_or(0),
        }
    }

    /// `TriggerThrottler::ResetPrefsForTesting`. Resets `local_state_prefs`.
    pub fn reset_prefs_for_testing(&mut self, local_state_prefs: Option<Rc<PrefService>>) {
        self.local_state_prefs = local_state_prefs;
        self.load_trigger_events_from_pref();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_prefs;
    use chromium_base::time::TestClock;
    use components_prefs_s1::pref_registry::PrefRegistry;
    use components_safe_browsing_s3::safe_browsing_prefs::register_local_state_prefs;

    /// `TriggerThrottlerTest`: a throttler with local state prefs that are
    /// registered as in the browser.
    fn new_throttler() -> (TriggerThrottler, Rc<PrefService>) {
        let prefs = make_prefs(|registry: &PrefRegistry| register_local_state_prefs(registry));
        let mut throttler = TriggerThrottler::new(None, &FeatureList::default());
        throttler.reset_prefs_for_testing(Some(prefs.clone()));
        (throttler, prefs)
    }

    fn set_quota_for_trigger_type(
        throttler: &mut TriggerThrottler,
        trigger_type: TriggerType,
        max_quota: usize,
    ) {
        throttler
            .trigger_type_and_quota_list
            .push((trigger_type, max_quota));
    }

    fn event_timestamps(throttler: &TriggerThrottler, trigger_type: TriggerType) -> Vec<Time> {
        throttler
            .trigger_events
            .get(&trigger_type)
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn security_interstitials_have_unlimited_quota() {
        // Make sure that security interstitials never run out of quota.
        let (mut throttler, _prefs) = new_throttler();
        for _ in 0..1000 {
            throttler.trigger_fired(TriggerType::SecurityInterstitial);
            assert!(throttler.trigger_can_fire(TriggerType::SecurityInterstitial));
        }
    }

    #[test]
    fn security_interstitial_quota_can_not_be_overwritten() {
        // Make sure that security interstitials never run out of quota, even if
        // we try to configure quota for this trigger type.
        let (mut throttler, _prefs) = new_throttler();
        set_quota_for_trigger_type(&mut throttler, TriggerType::SecurityInterstitial, 3);
        for _ in 0..1000 {
            throttler.trigger_fired(TriggerType::SecurityInterstitial);
            assert!(throttler.trigger_can_fire(TriggerType::SecurityInterstitial));
        }
    }

    #[test]
    fn trigger_quota_set_to_one() {
        // Quota 1: after one event, the Nth-from-last event (position 0) is
        // checked, not position 1.
        let (mut throttler, _prefs) = new_throttler();
        set_quota_for_trigger_type(&mut throttler, TriggerType::AdSample, 1);

        // Fire the trigger, first event will be allowed.
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        throttler.trigger_fired(TriggerType::AdSample);

        // Checking again does not cause an error and gives the expected result.
        assert!(!throttler.trigger_can_fire(TriggerType::AdSample));
    }

    #[test]
    fn trigger_exceeds_quota() {
        // A trigger can't fire more than its quota allows.
        let (mut throttler, _prefs) = new_throttler();
        set_quota_for_trigger_type(&mut throttler, TriggerType::AdSample, 2);

        // First two triggers should work.
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        throttler.trigger_fired(TriggerType::AdSample);
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        throttler.trigger_fired(TriggerType::AdSample);

        // Third attempt will fail since we're out of quota.
        assert!(!throttler.trigger_can_fire(TriggerType::AdSample));
    }

    #[test]
    fn trigger_quota_resets_after_one_day() {
        // Trigger events older than a day are cleaned up and triggers can
        // resume firing.
        let (mut throttler, _prefs) = new_throttler();
        let test_clock = TestClock::default();
        test_clock.set_now(DefaultClock.now() - TimeDelta::from_days(10));
        let base_ts = test_clock.now();
        throttler.set_clock_for_testing(Rc::new(test_clock.clone()));
        set_quota_for_trigger_type(&mut throttler, TriggerType::AdSample, 2);

        // First two triggers should work.
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        throttler.trigger_fired(TriggerType::AdSample);
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        throttler.trigger_fired(TriggerType::AdSample);

        // Third attempt will fail since we're out of quota.
        assert!(!throttler.trigger_can_fire(TriggerType::AdSample));

        // The throttler contains two event timestamps for the above two events.
        // The test clock only moves when told to.
        assert_eq!(
            event_timestamps(&throttler, TriggerType::AdSample),
            vec![base_ts, base_ts]
        );

        // Move the clock forward by 1 day (and a bit) and try the trigger again,
        // quota should be available now.
        test_clock.advance(TimeDelta::from_days(1) + TimeDelta::from_secs(1));
        let advanced_ts = test_clock.now();
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));

        // The previous time stamps should remain in the throttler.
        assert_eq!(
            event_timestamps(&throttler, TriggerType::AdSample),
            vec![base_ts, base_ts]
        );

        // Firing the trigger cleans up the expired timestamps and inserts the
        // new timestamp.
        throttler.trigger_fired(TriggerType::AdSample);
        assert_eq!(
            event_timestamps(&throttler, TriggerType::AdSample),
            vec![advanced_ts]
        );
    }

    #[test]
    fn trigger_quota_persistence() {
        // Trigger quota is persisted in prefs when triggers fire, and retrieved
        // from prefs on startup.
        let (mut throttler, prefs) = new_throttler();
        set_quota_for_trigger_type(&mut throttler, TriggerType::AdSample, 3);
        set_quota_for_trigger_type(&mut throttler, TriggerType::SuspiciousSite, 3);

        // Ensure each trigger can fire.
        assert!(throttler.trigger_can_fire(TriggerType::AdSample));
        assert!(throttler.trigger_can_fire(TriggerType::SuspiciousSite));

        // Fire each trigger to store some events.
        throttler.trigger_fired(TriggerType::AdSample);
        throttler.trigger_fired(TriggerType::AdSample);
        throttler.trigger_fired(TriggerType::AdSample);
        throttler.trigger_fired(TriggerType::SuspiciousSite);
        throttler.trigger_fired(TriggerType::SuspiciousSite);

        // The AD_SAMPLE trigger is now out of quota, while SUSPICIOUS_SITE can
        // still fire one more time.
        assert!(!throttler.trigger_can_fire(TriggerType::AdSample));
        assert!(throttler.trigger_can_fire(TriggerType::SuspiciousSite));

        // Check the pref directly, it should reflect the events for each
        // trigger.
        let event_dict = prefs.get_dict(SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS);
        let ad_sample_events = event_dict.get("2").expect("ad sample events");
        assert_eq!(ad_sample_events.as_list().map(Vec::len), Some(3));
        let suspicious_site_events = event_dict.get("4").expect("suspicious site events");
        assert_eq!(suspicious_site_events.as_list().map(Vec::len), Some(2));

        // To simulate a new startup of the browser, another throttler with the
        // same quota configuration and pref store reads the events from prefs
        // and reflects the same status for each trigger.
        let mut throttler2 = TriggerThrottler::new(Some(prefs.clone()), &FeatureList::default());
        set_quota_for_trigger_type(&mut throttler2, TriggerType::AdSample, 3);
        set_quota_for_trigger_type(&mut throttler2, TriggerType::SuspiciousSite, 3);
        assert!(!throttler2.trigger_can_fire(TriggerType::AdSample));
        assert!(throttler2.trigger_can_fire(TriggerType::SuspiciousSite));
    }

    #[test]
    fn ad_sampler_default_quota() {
        // The ad sampler gets its own default quota.
        let throttler_default = TriggerThrottler::new(None, &FeatureList::default());
        assert_eq!(
            AD_SAMPLER_TRIGGER_DEFAULT_QUOTA,
            throttler_default.get_daily_quota_for_trigger(TriggerType::AdSample)
        );
        assert!(throttler_default.trigger_can_fire(TriggerType::AdSample));
    }

    #[test]
    fn suspicious_site_trigger_default_quota() {
        // The suspicious site trigger is enabled with the default quota, and a
        // Finch parameter replaces it.
        let throttler_default = TriggerThrottler::new(None, &FeatureList::default());
        assert_eq!(
            SUSPICIOUS_SITE_TRIGGER_DEFAULT_QUOTA,
            throttler_default.get_daily_quota_for_trigger(TriggerType::SuspiciousSite)
        );
        assert!(throttler_default.trigger_can_fire(TriggerType::SuspiciousSite));

        let mut features = FeatureList::default();
        features.set_enabled(&SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE, true);
        features.set_param(
            &SUSPICIOUS_SITE_TRIGGER_QUOTA_FEATURE,
            SUSPICIOUS_SITE_TRIGGER_QUOTA_PARAM,
            "7",
        );
        let throttler_finch = TriggerThrottler::new(None, &features);
        assert_eq!(
            7,
            throttler_finch.get_daily_quota_for_trigger(TriggerType::SuspiciousSite)
        );
    }

    #[test]
    fn trigger_type_hash_is_the_value() {
        assert_eq!(TriggerTypeHash.call(TriggerType::PhishySiteInteraction), 8);
    }

    #[test]
    fn zero_stored_timestamp_is_the_null_time() {
        // A stored 0 seconds is the null time, as in
        // `Time::FromSecondsSinceUnixEpoch`. The null time is written back as
        // 0 seconds, as `Time::InSecondsFSinceUnixEpoch` gives 0 for it.
        let (mut throttler, prefs) = new_throttler();
        let mut event_dict = Dict::new();
        let stored: List = [Value::Double(0.0)].into_iter().collect();
        event_dict.insert("2".to_string(), Value::List(stored));
        prefs.set_dict(SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS, event_dict);
        throttler.reset_prefs_for_testing(Some(prefs.clone()));
        assert_eq!(
            event_timestamps(&throttler, TriggerType::AdSample),
            vec![Time::default()]
        );

        // Firing adds one event, and the pref then holds both events.
        throttler.trigger_fired(TriggerType::AdSample);
        let event_dict = prefs.get_dict(SAFE_BROWSING_TRIGGER_EVENT_TIMESTAMPS);
        let written = event_dict
            .get("2")
            .and_then(|value| value.as_list())
            .expect("ad sample events");
        assert_eq!(written.len(), 2);
        match written.first() {
            Some(Value::Double(seconds)) => assert_eq!(*seconds, 0.0),
            other => panic!("expected a double, got {other:?}"),
        }
    }
}
