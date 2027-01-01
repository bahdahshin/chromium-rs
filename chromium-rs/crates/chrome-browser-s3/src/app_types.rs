// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/child_accounts/time_limits/app_types.h` and
//! `app_types.cc`.
//!
//! `AppActivity::ActiveTime` is [`ActiveTime`], and
//! `AppActivity::ActiveTime::kActiveTimeMergePrecision` is
//! [`ActiveTime::MERGE_PRECISION`]. `base::Time::Now()` and
//! `base::TimeTicks::Now()` are read from the system clock.

use std::cmp::Ordering;
use std::fmt;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta, TimeTicks};
use components_services_s2::app_types::AppType;

/// `ash::app_time::AppRestriction`: the usage restriction of an installed app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppRestriction {
    #[default]
    Unknown,
    /// The app is not available for the user.
    Blocked,
    /// A daily time limit is enforced.
    TimeLimit,
}

/// `ash::app_time::AppState`. The values are persisted in the user pref
/// service, so they are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AppState {
    /// The app is available for the user.
    Available = 0,
    /// The app cannot be restricted.
    AlwaysAvailable = 1,
    /// The app is blocked.
    Blocked = 2,
    /// The daily time limit was reached.
    LimitReached = 3,
    /// The app is uninstalled.
    Uninstalled = 4,
}

/// `ash::app_time::AppNotification`: the notification shown to the child.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppNotification {
    #[default]
    Unknown,
    FiveMinutes,
    OneMinute,
    TimeLimitReached,
    TimeLimitChanged,
    Blocked,
    Available,
}

/// `ash::app_time::ChromeAppActivityState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChromeAppActivityState {
    /// The browser is active.
    Active,
    /// The browser window is not active.
    Inactive,
}

/// The name of an app type in the log output of `AppId`.
fn app_type_to_string(app_type: AppType) -> &'static str {
    match app_type {
        AppType::Unknown => "Unknown",
        AppType::Arc => "Arc",
        AppType::Web => "Web",
        AppType::ChromeApp | AppType::Extension => "Extension",
        AppType::Crostini => "Crostini",
        AppType::PluginVm => "Plugin VM",
        AppType::Remote => "Remote",
        AppType::Borealis => "Borealis",
        AppType::Bruschetta => "Bruschetta",
        AppType::SystemWeb => "SystemWeb",
    }
}

/// `base::Time::Now()`.
fn time_now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Time::UNIX_EPOCH
        + TimeDelta::from_micros(i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX))
}

/// `base::TimeTicks::Now()`: a monotonic clock that starts at zero.
fn time_ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    TimeTicks::from_origin(TimeDelta::from_micros(
        i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
    ))
}

/// `CanMerge()`: whether the two periods overlap, or are within the merge
/// precision of each other.
fn can_merge(t1: &ActiveTime, t2: &ActiveTime) -> bool {
    if t1.active_from <= t2.active_from
        && t1.active_to >= t2.active_from - ActiveTime::MERGE_PRECISION
    {
        return true;
    }
    t2.active_from <= t1.active_from && t2.active_to >= t1.active_from - ActiveTime::MERGE_PRECISION
}

/// Identifies an app for app time limits. ARC++ apps are identified by their
/// Android package name. Other apps use the 32 character Chrome app id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppId {
    app_type: AppType,
    /// The package name for ARC apps, and the Chrome app id otherwise.
    app_id: String,
}

impl AppId {
    /// `AppId::AppId(apps::AppType, const std::string&)`. The id is not
    /// checked in release builds, as in the C++ DCHECK.
    pub fn new(app_type: AppType, app_id: impl Into<String>) -> Self {
        let app_id = app_id.into();
        debug_assert!(!app_id.is_empty());
        Self { app_type, app_id }
    }

    pub fn app_type(&self) -> AppType {
        self.app_type
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }
}

/// `AppId::operator<` compares the app ids only, not the app types. A map
/// keyed by `AppId` therefore treats two ids with the same app id as one key.
impl Ord for AppId {
    fn cmp(&self, other: &Self) -> Ordering {
        self.app_id.cmp(&other.app_id)
    }
}

