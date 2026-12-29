// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/device_statistics_scheduler.{h,cc}`.
//!
//! Schedules the recording of multi-account device metrics (from
//! `DeviceStatisticsTracker`) once per day.
//!
//! The C++ `base::WallClockTimer`, `base::RandTimeDeltaUpTo` and the global
//! `FeatureList` are taken as the traits or values of this module. The C++
//! `IdentityManager::Observer` registration is done by the embedder, which calls
//! [`DeviceStatisticsScheduler::on_refresh_tokens_loaded`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s1::base::features::{
    SYNC_RECORD_DEVICE_STATISTICS_METRICS, SYNC_RECORD_DEVICE_STATISTICS_METRICS_JITTER,
};
use components_sync_s15::device_statistics_tracker::{
    DeviceStatisticsTracker, IdentityManager, RequestFactory, TaskPoster, TrackerDeps,
};
use components_sync_s3::service::device_statistics_request::DeviceStatisticsRequest;
use google_apis_common_s1::time_util::{explode, from_exploded, LocalTimeZone};
use third_party_api::crypto::SecureRandom;
use url_s2::gurl::GURL;

/// The pref that holds the last time the metrics were attempted to be recorded.
const LAST_ATTEMPTED_TO_RECORD_PREF: &str = "sync.device_statistics_timestamp";

/// Delay before downloading device statistics and recording related metrics.
/// The exact number is somewhat arbitrary, chosen to ensure that refresh tokens
/// are loaded, the local cache GUID is up to date, and to avoid interfering with
/// general (sync or browser) startup.
pub const STARTUP_DELAY: TimeDelta = TimeDelta::from_secs(30);

thread_local! {
    // The C++ global `g_startup_delay_override_for_testing`. It is per thread,
    // so that tests on several threads do not share it.
    static STARTUP_DELAY_OVERRIDE_FOR_TESTING: Cell<Option<TimeDelta>> = const { Cell::new(None) };
}

/// Makes `base::WallClockTimer`: a one-shot timer that fires at a wall clock time.
pub trait WallClockTimer {
    /// `Start(FROM_HERE, at, task)`. Replaces a pending task.
    fn start(&self, at: Time, task: Box<dyn FnOnce()>);
    /// `IsRunning()`.
    fn is_running(&self) -> bool;
    /// `Stop()`.
    fn stop(&self);
}

/// The `DeviceStatisticsScheduler::Delegate` of the C++ class.
pub trait DeviceStatisticsDelegate {
    fn is_device_statistics_metric_reporting_enabled(&self) -> bool;
    fn create_device_statistics_request(
        &self,
        account: &CoreAccountInfo,
        sync_server_url: &GURL,
    ) -> Box<dyn DeviceStatisticsRequest>;
    fn get_current_device_cache_guids_for_device_statistics(&self) -> BTreeSet<String>;
}

/// The collaborators of the scheduler, besides the `Delegate`.
pub struct SchedulerDeps {
    pub pref_service: Rc<PrefService>,
    pub identity_manager: Rc<dyn IdentityManager>,
    pub clock: Rc<dyn Clock>,
    pub task_poster: Rc<dyn TaskPoster>,
    pub random: Rc<dyn SecureRandom>,
    pub next_run_timer: Rc<dyn WallClockTimer>,
    pub features: Rc<FeatureList>,
    /// The local time zone of `NextLocalMidnight()`. The embedder gives the
    /// system zone. `UtcLocalTimeZone` is used when the system has none.
    pub local_time_zone: Rc<dyn LocalTimeZone>,
}

/// `RegisterProfilePrefs`.
pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
    registry.register_time_pref(
        LAST_ATTEMPTED_TO_RECORD_PREF,
        Time::from_origin(TimeDelta::ZERO),
        0,
    );
}

/// `SetStartupDelayForTesting(delay)`, for the current thread.
pub fn set_startup_delay_for_testing(delay: TimeDelta) {
    STARTUP_DELAY_OVERRIDE_FOR_TESTING.with(|cell| cell.set(Some(delay)));
}

/// `ResetStartupDelayForTesting()`, for the current thread.
pub fn reset_startup_delay_for_testing() {
    STARTUP_DELAY_OVERRIDE_FOR_TESTING.with(|cell| cell.set(None));
}

