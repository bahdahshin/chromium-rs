// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/launchpad/launchpad_deadline_formatter.{h,cc}`.
//!
//! The C++ functions take `base::Time now = base::Time::Now()`. Here `now` is
//! always a parameter. The local time zone and the date and time text come
//! from a [`DeadlineLocale`]: the C++ reads them from the system (ICU and
//! `base::i18n`). [`EnUsDeadlineLocale`] writes the English text that the C++
//! tests expect.

use chrome_browser_s25::launchpad_task::{
    is_task_deadline_expired, is_valid_deadline_date, is_valid_timestamp, DeadlineDate,
    LaunchpadTask, LocalTimeZone, TaskDeadline, TaskStatus, UtcLocalTime,
};
use chromeos_ash_s12::time_utils::Exploded;
use chromium_base::time::{Time, TimeDelta};

/// The local time zone, and the text of the dates and times in it.
pub trait DeadlineLocale: LocalTimeZone {
    /// The weekday name of `time` in local time, such as "Saturday"
    /// (`IcuBridge::date_time_formatter().Format(time, E::Long())`).
    fn format_weekday_long(&self, time: Time) -> String;

    /// `base::TimeFormatShortDate()`: the date of `time` in local time.
    fn format_short_date(&self, time: Time) -> String;

    /// `base::TimeFormatTimeOfDay()`: the time of day of `time` in local time.
    fn format_time_of_day(&self, time: Time) -> String;
}

const WEEKDAY_NAMES: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// English text for a local time zone, as the C++ tests expect it.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnUsDeadlineLocale<Z: LocalTimeZone> {
    zone: Z,
}

impl<Z: LocalTimeZone> EnUsDeadlineLocale<Z> {
    /// A locale in the given time zone.
    pub fn new(zone: Z) -> Self {
        Self { zone }
    }
}

impl<Z: LocalTimeZone> LocalTimeZone for EnUsDeadlineLocale<Z> {
    fn local_explode(&self, time: Time) -> Exploded {
        self.zone.local_explode(time)
    }

    fn local_time_from_exploded(&self, exploded: &Exploded) -> Option<Time> {
        self.zone.local_time_from_exploded(exploded)
    }
}

impl<Z: LocalTimeZone> DeadlineLocale for EnUsDeadlineLocale<Z> {
    fn format_weekday_long(&self, time: Time) -> String {
        let exploded = self.zone.local_explode(time);
        usize::try_from(exploded.day_of_week)
            .ok()
            .and_then(|index| WEEKDAY_NAMES.get(index))
            .map_or_else(String::new, |name| (*name).to_owned())
    }

    fn format_short_date(&self, time: Time) -> String {
        let exploded = self.zone.local_explode(time);
        let month = usize::try_from(exploded.month - 1)
            .ok()
            .and_then(|index| MONTH_NAMES.get(index))
            .copied()
            .unwrap_or("");
        format!("{month} {}, {}", exploded.day_of_month, exploded.year)
    }

    fn format_time_of_day(&self, time: Time) -> String {
        let exploded = self.zone.local_explode(time);
        let hour12 = match exploded.hour % 12 {
            0 => 12,
            hour => hour,
        };
        let suffix = if exploded.hour < 12 { "AM" } else { "PM" };
        format!("{hour12}:{:02} {suffix}", exploded.minute)
    }
}

/// `base::Time::Exploded::HasValidValues()`.
fn has_valid_values(exploded: &Exploded) -> bool {
    (1..=12).contains(&exploded.month)
        && (0..=6).contains(&exploded.day_of_week)
        && (1..=31).contains(&exploded.day_of_month)
        && (0..=23).contains(&exploded.hour)
        && (0..=59).contains(&exploded.minute)
        && (0..=60).contains(&exploded.second)
        && (0..=999).contains(&exploded.millisecond)
}

/// `Time::FromUTCExploded()` of the date at midnight.
fn utc_midnight_of(year: i32, month: i32, day: i32) -> Option<Time> {
    let mut exploded = UtcLocalTime.local_explode(Time::from_time_t(0));
    exploded.year = year;
    exploded.month = month;
    exploded.day_of_month = day;
    exploded.hour = 0;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    UtcLocalTime.local_time_from_exploded(&exploded)
}