impl PartialOrd for AppId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `operator<<(std::ostream&, const AppId&)`.
impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            " [{} : {}]",
            app_type_to_string(self.app_type),
            self.app_id
        )
    }
}

/// `PauseAppInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PauseAppInfo {
    pub app_id: AppId,
    pub daily_limit: TimeDelta,
    pub show_pause_dialog: bool,
}

impl PauseAppInfo {
    pub fn new(app: AppId, limit: TimeDelta, show_dialog: bool) -> Self {
        Self {
            app_id: app,
            daily_limit: limit,
            show_pause_dialog: show_dialog,
        }
    }
}

/// `AppLimit`: a restriction that can be applied to an installed app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppLimit {
    restriction: AppRestriction,
    daily_limit: Option<TimeDelta>,
    last_updated: Time,
}

impl AppLimit {
    /// Creates an `AppLimit`. `daily_limit` is set if and only if
    /// `restriction` is not `Blocked`, and it is in the range [0, 24] hours.
    ///
    /// # Panics
    ///
    /// Panics if those conditions do not hold, as the C++ CHECKs do.
    pub fn new(
        restriction: AppRestriction,
        daily_limit: Option<TimeDelta>,
        last_updated: Time,
    ) -> Self {
        assert_eq!(
            restriction == AppRestriction::Blocked,
            daily_limit.is_none()
        );
        if let Some(limit) = daily_limit {
            assert!(limit >= TimeDelta::ZERO);
            assert!(limit <= TimeDelta::from_hours(24));
        }
        Self {
            restriction,
            daily_limit,
            last_updated,
        }
    }

    pub fn restriction(&self) -> AppRestriction {
        self.restriction
    }

    pub fn last_updated(&self) -> Time {
        self.last_updated
    }

    pub fn daily_limit(&self) -> Option<TimeDelta> {
        self.daily_limit
    }
}

/// `AppActivity::ActiveTime`: a period in which an app was active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActiveTime {
    active_from: Time,
    active_to: Time,
}

impl ActiveTime {
    /// `AppActivity::ActiveTime::kActiveTimeMergePrecision`.
    pub const MERGE_PRECISION: TimeDelta = TimeDelta::from_secs(1);

    /// Creates an `ActiveTime`.
    ///
    /// # Panics
    ///
    /// Panics unless `end` is later than `start`.
    pub fn new(start: Time, end: Time) -> Self {
        assert!(end > start);
        Self {
            active_from: start,
            active_to: end,
        }
    }

    /// If `t1` and `t2` overlap or are within [`Self::MERGE_PRECISION`] of
    /// each other, returns a period from the earlier start to the later end.
    pub fn merge(t1: &ActiveTime, t2: &ActiveTime) -> Option<ActiveTime> {
        if !can_merge(t1, t2) {
            return None;
        }
        let active_from = t1.active_from.min(t2.active_from);
        let active_to = t1.active_to.max(t2.active_to);
        Some(ActiveTime::new(active_from, active_to))
    }

    /// Whether `timestamp` is inside this period.
    pub fn contains(&self, timestamp: Time) -> bool {
        self.active_from < timestamp && self.active_to > timestamp
    }

    /// Whether `timestamp` is earlier than the start of this period.
    pub fn is_earlier_than(&self, timestamp: Time) -> bool {
        self.active_to <= timestamp
    }

    /// Whether `timestamp` is later than the end of this period.
    pub fn is_later_than(&self, timestamp: Time) -> bool {
        self.active_from >= timestamp
    }

    pub fn active_from(&self) -> Time {
        self.active_from
    }

    /// # Panics
    ///
    /// Panics unless `active_from` is earlier than the end of the period.
    pub fn set_active_from(&mut self, active_from: Time) {
        assert!(self.active_to > active_from);
        self.active_from = active_from;
    }

    pub fn active_to(&self) -> Time {
        self.active_to
    }