/// Whether `year` is a leap year in the Gregorian calendar.
fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days in `month` (1 to 12) of `year`.
fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `base::Time::NextLocalMidnight()`: midnight of the day after the local day of
/// `time`, in `zone`, or in UTC when `zone` is `None`.
pub fn next_local_midnight(time: Time, zone: Option<&dyn LocalTimeZone>) -> Time {
    let mut exploded = explode(time, zone);
    // Roll the date over into the next month, and the next year, by hand. A day
    // past the end of the month is not a valid `Exploded`.
    if exploded.day_of_month >= days_in_month(exploded.year, exploded.month) {
        exploded.day_of_month = 1;
        if exploded.month == 12 {
            exploded.month = 1;
            exploded.year += 1;
        } else {
            exploded.month += 1;
        }
    } else {
        exploded.day_of_month += 1;
    }
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    // The date was made valid above, so the conversion succeeds.
    from_exploded(&exploded, zone).unwrap_or(time)
}

/// Responsible for scheduling the recording of multi-account device metrics
/// once per day.
pub struct DeviceStatisticsScheduler {
    weak_self: Weak<Self>,
    creation_time: Time,
    jitter: TimeDelta,
    delegate: Rc<dyn DeviceStatisticsDelegate>,
    deps: SchedulerDeps,
    sync_server_url: GURL,
    // Only used while the refresh tokens aren't loaded yet.
    identity_observed: Cell<bool>,
    tracker: RefCell<Option<Rc<DeviceStatisticsTracker>>>,
}

