// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `feed::RequestThrottler`, from `components/feed/core/v2/request_throttler.h`
//! and `.cc`.
//!
//! The C++ takes the local midnight from `base::Time::LocalMidnight()`. This
//! crate has no time zone database, so the caller gives the local midnight as
//! a [`LocalTimeZone`]. [`UtcTimeZone`] is the time zone where the local
//! midnight is the UTC midnight.

use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use components_feed_s2::prefs;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s3::enums::NetworkRequestType;
use components_signin_s6::config::get_feed_config;

/// `base::Time::LocalMidnight()`: the midnight of the local day of a time.
pub trait LocalTimeZone {
    /// The local midnight of the day of `time`.
    fn local_midnight(&self, time: Time) -> Time;
}

/// A time zone where the local midnight is the UTC midnight.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcTimeZone;

impl LocalTimeZone for UtcTimeZone {
    fn local_midnight(&self, time: Time) -> Time {
        let day = TimeDelta::from_days(1).in_micros();
        let since_origin = time.since_origin().in_micros();
        let midnight = since_origin.div_euclid(day) * day;
        Time::from_origin(TimeDelta::from_micros(midnight))
    }
}

/// `GetMaxRequestsPerDay()`: the limit of a request type, or `-1` when the
/// type is not limited.
fn get_max_requests_per_day(request_type: NetworkRequestType) -> i32 {
    let config = get_feed_config();
    match request_type {
        NetworkRequestType::FeedQuery
        | NetworkRequestType::QueryInteractiveFeed
        | NetworkRequestType::QueryBackgroundFeed => config.max_feed_query_requests_per_day,
        NetworkRequestType::UploadActions => config.max_action_upload_requests_per_day,
        NetworkRequestType::NextPage | NetworkRequestType::QueryNextPage => {
            config.max_next_page_requests_per_day
        }
    }
}

/// `DaysSinceOrigin()`: the number of local days since the origin. Times
/// before the Unix epoch give 0.
fn days_since_origin(time_value: Time, zone: &dyn LocalTimeZone) -> i64 {
    if time_value < Time::UNIX_EPOCH {
        0
    } else {
        zone.local_midnight(time_value).since_origin().in_days()
    }
}

/// `feed::RequestThrottler`. It does not own the pref service.
pub struct RequestThrottler<'a> {
    // Provides durable storage.
    pref_service: &'a PrefService,
    clock: Rc<dyn Clock>,
    zone: Rc<dyn LocalTimeZone>,
}

impl<'a> RequestThrottler<'a> {
    /// `RequestThrottler(PrefService*)`. The clock gives `Time::Now()`.
    pub fn new(
        pref_service: &'a PrefService,
        clock: Rc<dyn Clock>,
        zone: Rc<dyn LocalTimeZone>,
    ) -> Self {
        Self {
            pref_service,
            clock,
            zone,
        }
    }

    /// `RequestQuota()`: whether quota is available for another request. It
    /// persists the usage of said quota.
    pub fn request_quota(&self, request_type: NetworkRequestType) -> bool {
        self.reset_counters_if_day_changed();

        let max_requests_per_day = get_max_requests_per_day(request_type);
        if max_requests_per_day == -1 {
            return true;
        }

        // Fetch request counts from prefs. There's an entry for each request
        // type. We may need to resize the list.
        let mut request_counts = prefs::get_throttler_request_counts(self.pref_service);
        let request_count_index = request_type as usize;
        if request_counts.len() <= request_count_index {
            request_counts.resize(request_count_index + 1, 0);
        }
        let requests_already_made = &mut request_counts[request_count_index];
        if *requests_already_made >= max_requests_per_day {
            return false;
        }
        *requests_already_made += 1;
        prefs::set_throttler_request_counts(&request_counts, self.pref_service);
        true
    }