/// `Time::NextLocalMidnight()`. The midnight of the next local day, which
/// also holds for days of 23 and 25 hours.
fn next_local_midnight<L: LocalTimeZone>(zone: &L, now: Time) -> Time {
    // Every local day is 23 to 25 hours long, so 25 hours after the midnight
    // of a day lies on the next day.
    let midnight = zone.local_midnight(now);
    zone.local_midnight(midnight + TimeDelta::from_hours(25))
}

/// `GetLocalCalendarDaysDiff(int year, int month, int day, Time now)`: the
/// number of days from the local day of `now` to the given date.
fn get_local_calendar_days_diff_ymd<L: LocalTimeZone>(
    zone: &L,
    year: i32,
    month: i32,
    day: i32,
    now: Time,
) -> Option<i64> {
    let local_today = zone.local_explode(now);
    if !has_valid_values(&local_today) {
        return None;
    }
    let target_utc = utc_midnight_of(year, month, day)?;
    let today_utc = utc_midnight_of(
        local_today.year,
        local_today.month,
        local_today.day_of_month,
    )?;
    Some((target_utc - today_utc).in_days())
}

/// `GetLocalCalendarDaysDiff(base::Time time, base::Time now)`.
fn get_local_calendar_days_diff_time<L: LocalTimeZone>(
    zone: &L,
    time: Time,
    now: Time,
) -> Option<i64> {
    let exploded = zone.local_explode(time);
    if !has_valid_values(&exploded) {
        return None;
    }
    get_local_calendar_days_diff_ymd(
        zone,
        exploded.year,
        exploded.month,
        exploded.day_of_month,
        now,
    )
}

/// `FormatFutureDayDeadline()`.
fn format_future_day_deadline<L: DeadlineLocale>(
    locale: &L,
    local_time: Time,
    days_diff: i64,
) -> String {
    if days_diff < 7 {
        return format!("Due {}", locale.format_weekday_long(local_time));
    }
    format!("Due {}", locale.format_short_date(local_time))
}

/// `FormatDateDeadline()`.
fn format_date_deadline<L: DeadlineLocale>(locale: &L, date: &DeadlineDate, now: Time) -> String {
    if !is_valid_deadline_date(date) {
        return String::new();
    }
    let days_diff =
        match get_local_calendar_days_diff_ymd(locale, date.year, date.month, date.day, now) {
            Some(days) if days >= 0 => days,
            _ => return String::new(),
        };
    if days_diff == 0 {
        return "Due today".to_owned();
    }
    if days_diff == 1 {
        return "Due tomorrow".to_owned();
    }
    let mut exploded = locale.local_explode(Time::from_time_t(0));
    exploded.year = date.year;
    exploded.month = date.month;
    exploded.day_of_month = date.day;
    exploded.hour = 12;
    exploded.minute = 0;
    exploded.second = 0;
    exploded.millisecond = 0;
    let Some(local_date) = locale.local_time_from_exploded(&exploded) else {
        return String::new();
    };
    format_future_day_deadline(locale, local_date, days_diff)
}

/// `FormatTimedDeadline()`.
fn format_timed_deadline<L: DeadlineLocale>(locale: &L, time: Time, now: Time) -> String {
    if !is_valid_timestamp(time) || time <= now {
        return String::new();
    }
    let diff = time - now;
    let minute = TimeDelta::from_minutes(1).in_micros();
    if diff < TimeDelta::from_hours(1) {
        // `CeilToMultiple(Minutes(1))`: the difference is positive here.
        let minutes = (diff.in_micros() + minute - 1) / minute;
        return format!("Due in {minutes} min");
    }
    if diff <= TimeDelta::from_hours(12) {
        let hours = diff.in_hours();
        return if hours == 1 {
            "Due in 1 hour".to_owned()
        } else {
            format!("Due in {hours} hours")
        };
    }
    let Some(days_diff) = get_local_calendar_days_diff_time(locale, time, now) else {
        return String::new();
    };
    if days_diff == 0 {
        return format!("Due at {}", locale.format_time_of_day(time));
    }
    if days_diff == 1 {
        return format!("Due tomorrow at {}", locale.format_time_of_day(time));
    }
    format_future_day_deadline(locale, time, days_diff)
}