    /// # Panics
    ///
    /// Panics unless `active_to` is later than the start of the period.
    pub fn set_active_to(&mut self, active_to: Time) {
        assert!(active_to > self.active_from);
        self.active_to = active_to;
    }
}

/// `AppActivity`: the activity of an app.
#[derive(Clone, Debug)]
pub struct AppActivity {
    is_active: bool,
    last_notification: AppNotification,
    /// Current state of the app. Activity may be kept for an uninstalled app.
    app_state: AppState,
    /// The sum of the active times since the last reset.
    running_active_time: TimeDelta,
    /// The periods in which the app was active.
    active_times: Vec<ActiveTime>,
    /// The monotonic time of the last update of the activity.
    last_updated_time_ticks: TimeTicks,
}

impl AppActivity {
    /// Creates an `AppActivity` in state `app_state`, with no running time.
    pub fn new(app_state: AppState) -> Self {
        Self::with_running_active_time(app_state, TimeDelta::ZERO)
    }

    /// Creates an `AppActivity` in state `app_state`, with
    /// `running_active_time` already counted.
    pub fn with_running_active_time(app_state: AppState, running_active_time: TimeDelta) -> Self {
        Self {
            is_active: false,
            last_notification: AppNotification::Unknown,
            app_state,
            running_active_time,
            active_times: Vec::new(),
            last_updated_time_ticks: time_ticks_now(),
        }
    }

    pub fn set_app_state(&mut self, app_state: AppState) {
        self.app_state = app_state;
        self.capture_ongoing_activity(time_now());
        if !self.is_active {
            self.last_updated_time_ticks = time_ticks_now();
        }
    }

    /// # Panics
    ///
    /// Panics if the app is already active, or if its state is neither
    /// `Available` nor `AlwaysAvailable`.
    pub fn set_app_active(&mut self, _timestamp: Time) {
        assert!(!self.is_active);
        assert!(matches!(
            self.app_state,
            AppState::Available | AppState::AlwaysAvailable
        ));
        self.is_active = true;
        self.last_updated_time_ticks = time_ticks_now();
    }

    pub fn set_app_inactive(&mut self, timestamp: Time) {
        if !self.is_active {
            return;
        }
        self.capture_ongoing_activity(timestamp);
        self.is_active = false;
    }

    /// Called when the reset time is reached. If the app is running, the
    /// activity up to `timestamp` is logged first.
    pub fn reset_running_active_time(&mut self, timestamp: Time) {
        self.capture_ongoing_activity(timestamp);
        self.running_active_time = TimeDelta::ZERO;
    }

    /// The running active time, including the ongoing activity.
    pub fn running_active_time(&self) -> TimeDelta {
        if !self.is_active {
            return self.running_active_time;
        }
        self.running_active_time + (time_ticks_now() - self.last_updated_time_ticks)
    }

    /// Adds the current activity to `active_times`. If the app is active, the
    /// activity is saved until `timestamp`.
    ///
    /// # Panics
    ///
    /// Panics if `timestamp` is earlier than the start of the ongoing activity.
    pub fn capture_ongoing_activity(&mut self, timestamp: Time) {
        if !self.is_active {
            return;
        }
        let now = time_ticks_now();
        let active_time = now - self.last_updated_time_ticks;
        self.running_active_time += active_time;
        let start_time = timestamp - active_time;
        assert!(timestamp >= start_time);
        if timestamp > start_time {
            self.active_times
                .push(ActiveTime::new(start_time, timestamp));
        }
        self.last_updated_time_ticks = now;
    }

    /// Moves the active times out of this object, which leaves it empty.
    pub fn take_active_times(&mut self) -> Vec<ActiveTime> {
        std::mem::take(&mut self.active_times)
    }

    pub fn is_active(&self) -> bool {
        self.is_active
    }

    pub fn app_state(&self) -> AppState {
        self.app_state
    }

    pub fn active_times(&self) -> &[ActiveTime] {
        &self.active_times
    }

    pub fn last_notification(&self) -> AppNotification {
        self.last_notification
    }

