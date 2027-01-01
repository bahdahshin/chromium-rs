// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/launchpad/launchpad_task.{h,cc}`.
//!
//! The local time zone is a parameter: [`LocalTimeZone`]. `base::Time`
//! `LocalExplode`, `FromLocalExploded` and `LocalMidnight` are its methods.
//! [`UtcLocalTime`] is the zone that this crate ships, and it is UTC.

use chromeos_ash_s12::time_utils::{explode_utc, from_utc_exploded, Exploded};
use chromium_base::strings::is_string_utf8;
use chromium_base::time::{Time, TimeDelta};
use url_s2::gurl::GURL;

/// The local time zone of `base::Time::LocalExplode`, `FromLocalExploded` and
/// `LocalMidnight`.
pub trait LocalTimeZone {
    /// `Time::LocalExplode()`: the calendar fields of `time` in local time.
    fn local_explode(&self, time: Time) -> Exploded;

    /// `Time::FromLocalExploded()`. `None` if the fields are not a valid time.
    fn local_time_from_exploded(&self, exploded: &Exploded) -> Option<Time>;

    /// `Time::LocalMidnight()`: midnight at the start of the local day of `time`.
    /// Returns `time` unchanged if that midnight cannot be computed.
    fn local_midnight(&self, time: Time) -> Time {
        let mut midnight = self.local_explode(time);
        midnight.hour = 0;
        midnight.minute = 0;
        midnight.second = 0;
        midnight.millisecond = 0;
        self.local_time_from_exploded(&midnight).unwrap_or(time)
    }
}

/// A local time zone that is UTC. This crate has no access to the system
/// time zone.
#[derive(Clone, Copy, Debug, Default)]
pub struct UtcLocalTime;

impl LocalTimeZone for UtcLocalTime {
    fn local_explode(&self, time: Time) -> Exploded {
        explode_utc(time)
    }

    fn local_time_from_exploded(&self, exploded: &Exploded) -> Option<Time> {
        from_utc_exploded(exploded)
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

/// Gmail reference from which a [`LaunchpadTask`] was generated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GmailReference {
    pub url: GURL,
    pub subject: String,
}

/// Chrome history entry reference from which a [`LaunchpadTask`] was generated.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChromeHistoryEntry {
    pub url: GURL,
    pub title: String,
    pub visit_timestamp: Time,
}

/// Source reference from which a [`LaunchpadTask`] was generated.
#[derive(Clone, Debug, PartialEq)]
pub enum SourceReference {
    Gmail(GmailReference),
    ChromeHistoryEntry(ChromeHistoryEntry),
}

/// Next-step browser action opened directly by the user.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HumanAction {
    pub target_url: GURL,
}

/// Next-step browser action that opens cited source references together (e.g.,
/// in a tab group).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewReferencesAction {
    pub references: Vec<SourceReference>,
}

/// Next-step agentic browser action.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrowserTaskAction {
    pub target_url: GURL,
    pub action_prompt: String,
}

/// Actionable next step associated with a [`LaunchpadTask`].
#[derive(Clone, Debug, PartialEq)]
pub struct LaunchpadAction {
    /// Concise user-facing CTA button label; may be empty (UI falls back to a
    /// default label).
    pub label: String,
    pub payload: ActionPayload,
}

/// `LaunchpadAction::Payload`.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionPayload {
    HumanAction(HumanAction),
    ViewReferencesAction(ViewReferencesAction),
    BrowserTaskAction(BrowserTaskAction),
}

/// Timezone-independent calendar date (YYYY-MM-DD) for a task deadline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeadlineDate {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// Returns true if `date` is a valid proleptic Gregorian calendar date in
/// 0001-01-01..9999-12-31.
pub fn is_valid_deadline_date(date: &DeadlineDate) -> bool {
    if date.year < 1 || date.year > 9999 || date.month < 1 || date.month > 12 || date.day < 1 {
        return false;
    }
    const DAYS_IN_MONTH: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let Some(&days) = usize::try_from(date.month - 1)
        .ok()
        .and_then(|index| DAYS_IN_MONTH.get(index))
    else {
        return false;
    };
    let mut max_day = days;
    if date.month == 2 && ((date.year % 4 == 0 && date.year % 100 != 0) || date.year % 400 == 0) {
        max_day = 29;
    }
    date.day <= max_day
}