/// `GetNextDateDeadlineUpdateTime()`.
fn get_next_date_deadline_update_time<L: DeadlineLocale>(
    locale: &L,
    date: &DeadlineDate,
    now: Time,
) -> Option<Time> {
    if !is_valid_deadline_date(date) {
        return None;
    }
    let days_diff = get_local_calendar_days_diff_ymd(locale, date.year, date.month, date.day, now)?;
    if days_diff <= 0 {
        // "Due today" stays unchanged until midnight expiration, which the
        // launchpad service handles.
        return None;
    }
    Some(next_local_midnight(locale, now))
}

/// `GetNextTimedDeadlineUpdateTime()`.
fn get_next_timed_deadline_update_time<L: DeadlineLocale>(
    locale: &L,
    time: Time,
    now: Time,
) -> Option<Time> {
    if !is_valid_timestamp(time) || time <= now {
        return None;
    }
    let diff = time - now;
    let minute = TimeDelta::from_minutes(1);
    if diff <= minute {
        // "Due in 1 min" stays unchanged until expiration.
        return None;
    }
    if diff < TimeDelta::from_hours(1) {
        let rem = TimeDelta::from_micros(diff.in_micros() % minute.in_micros());
        let step = if rem.in_micros() == 0 { minute } else { rem };
        let next = now + step;
        return (next < time).then_some(next);
    }
    if diff <= TimeDelta::from_hours(12) {
        // `FormatTimedDeadline` floors the hours, so step just past the next
        // whole-hour boundary to decrement the displayed hour.
        let rem = TimeDelta::from_micros(diff.in_micros() % TimeDelta::from_hours(1).in_micros());
        let step = rem + TimeDelta::from_micros(1);
        let next = now + step;
        return (next < time).then_some(next);
    }
    let next_midnight = next_local_midnight(locale, now);
    let days_diff = get_local_calendar_days_diff_time(locale, time, now)?;
    let mut next = next_midnight;
    if days_diff <= 1 {
        next = next.min(time - TimeDelta::from_hours(12));
    }
    (next < time).then_some(next)
}

/// `FormatTaskDeadline()`: the label of `deadline` at `now`, or an empty string
/// when it has expired or is invalid.
pub fn format_task_deadline<L: DeadlineLocale>(
    locale: &L,
    deadline: &TaskDeadline,
    now: Time,
) -> String {
    if is_task_deadline_expired(locale, deadline, now) {
        return String::new();
    }
    match deadline {
        TaskDeadline::Date(date) => format_date_deadline(locale, date, now),
        TaskDeadline::Time(time) => format_timed_deadline(locale, *time, now),
    }
}

/// `GetNextDeadlineLabelUpdateTime()`: when the label of `deadline` changes
/// after `now`, or `None` if it does not change before it expires.
pub fn get_next_deadline_label_update_time<L: DeadlineLocale>(
    locale: &L,
    deadline: &TaskDeadline,
    now: Time,
) -> Option<Time> {
    if is_task_deadline_expired(locale, deadline, now) {
        return None;
    }
    match deadline {
        TaskDeadline::Date(date) => get_next_date_deadline_update_time(locale, date, now),
        TaskDeadline::Time(time) => get_next_timed_deadline_update_time(locale, *time, now),
    }
}

/// `PopulateDeadlineLabels()`: sets the label of each active task that has a
/// deadline, and clears the others.
pub fn populate_deadline_labels<L: DeadlineLocale>(
    locale: &L,
    tasks: &mut [LaunchpadTask],
    now: Time,
) {
    for task in tasks {
        match &task.deadline {
            Some(deadline) if task.status == TaskStatus::Active => {
                task.deadline_label = format_task_deadline(locale, deadline, now);
            }
            _ => task.deadline_label.clear(),
        }
    }
}

#[cfg(test)]
mod tests;