    pub fn set_last_notification(&mut self, notification: AppNotification) {
        self.last_notification = notification;
    }

    /// Sets the running active time. Chrome and web apps share one time limit,
    /// so this keeps the running time the same across them.
    ///
    /// # Panics
    ///
    /// Panics if the app is active.
    pub fn set_running_active_time(&mut self, time: TimeDelta) {
        assert!(!self.is_active);
        self.running_active_time = time;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses "DD Mon YYYY HH:MM:SS PST", the form the C++ tests use.
    fn time_from_string(text: &str) -> Time {
        let parts: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(parts.len(), 5);
        let day: i64 = parts[0].parse().unwrap_or(0);
        let month = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ]
        .iter()
        .position(|m| *m == parts[1])
        .map_or(0, |i| i64::try_from(i).unwrap_or(0) + 1);
        let year: i64 = parts[2].parse().unwrap_or(0);
        let clock: Vec<i64> = parts[3]
            .split(':')
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        assert_eq!(clock.len(), 3);
        assert_eq!(parts[4], "PST");
        let days = days_from_civil(year, month, day);
        let local_secs = days * 86_400 + clock[0] * 3600 + clock[1] * 60 + clock[2];
        // PST is UTC minus eight hours.
        Time::UNIX_EPOCH + TimeDelta::from_secs(local_secs + 8 * 3600)
    }

    fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (month + 9) % 12;
        let doy = (153 * mp + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    #[test]
    fn time_from_string_matches_utc() {
        // 11 Jan 2020 10:00:00 PST is 18:00 UTC.
        let expected = Time::UNIX_EPOCH + TimeDelta::from_secs(1_578_765_600);
        assert_eq!(time_from_string("11 Jan 2020 10:00:00 PST"), expected);
    }

    #[test]
    fn create_active_time() {
        let start = time_from_string("11 Jan 2020 10:00:00 PST");
        let end = time_from_string("11 Jan 2020 10:10:00 PST");
        // Create ActiveTime with the correct timestamps.
        let active_time = ActiveTime::new(start, end);
        assert_eq!(start, active_time.active_from());
        assert_eq!(end, active_time.active_to());
    }

    #[test]
    #[should_panic]
    fn create_active_time_with_equal_timestamps_panics() {
        let start = time_from_string("11 Jan 2020 10:00:00 PST");
        let _ = ActiveTime::new(start, start);
    }

    #[test]
    #[should_panic]
    fn create_active_time_with_reversed_timestamps_panics() {
        let start = time_from_string("11 Jan 2020 10:00:00 PST");
        let end = time_from_string("11 Jan 2020 10:10:00 PST");
        let _ = ActiveTime::new(end, start);
    }

    #[test]
    #[should_panic]
    fn set_active_from_to_end_panics() {
        let mut active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );
        let start_equal_end = active_time.active_to();
        active_time.set_active_from(start_equal_end);
    }