/// Returns true if `time` is a valid non-null, non-max timestamp after the
/// Windows epoch.
pub fn is_valid_timestamp(time: Time) -> bool {
    time > Time::default() && time != Time::MAX
}

/// Deadline after which a [`LaunchpadTask`] is past due or no longer relevant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaskDeadline {
    Date(DeadlineDate),
    Time(Time),
}

/// Returns true if `deadline` has expired as of `now` (in the local time zone
/// for [`TaskDeadline::Date`], or a UTC comparison for [`TaskDeadline::Time`]).
/// Returns false for invalid deadlines.
pub fn is_task_deadline_expired(
    tz: &dyn LocalTimeZone,
    deadline: &TaskDeadline,
    now: Time,
) -> bool {
    match deadline {
        TaskDeadline::Date(date) => {
            if !is_valid_deadline_date(date) {
                return false;
            }
            let local_today = tz.local_explode(now);
            if !has_valid_values(&local_today) {
                return false;
            }
            (date.year, date.month, date.day)
                < (
                    local_today.year,
                    local_today.month,
                    local_today.day_of_month,
                )
        }
        TaskDeadline::Time(time) => {
            if !is_valid_timestamp(*time) {
                return false;
            }
            *time <= now
        }
    }
}

/// Returns the next `Time` at which `deadline` expires after `now`, or `None`
/// if already expired or invalid.
pub fn get_task_expiration_time(
    tz: &dyn LocalTimeZone,
    deadline: &TaskDeadline,
    now: Time,
) -> Option<Time> {
    if is_task_deadline_expired(tz, deadline, now) {
        return None;
    }
    match deadline {
        TaskDeadline::Date(date) => {
            if !is_valid_deadline_date(date) {
                return None;
            }
            // Anchor at local noon before advancing 1 day and taking the local
            // midnight, so 23- and 25-hour days still land on the next calendar
            // day's midnight.
            let target_noon = tz.local_time_from_exploded(&Exploded {
                year: date.year,
                month: date.month,
                day_of_week: 0,
                day_of_month: date.day,
                hour: 12,
                minute: 0,
                second: 0,
                millisecond: 0,
            })?;
            let next_midnight = tz.local_midnight(target_noon + TimeDelta::from_days(1));
            is_valid_timestamp(next_midnight).then_some(next_midnight)
        }
        TaskDeadline::Time(time) => {
            if !is_valid_timestamp(*time) || *time <= now {
                return None;
            }
            Some(*time)
        }
    }
}

/// UI surface where a Launchpad task can be displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskSurface {
    /// Unrecognized surface restriction from the server; excluded when
    /// filtering for any known surface.
    Unknown = 0,
    Ntp = 1,
    ContextHub = 2,
}

impl TaskSurface {
    /// `kMaxValue`.
    pub const MAX_VALUE: TaskSurface = TaskSurface::ContextHub;
}

/// Status of a [`LaunchpadTask`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TaskStatus {
    #[default]
    Active,
    Completed,
    Dismissed,
}

impl TaskStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: TaskStatus = TaskStatus::Dismissed;
}

/// Source references and actions of a task, and its deadline. See the fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchpadTask {
    /// Unique identifier for the task, formatted as a UUID string assigned
    /// server-side.
    pub id: String,
    pub title: String,
    pub description: String,
    /// Status of the task.
    pub status: TaskStatus,
    /// Importance score from 0.0 to 1.0.
    pub importance_score: f32,
    /// Source references from which the task was generated.
    pub source_references: Vec<SourceReference>,
    /// Structured next-step actions for completing or continuing this task.
    pub actions: Vec<LaunchpadAction>,
    /// Optional deadline after which this task is past due or no longer
    /// relevant.
    pub deadline: Option<TaskDeadline>,
    /// UI surfaces where this task should be displayed. Empty when unset, which
    /// makes the task visible on all surfaces.
    pub target_surfaces: Vec<TaskSurface>,
    /// Localized deadline label populated by the UI layer before serving to
    /// WebUI, or empty when unset or expired.
    pub deadline_label: String,
}

/// Generation state and status metadata tracked by `LaunchpadService`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TasksGenerationMetadata {
    pub is_generating: bool,
    /// Server-reported timestamp of when the returned tasks were last freshly
    /// generated, or `None` if unavailable.
    pub last_generation_time: Option<Time>,
    pub has_error: bool,
}