impl DeviceStatisticsScheduler {
    /// Starts the periodic recording of metrics once per day: If there was no
    /// previous invocation today, kicks off a recording run immediately. If
    /// metrics *were* recorded today already, and every time a recording run
    /// finishes, schedules another run for the next day.
    pub fn new(
        delegate: Rc<dyn DeviceStatisticsDelegate>,
        deps: SchedulerDeps,
        sync_server_url: &GURL,
    ) -> Rc<Self> {
        let creation_time = deps.clock.now();
        let jitter = rand_time_delta_up_to(deps.random.as_ref(), TimeDelta::from_hours(1));
        let scheduler = Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            creation_time,
            jitter,
            delegate,
            deps,
            sync_server_url: sync_server_url.clone(),
            identity_observed: Cell::new(false),
            tracker: RefCell::new(None),
        });
        if scheduler
            .deps
            .features
            .is_enabled(&SYNC_RECORD_DEVICE_STATISTICS_METRICS)
        {
            if scheduler.deps.identity_manager.are_refresh_tokens_loaded() {
                scheduler.schedule_next_run();
            } else {
                scheduler.identity_observed.set(true);
            }
        }
        scheduler
    }

    /// `IdentityManager::Observer::OnRefreshTokensLoaded`.
    pub fn on_refresh_tokens_loaded(&self) {
        self.identity_observed.set(false);
        self.schedule_next_run();
    }

    /// `ComputeEarliestAllowedTimeToRun()`.
    fn compute_earliest_allowed_time_to_run(&self) -> Time {
        let now = self.deps.clock.now();
        // Ensure the "last recorded" timestamp is not in the future.
        let last_recorded_at = self
            .deps
            .pref_service
            .get_time(LAST_ATTEMPTED_TO_RECORD_PREF)
            .min(now);

        let mut earliest_allowed = now;
        if self
            .deps
            .features
            .is_enabled(&SYNC_RECORD_DEVICE_STATISTICS_METRICS_JITTER)
        {
            if !last_recorded_at.is_null() {
                // The metrics should be recorded at most once per calendar day, and
                // never within 12 hours of the last attempt. Add random jitter to
                // avoid traffic spikes at midnight.
                earliest_allowed = self
                    .next_local_midnight(last_recorded_at)
                    .max(last_recorded_at + TimeDelta::from_hours(12))
                    + self.jitter;
            }
        } else {
            // The metrics should be recorded once per calendar day, so the next
            // possible time is midnight on the following day.
            earliest_allowed = if last_recorded_at.is_null() {
                now
            } else {
                self.next_local_midnight(last_recorded_at)
            };
            if earliest_allowed > now {
                // Recording has already happened today. Wait until noon on the
                // following day to record again.
                earliest_allowed = earliest_allowed + TimeDelta::from_hours(12);
            }
            // Defense-in-depth against clock/timezone changes: never run again
            // within 12 hours of the last attempt.
            if !last_recorded_at.is_null() {
                earliest_allowed =
                    earliest_allowed.max(last_recorded_at + TimeDelta::from_hours(12));
            }
        }

        // If metrics reporting is disabled, try again one day from now at the
        // earliest.
        if !self
            .delegate
            .is_device_statistics_metric_reporting_enabled()
        {
            earliest_allowed = earliest_allowed.max(now + TimeDelta::from_days(1));
        }

        // At browser startup, wait some time before recording for the first time.
        let startup_delay = STARTUP_DELAY_OVERRIDE_FOR_TESTING
            .with(Cell::get)
            .unwrap_or(STARTUP_DELAY);
        earliest_allowed.max(self.creation_time + startup_delay)
    }

    /// `NextLocalMidnight()` in the zone of the scheduler.
    fn next_local_midnight(&self, time: Time) -> Time {
        next_local_midnight(time, Some(self.deps.local_time_zone.as_ref()))
    }

    fn schedule_next_run(&self) {
        assert!(
            self.deps
                .features
                .is_enabled(&SYNC_RECORD_DEVICE_STATISTICS_METRICS),
            "the feature must be enabled"
        );
        assert!(!self.deps.next_run_timer.is_running());
        assert!(self.tracker.borrow().is_none());
        assert!(self.deps.identity_manager.are_refresh_tokens_loaded());

        // `compute_earliest_allowed_time_to_run()` may be in the past, in which
        // case `run` gets posted immediately.
        let weak = self.weak_self.clone();
        self.deps.next_run_timer.start(
            self.compute_earliest_allowed_time_to_run(),
            Box::new(move || {
                if let Some(scheduler) = weak.upgrade() {
                    scheduler.run();
                }
            }),
        );
    }

    fn run(&self) {
        assert!(self.tracker.borrow().is_none());
        let earliest_allowed = self.compute_earliest_allowed_time_to_run();
        let now = self.deps.clock.now();
        if earliest_allowed > now {
            // This shouldn't usually happen, since runs get scheduled for the time
            // when they'll be allowed. It could happen e.g. if the metrics opt-in
            // changed, or if there's something wrong with the device clock.
            self.schedule_next_run();
            return;
        }

        self.deps
            .pref_service
            .set_time(LAST_ATTEMPTED_TO_RECORD_PREF, now);

        let delegate = self.delegate.clone();
        let request_factory: RequestFactory =
            Rc::new(move |account, url| delegate.create_device_statistics_request(account, url));
        let tracker = Rc::new(DeviceStatisticsTracker::new(
            TrackerDeps {
                identity_manager: self.deps.identity_manager.clone(),
                clock: self.deps.clock.clone(),
                task_poster: self.deps.task_poster.clone(),
                random: self.deps.random.clone(),
                local_build: components_sync_s15::device_statistics_tracker::LocalBuild::Linux,
            },
            self.sync_server_url.clone(),
            request_factory,
            self.delegate
                .get_current_device_cache_guids_for_device_statistics(),
        ));
        *self.tracker.borrow_mut() = Some(tracker.clone());

        // The tracker is owned by this object, so the callback holds a weak
        // reference, as the C++ `Unretained` does.
        let weak = self.weak_self.clone();
        tracker.start(
            &url_parse_s1::Url::default(),
            Box::new(move || {
                if let Some(scheduler) = weak.upgrade() {
                    scheduler.run_done();
                }
            }),
        );
    }

    fn run_done(&self) {
        // Take the tracker out and end the borrow before it is dropped.
        let tracker = self.tracker.borrow_mut().take();
        drop(tracker);
        self.schedule_next_run();
    }
}

/// `base::RandTimeDeltaUpTo(max)`: a uniform random delta in `[0, max)`, drawn
/// from `random`.
fn rand_time_delta_up_to(random: &dyn SecureRandom, max: TimeDelta) -> TimeDelta {
    let max_micros = max.in_micros().max(1);
    let mut bytes = [0u8; 8];
    random.fill(&mut bytes);
    let draw = u64::from_le_bytes(bytes) % (max_micros as u64);
    TimeDelta::from_micros(draw as i64)
}

#[cfg(test)]
mod tests;