    #[test]
    #[should_panic]
    fn set_active_from_after_end_panics() {
        let mut active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );
        let start_after_end = active_time.active_to() + TimeDelta::from_secs(1);
        active_time.set_active_from(start_after_end);
    }

    #[test]
    #[should_panic]
    fn set_active_to_equal_start_panics() {
        let mut active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );
        let end_equal_start = active_time.active_from();
        active_time.set_active_to(end_equal_start);
    }

    #[test]
    #[should_panic]
    fn set_active_to_before_start_panics() {
        let mut active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );
        let end_before_start = active_time.active_from() - TimeDelta::from_secs(1);
        active_time.set_active_to(end_before_start);
    }

    #[test]
    fn set_active_from_and_to_inside_range() {
        let mut active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );
        let new_start = time_from_string("11 Jan 2020 09:59:00 PST");
        active_time.set_active_from(new_start);
        assert_eq!(active_time.active_from(), new_start);
        let new_end = time_from_string("11 Jan 2020 10:11:00 PST");
        active_time.set_active_to(new_end);
        assert_eq!(active_time.active_to(), new_end);
    }

    #[test]
    fn active_time_timestamp_comparisons() {
        let active_time = ActiveTime::new(
            time_from_string("11 Jan 2020 10:00:00 PST"),
            time_from_string("11 Jan 2020 10:10:00 PST"),
        );

        let contained = time_from_string("11 Jan 2020 10:05:00 PST");
        assert!(active_time.contains(contained));
        assert!(!active_time.is_earlier_than(contained));
        assert!(!active_time.is_later_than(contained));

        let before = time_from_string("11 Jan 2020 09:58:00 PST");
        assert!(!active_time.contains(before));
        assert!(!active_time.is_earlier_than(before));
        assert!(active_time.is_later_than(before));

        let after = time_from_string("11 Jan 2020 10:11:00 PST");
        assert!(!active_time.contains(after));
        assert!(active_time.is_earlier_than(after));
        assert!(!active_time.is_later_than(after));

        let equal_start = active_time.active_from();
        assert!(!active_time.contains(equal_start));
        assert!(!active_time.is_earlier_than(equal_start));
        assert!(active_time.is_later_than(equal_start));

        let equal_end = active_time.active_to();
        assert!(!active_time.contains(equal_end));
        assert!(active_time.is_earlier_than(equal_end));
        assert!(!active_time.is_later_than(equal_end));
    }

    #[test]
    fn merge_active_times() {
        let delta = TimeDelta::from_millis(500);
        let time1 = time_from_string("11 Jan 2020 10:00:00 PST");
        let time2 = time_from_string("11 Jan 2020 10:10:00 PST");
        let time3 = time_from_string("11 Jan 2020 10:20:00 PST");

        let active_time_1 = ActiveTime::new(time1, time2);
        let active_time_2 = ActiveTime::new(time2 + delta, time3);
        let active_time_3 = ActiveTime::new(time2 + TimeDelta::from_millis(1500), time3);

        let expected = Some(ActiveTime::new(time1, time3));
        assert_eq!(ActiveTime::merge(&active_time_1, &active_time_2), expected);
        assert_eq!(ActiveTime::merge(&active_time_2, &active_time_1), expected);

        assert!(ActiveTime::merge(&active_time_1, &active_time_3).is_none());
        assert!(ActiveTime::merge(&active_time_3, &active_time_1).is_none());

        assert_eq!(
            ActiveTime::merge(&active_time_2, &active_time_3),
            Some(ActiveTime::new(time2 + delta, time3))
        );
    }

    #[test]
    fn app_id_orders_by_app_id_only() {
        let a = AppId::new(AppType::Web, "aaa");
        let b = AppId::new(AppType::Arc, "bbb");
        assert!(a < b);
        assert_eq!(a.to_string(), " [Web : aaa]");
        assert_eq!(
            AppId::new(AppType::ChromeApp, "x").to_string(),
            " [Extension : x]"
        );
    }

    #[test]
    fn app_limit_accepts_valid_limits() {
        let now = time_from_string("11 Jan 2020 10:00:00 PST");
        let limit = AppLimit::new(
            AppRestriction::TimeLimit,
            Some(TimeDelta::from_hours(24)),
            now,
        );
        assert_eq!(limit.daily_limit(), Some(TimeDelta::from_hours(24)));
        let blocked = AppLimit::new(AppRestriction::Blocked, None, now);
        assert_eq!(blocked.restriction(), AppRestriction::Blocked);
        assert_eq!(blocked.last_updated(), now);
    }

    #[test]
    #[should_panic]
    fn app_limit_rejects_blocked_with_daily_limit() {
        let now = time_from_string("11 Jan 2020 10:00:00 PST");
        let _ = AppLimit::new(AppRestriction::Blocked, Some(TimeDelta::from_hours(1)), now);
    }

    #[test]
    #[should_panic]
    fn app_limit_rejects_limit_over_a_day() {
        let now = time_from_string("11 Jan 2020 10:00:00 PST");
        let _ = AppLimit::new(
            AppRestriction::TimeLimit,
            Some(TimeDelta::from_hours(25)),
            now,
        );
    }
}