/// Removes active tasks whose deadline has expired as of `now` from `tasks`.
pub fn filter_expired_tasks(tz: &dyn LocalTimeZone, tasks: &mut Vec<LaunchpadTask>, now: Time) {
    tasks.retain(|task| {
        !(task.status == TaskStatus::Active
            && task
                .deadline
                .as_ref()
                .is_some_and(|deadline| is_task_deadline_expired(tz, deadline, now)))
    });
}

/// Removes tasks that do not target `surface` from `tasks`. Tasks with an empty
/// `target_surfaces` list are retained on all surfaces.
///
/// # Panics
///
/// Panics if `surface` is [`TaskSurface::Unknown`] (`CHECK`).
pub fn filter_tasks_for_surface(tasks: &mut Vec<LaunchpadTask>, surface: TaskSurface) {
    assert!(surface != TaskSurface::Unknown);
    tasks.retain(|task| task.target_surfaces.is_empty() || task.target_surfaces.contains(&surface));
}

/// Returns the earliest timestamp strictly after `now` computed by `get_time`
/// across active `tasks` that have a deadline, or `None` if none.
pub fn get_earliest_active_deadline_time(
    tasks: &[LaunchpadTask],
    get_time: &dyn Fn(&TaskDeadline, Time) -> Option<Time>,
    now: Time,
) -> Option<Time> {
    let mut earliest: Option<Time> = None;
    for task in tasks {
        if task.status != TaskStatus::Active {
            continue;
        }
        let Some(deadline) = task.deadline.as_ref() else {
            continue;
        };
        let Some(candidate) = get_time(deadline, now) else {
            continue;
        };
        if candidate <= now {
            continue;
        }
        if earliest.is_none_or(|current| candidate < current) {
            earliest = Some(candidate);
        }
    }
    earliest
}

/// Maximum UTF-8 byte length accepted for a Launchpad task ID over IPC.
pub const MAX_TASK_ID_LENGTH: usize = 256;

/// Returns true if `task_id` is non-empty, valid UTF-8, and within
/// [`MAX_TASK_ID_LENGTH`].
pub fn is_valid_task_id(task_id: &[u8]) -> bool {
    !task_id.is_empty() && task_id.len() <= MAX_TASK_ID_LENGTH && is_string_utf8(task_id)
}