    /// `ResetCountersIfDayChanged()`.
    fn reset_counters_if_day_changed(&self) {
        // Grant new quota on local midnight to spread out when clients that
        // start making un-throttled requests to server.
        let now = self.clock.now();
        let day_changed = days_since_origin(
            prefs::get_last_request_time(self.pref_service),
            self.zone.as_ref(),
        ) != days_since_origin(now, self.zone.as_ref());
        prefs::set_last_request_time(now, self.pref_service);
        if day_changed {
            prefs::set_throttler_request_counts(&[], self.pref_service);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use components_metrics_s2::feed::core::common::pref_names::{
        THROTTLER_LAST_REQUEST_TIME, THROTTLER_REQUEST_COUNT_LIST_PREF_NAME,
    };
    use components_prefs_s1::persistent_pref_store::PersistentPrefStore;
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::PrefStore;
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s1::{Dict, Value};
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_signin_s6::config::set_feed_config_for_testing;
    use components_signin_s6::config::Config;
    use std::cell::RefCell;

    const MAXIMUM_QUERY_REQUESTS_PER_DAY: i32 = 20;
    const MAXIMUM_UPLOAD_ACTIONS_REQUESTS_PER_DAY: i32 = 10;

    /// A user pref store that keeps its values in memory, so reads and writes
    /// are synchronous.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
    }

    impl PrefStore for MemoryPrefStore {
        fn get_value(&self, key: &str) -> Option<Value> {
            self.values.borrow().get(key).cloned()
        }
        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_string(), value);
        }
        fn remove_value(&self, key: &str, _flags: u32) {
            self.values.borrow_mut().remove(key);
        }
        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match self.values.borrow_mut().get_mut(key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }
        fn report_value_changed(&self, _key: &str, _flags: u32) {}
        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            self.values.borrow_mut().insert(key.to_string(), value);
        }
        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            self.values
                .borrow_mut()
                .retain(|key, _| !key.starts_with(prefix));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }
        fn get_read_error(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
            components_prefs_s1::persistent_pref_store::PrefReadError::None
        }
        fn read_prefs(&self) -> components_prefs_s1::persistent_pref_store::PrefReadError {
            components_prefs_s1::persistent_pref_store::PrefReadError::None
        }
        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }
        fn schedule_pending_lossy_writes(&self) {}
        fn on_store_deletion_from_disk(&self) {}
        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The throttler's prefs, registered as `RegisterProfilePrefs` does. The
    /// C++ test uses `TestingPrefServiceSimple`; here the registry is built
    /// with the same two prefs, since `PrefRegistrySimple` cannot give its
    /// `PrefRegistry` away.
    fn make_prefs() -> Rc<components_prefs_s2::pref_service::PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        registry.register_preference(
            THROTTLER_REQUEST_COUNT_LIST_PREF_NAME,
            Value::List(Vec::new()),
            0,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            THROTTLER_LAST_REQUEST_TIME,
            Value::String("0".to_string()),
            0,
            RegisteredPrefType::Time,
        );
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
        factory.create(registry)
    }

    /// Sets the config, and a clock that is at 12:01 AM of the next day.
    fn setup() -> (
        Rc<components_prefs_s2::pref_service::PrefService>,
        TestClock,
    ) {
        set_feed_config_for_testing(Config {
            max_action_upload_requests_per_day: MAXIMUM_UPLOAD_ACTIONS_REQUESTS_PER_DAY,
            max_feed_query_requests_per_day: MAXIMUM_QUERY_REQUESTS_PER_DAY,
            ..Config::default()
        });
        let clock = TestClock::default();
        // Set the clock to 12:01AM.
        let zone = UtcTimeZone;
        let now = clock.now();
        let twelve_o_one =
            zone.local_midnight(now + TimeDelta::from_days(1)) + TimeDelta::from_minutes(1);
        clock.advance(twelve_o_one - now);
        (make_prefs(), clock)
    }

    fn throttler<'a>(
        prefs: &'a components_prefs_s2::pref_service::PrefService,
        clock: &TestClock,
    ) -> RequestThrottler<'a> {
        RequestThrottler::new(prefs, Rc::new(clock.clone()), Rc::new(UtcTimeZone))
    }

    #[test]
    fn request_quota_all_at_once() {
        let (prefs, clock) = setup();
        let throttler = throttler(&prefs, &clock);
        for _ in 0..MAXIMUM_QUERY_REQUESTS_PER_DAY {
            assert!(throttler.request_quota(NetworkRequestType::FeedQuery));
        }
        assert!(!throttler.request_quota(NetworkRequestType::FeedQuery));
    }

    #[test]
    fn quota_is_per_day() {
        let (prefs, clock) = setup();
        let throttler = throttler(&prefs, &clock);
        for _ in 0..MAXIMUM_UPLOAD_ACTIONS_REQUESTS_PER_DAY {
            assert!(throttler.request_quota(NetworkRequestType::UploadActions));
        }
        // Because we started at 12:01AM, we need to advance 24 hours before
        // making another successful request.
        clock.advance(TimeDelta::from_hours(23));
        assert!(!throttler.request_quota(NetworkRequestType::UploadActions));
        clock.advance(TimeDelta::from_hours(1));
        assert!(throttler.request_quota(NetworkRequestType::UploadActions));
    }
}