/// User feedback on a [`LaunchpadTask`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskFeedback {
    pub task_id: String,
    pub liked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `America/New_York` with the US daylight rules of 2026: daylight time
    /// from the second Sunday of March to the first Sunday of November.
    #[derive(Debug)]
    struct NewYork;

    const HOUR: i64 = 3600;

    /// Day of the week of a day count since 1970-01-01 (0 is Sunday).
    fn weekday(days: i64) -> i64 {
        (days + 4).rem_euclid(7)
    }

    /// The UTC instant of 2 a.m. local standard time on the `nth` Sunday of
    /// `month` in `year`, with `nth` from 1.
    fn second_sunday_utc(year: i32, month: i32, nth: i64, local_offset_hours: i64) -> i64 {
        let first = UtcLocalTime.local_time_from_exploded(&Exploded {
            year,
            month,
            day_of_week: 0,
            day_of_month: 1,
            hour: 0,
            minute: 0,
            second: 0,
            millisecond: 0,
        });
        let first_day = first.map_or(0, |t| t.to_time_t().div_euclid(86_400));
        let first_sunday = first_day + (7 - weekday(first_day)).rem_euclid(7);
        (first_sunday + 7 * (nth - 1)) * 86_400 + 2 * HOUR - local_offset_hours * HOUR
    }

    /// Whether the UTC `seconds` since the Unix epoch are in daylight time.
    fn is_daylight(year: i32, seconds: i64) -> bool {
        let start = second_sunday_utc(year, 3, 2, -5);
        let end = second_sunday_utc(year, 11, 1, -4);
        seconds >= start && seconds < end
    }

    impl LocalTimeZone for NewYork {
        fn local_explode(&self, time: Time) -> Exploded {
            let seconds = time.to_time_t();
            let year = explode_utc(time).year;
            let offset = if is_daylight(year, seconds) { -4 } else { -5 };
            explode_utc(Time::from_time_t(seconds + offset * HOUR))
        }

        fn local_time_from_exploded(&self, exploded: &Exploded) -> Option<Time> {
            let local = from_utc_exploded(exploded)?.to_time_t();
            let offset = if is_daylight(exploded.year, local + 4 * HOUR) {
                -4
            } else {
                -5
            };
            Some(Time::from_time_t(local - offset * HOUR))
        }
    }

    fn time_at(tz: &dyn LocalTimeZone, year: i32, month: i32, day: i32, hour: i32) -> Time {
        match tz.local_time_from_exploded(&Exploded {
            year,
            month,
            day_of_week: 0,
            day_of_month: day,
            hour,
            minute: 0,
            second: 0,
            millisecond: 0,
        }) {
            Some(time) => time,
            None => panic!("no such local time"),
        }
    }

    fn unix(seconds: i64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs(seconds)
    }

    #[test]
    fn is_valid_deadline_date_boundaries() {
        let date = |year, month, day| DeadlineDate { year, month, day };
        assert!(is_valid_deadline_date(&date(2024, 2, 29)));
        assert!(is_valid_deadline_date(&date(2000, 2, 29)));
        assert!(is_valid_deadline_date(&date(1, 1, 1)));
        assert!(is_valid_deadline_date(&date(9999, 12, 31)));
        assert!(!is_valid_deadline_date(&date(1900, 2, 29)));
        assert!(!is_valid_deadline_date(&date(2025, 2, 29)));
        assert!(!is_valid_deadline_date(&date(2026, 0, 1)));
        assert!(!is_valid_deadline_date(&date(2026, 13, 1)));
        assert!(!is_valid_deadline_date(&date(2026, 1, 0)));
        assert!(!is_valid_deadline_date(&date(2026, 4, 31)));
        assert!(!is_valid_deadline_date(&date(-1, 1, 1)));
        assert!(!is_valid_deadline_date(&date(0, 1, 1)));
        assert!(!is_valid_deadline_date(&date(10000, 1, 1)));
        assert!(!is_valid_deadline_date(&date(2026, 1, i32::MAX)));
    }

    #[test]
    fn is_valid_timestamp_boundaries() {
        assert!(is_valid_timestamp(Time::from_origin(
            TimeDelta::from_micros(1)
        )));
        assert!(is_valid_timestamp(unix(1_800_000_000)));
        assert!(!is_valid_timestamp(Time::default()));
        assert!(!is_valid_timestamp(Time::from_origin(
            TimeDelta::from_micros(-1)
        )));
        assert!(!is_valid_timestamp(Time::from_origin(TimeDelta::MIN)));
        assert!(!is_valid_timestamp(Time::MAX));
    }

    #[test]
    fn is_valid_task_id_boundaries() {
        assert!(is_valid_task_id(b"task-1"));
        assert!(is_valid_task_id("x".repeat(MAX_TASK_ID_LENGTH).as_bytes()));
        assert!(is_valid_task_id("t\u{e1}sk".as_bytes()));
        assert!(!is_valid_task_id(b""));
        assert!(!is_valid_task_id(
            "x".repeat(MAX_TASK_ID_LENGTH + 1).as_bytes()
        ));
        assert!(!is_valid_task_id(b"\xff\xfe"));
    }

    #[test]
    fn is_task_deadline_expired_boundaries() {
        let tz = UtcLocalTime;
        let now = unix(1_800_000_000);
        assert!(is_task_deadline_expired(&tz, &TaskDeadline::Time(now), now));
        assert!(is_task_deadline_expired(
            &tz,
            &TaskDeadline::Time(now - TimeDelta::from_micros(1)),
            now
        ));
        assert!(!is_task_deadline_expired(
            &tz,
            &TaskDeadline::Time(now + TimeDelta::from_micros(1)),
            now
        ));
        // Invalid deadlines are never reported as expired.
        assert!(!is_task_deadline_expired(
            &tz,
            &TaskDeadline::Time(Time::default()),
            now
        ));
        assert!(!is_task_deadline_expired(
            &tz,
            &TaskDeadline::Date(DeadlineDate {
                year: 2025,
                month: 2,
                day: 29
            }),
            now
        ));
        let local_now = tz.local_explode(now);
        assert!(has_valid_values(&local_now));
        assert!(!is_task_deadline_expired(
            &tz,
            &TaskDeadline::Date(DeadlineDate {
                year: local_now.year,
                month: local_now.month,
                day: local_now.day_of_month,
            }),
            now
        ));
        assert!(is_task_deadline_expired(
            &tz,
            &TaskDeadline::Date(DeadlineDate {
                year: 2020,
                month: 1,
                day: 1
            }),
            now
        ));
    }

    #[test]
    fn get_task_expiration_time_test() {
        let tz = UtcLocalTime;
        let now = time_at(&tz, 2026, 6, 15, 10);
        let next_midnight = tz.local_midnight(now) + TimeDelta::from_days(1);
        let date = |year, month, day| TaskDeadline::Date(DeadlineDate { year, month, day });
        assert_eq!(
            None,
            get_task_expiration_time(&tz, &TaskDeadline::Time(now), now)
        );
        assert_eq!(None, get_task_expiration_time(&tz, &date(2026, 6, 14), now));
        assert_eq!(None, get_task_expiration_time(&tz, &date(2026, 2, 30), now));
        assert_eq!(
            Some(next_midnight),
            get_task_expiration_time(&tz, &date(2026, 6, 15), now)
        );
        assert_eq!(
            Some(next_midnight + TimeDelta::from_days(1)),
            get_task_expiration_time(&tz, &date(2026, 6, 16), now)
        );
        let soon = now + TimeDelta::from_secs(30);
        assert_eq!(
            Some(soon),
            get_task_expiration_time(&tz, &TaskDeadline::Time(soon), now)
        );
        let later = now + TimeDelta::from_hours(8);
        assert_eq!(
            Some(later),
            get_task_expiration_time(&tz, &TaskDeadline::Time(later), now)
        );
    }

    #[test]
    fn get_task_expiration_time_across_dst_transitions_test() {
        let tz = NewYork;
        // Spring forward on 2026-03-08 (23-hour local day): expires at
        // 2026-03-09 00:00 EDT.
        let spring_now = time_at(&tz, 2026, 3, 8, 12);
        let spring_expected_midnight = time_at(&tz, 2026, 3, 9, 0);
        assert_eq!(
            Some(spring_expected_midnight),
            get_task_expiration_time(
                &tz,
                &TaskDeadline::Date(DeadlineDate {
                    year: 2026,
                    month: 3,
                    day: 8
                }),
                spring_now
            )
        );
        // Fall back on 2026-11-01 (25-hour local day): expires at 2026-11-02
        // 00:00 EST, not 2026-11-01 23:00 EDT.
        let fall_now = time_at(&tz, 2026, 11, 1, 12);
        let fall_expected_midnight = time_at(&tz, 2026, 11, 2, 0);
        assert_eq!(
            Some(fall_expected_midnight),
            get_task_expiration_time(
                &tz,
                &TaskDeadline::Date(DeadlineDate {
                    year: 2026,
                    month: 11,
                    day: 1
                }),
                fall_now
            )
        );
    }

    #[test]
    fn new_york_local_explode_at_dst_transitions() {
        // Spring forward: 2026-03-08 07:00 UTC is 03:00 EDT. 06:30 UTC is still
        // 01:30 EST.
        let spring_before = NewYork.local_explode(unix(time_utc(2026, 3, 8, 6, 30)));
        assert_eq!((spring_before.day_of_month, spring_before.hour), (8, 1));
        let spring_after = NewYork.local_explode(unix(time_utc(2026, 3, 8, 7, 30)));
        assert_eq!((spring_after.day_of_month, spring_after.hour), (8, 3));
        // Fall back: 2026-11-01 06:00 UTC is 01:00 EST. 05:30 UTC is still
        // 01:30 EDT.
        let fall_before = NewYork.local_explode(unix(time_utc(2026, 11, 1, 5, 30)));
        assert_eq!((fall_before.day_of_month, fall_before.hour), (1, 1));
        assert_eq!(fall_before.minute, 30);
        let fall_after = NewYork.local_explode(unix(time_utc(2026, 11, 1, 6, 30)));
        assert_eq!((fall_after.day_of_month, fall_after.hour), (1, 1));
        assert_eq!(fall_after.minute, 30);
    }

    fn time_utc(year: i32, month: i32, day: i32, hour: i64, minute: i64) -> i64 {
        let day_start = UtcLocalTime
            .local_time_from_exploded(&Exploded {
                year,
                month,
                day_of_week: 0,
                day_of_month: day,
                hour: 0,
                minute: 0,
                second: 0,
                millisecond: 0,
            })
            .map_or(0, |t| t.to_time_t());
        day_start + hour * HOUR + minute * 60
    }

    fn task_with_deadline(
        id: &str,
        status: TaskStatus,
        deadline: Option<TaskDeadline>,
    ) -> LaunchpadTask {
        LaunchpadTask {
            id: id.to_string(),
            status,
            deadline,
            ..Default::default()
        }
    }

    #[test]
    fn get_earliest_active_deadline_time_test() {
        let tz = UtcLocalTime;
        let now = time_at(&tz, 2026, 6, 15, 10);
        let get_time =
            |deadline: &TaskDeadline, now: Time| get_task_expiration_time(&tz, deadline, now);
        assert_eq!(None, get_earliest_active_deadline_time(&[], &get_time, now));

        let minutes = |m: i64| Some(TaskDeadline::Time(now + TimeDelta::from_minutes(m)));
        let tasks = vec![
            task_with_deadline("completed", TaskStatus::Completed, minutes(1)),
            task_with_deadline("dismissed", TaskStatus::Dismissed, minutes(2)),
            task_with_deadline("no_deadline", TaskStatus::Active, None),
            task_with_deadline("expired", TaskStatus::Active, Some(TaskDeadline::Time(now))),
            task_with_deadline("later", TaskStatus::Active, minutes(10)),
            task_with_deadline("earlier", TaskStatus::Active, minutes(5)),
        ];
        assert_eq!(
            Some(now + TimeDelta::from_minutes(5)),
            get_earliest_active_deadline_time(&tasks, &get_time, now)
        );
        // Verify None and <= now `get_time` return values are ignored.
        assert_eq!(
            None,
            get_earliest_active_deadline_time(&tasks, &|_, _| Some(now), now)
        );
        assert_eq!(
            None,
            get_earliest_active_deadline_time(&tasks, &|_, _| None, now)
        );
    }

    #[test]
    fn filter_expired_tasks_keeps_only_unexpired_or_inactive() {
        let tz = UtcLocalTime;
        let now = unix(1_800_000_000);
        let mut tasks = vec![
            task_with_deadline("expired", TaskStatus::Active, Some(TaskDeadline::Time(now))),
            task_with_deadline(
                "expired_done",
                TaskStatus::Completed,
                Some(TaskDeadline::Time(now)),
            ),
            task_with_deadline(
                "future",
                TaskStatus::Active,
                Some(TaskDeadline::Time(now + TimeDelta::from_secs(1))),
            ),
            task_with_deadline("none", TaskStatus::Active, None),
        ];
        filter_expired_tasks(&tz, &mut tasks, now);
        let ids: Vec<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
        assert_eq!(ids, ["expired_done", "future", "none"]);
    }

    #[test]
    fn filter_tasks_for_surface_test() {
        let make_task = |id: &str, target_surfaces: Vec<TaskSurface>| LaunchpadTask {
            id: id.to_string(),
            target_surfaces,
            ..Default::default()
        };
        let all_tasks = vec![
            make_task("unset", vec![]),
            make_task("ntp_only", vec![TaskSurface::Ntp]),
            make_task("context_hub_only", vec![TaskSurface::ContextHub]),
            make_task("both", vec![TaskSurface::Ntp, TaskSurface::ContextHub]),
            make_task("unknown_only", vec![TaskSurface::Unknown]),
        ];
        {
            let mut tasks = all_tasks.clone();
            super::filter_tasks_for_surface(&mut tasks, TaskSurface::Ntp);
            assert_eq!(3, tasks.len());
            assert_eq!("unset", tasks[0].id);
            assert_eq!("ntp_only", tasks[1].id);
            assert_eq!("both", tasks[2].id);
        }
        {
            let mut tasks = all_tasks.clone();
            super::filter_tasks_for_surface(&mut tasks, TaskSurface::ContextHub);
            assert_eq!(3, tasks.len());
            assert_eq!("unset", tasks[0].id);
            assert_eq!("context_hub_only", tasks[1].id);
            assert_eq!("both", tasks[2].id);
        }
    }

    #[test]
    #[should_panic]
    fn filter_tasks_for_surface_unknown_surface_check_death() {
        let mut tasks = Vec::new();
        super::filter_tasks_for_surface(&mut tasks, TaskSurface::Unknown);
    }
}
