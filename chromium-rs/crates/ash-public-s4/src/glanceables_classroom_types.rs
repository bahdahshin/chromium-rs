// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Lightweight Google Classroom types for the glanceables, from
//! `ash/glanceables/classroom/glanceables_classroom_types.h` and `.cc`.

use std::fmt;

use chromium_base::time::Time;
use url_s2::gurl::GURL;

/// Lightweight course definition. Created from `google_apis::classroom::Course`.
/// API definition: <https://developers.google.com/classroom/reference/rest/v1/courses>.
#[derive(Debug, PartialEq, Eq)]
pub struct GlanceablesClassroomCourse {
    /// Identifier for this course assigned by Classroom.
    pub id: String,
    /// Name of the course. For example, "10th Grade Biology".
    pub name: String,
}

impl GlanceablesClassroomCourse {
    pub fn new(id: &str, name: &str) -> Self {
        GlanceablesClassroomCourse {
            id: id.to_string(),
            name: name.to_string(),
        }
    }
}

/// Intended for debugging. `to_string` comes from the `Display` impl.
impl fmt::Display for GlanceablesClassroomCourse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "id: {}, name: {}", self.id, self.name)
    }
}

/// Student submissions state aggregated from a list of student submissions,
/// usually associated with a course work item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlanceablesClassroomAggregatedSubmissionsState {
    /// The total number of students that have this assigned to them.
    pub total_count: i32,
    /// The number of this assignment that has been turned in by students.
    pub number_turned_in: i32,
    /// The number of this assignment that has already been graded.
    pub number_graded: i32,
}

impl GlanceablesClassroomAggregatedSubmissionsState {
    pub fn new(total_count: i32, number_turned_in: i32, number_graded: i32) -> Self {
        GlanceablesClassroomAggregatedSubmissionsState {
            total_count,
            number_turned_in,
            number_graded,
        }
    }

    pub fn reset(&mut self) {
        *self = GlanceablesClassroomAggregatedSubmissionsState::default();
    }
}

/// A single classroom assignment. This data is aggregated from all student
/// submissions for this assignment.
#[derive(Debug, PartialEq)]
pub struct GlanceablesClassroomAssignment {
    /// Title of the course this assignment belongs to.
    pub course_title: String,
    /// Title of the course work item this assignment belongs to.
    pub course_work_title: String,
    /// Absolute link for redirects to Classroom web UI.
    pub link: GURL,
    /// Due date and time in UTC of this course work item.
    pub due: Option<Time>,
    /// The timestamp of the last course work item update.
    pub last_update: Time,
    /// Stats about overall student submissions state of the assignment.
    pub submissions_state: Option<GlanceablesClassroomAggregatedSubmissionsState>,
}

impl GlanceablesClassroomAssignment {
    pub fn new(
        course_title: &str,
        course_work_title: &str,
        link: GURL,
        due: Option<Time>,
        last_update: Time,
        submissions_state: Option<GlanceablesClassroomAggregatedSubmissionsState>,
    ) -> Self {
        GlanceablesClassroomAssignment {
            course_title: course_title.to_string(),
            course_work_title: course_work_title.to_string(),
            link,
            due,
            last_update,
            submissions_state,
        }
    }
}

/// Intended for debugging. `to_string` comes from the `Display` impl.
impl fmt::Display for GlanceablesClassroomAssignment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Course Title: {}, Course Work Title: {}, Link: {}",
            self.course_title, self.course_work_title, self.link
        )?;
        if let Some(due) = self.due {
            write!(f, ", Due: {}", time_format_http(due))?;
        }
        write!(f, ", Last Update: {}", time_format_http(self.last_update))?;
        if let Some(state) = &self.submissions_state {
            write!(
                f,
                ", total_submission_count: {}, number turned in: {}, number graded:{}",
                state.total_count, state.number_turned_in, state.number_graded
            )?;
        }
        Ok(())
    }
}

/// `base::TimeFormatHTTP`: the RFC 7231 date, such as
/// `Sun, 06 May 1994 08:49:37 GMT`, in UTC. The day and month names are the
/// English ones, which the RFC fixes.
fn time_format_http(time: Time) -> String {
    const DAY_NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTH_NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const MICROS_PER_SECOND: i64 = 1_000_000;
    const SECONDS_PER_DAY: i64 = 86_400;

    let unix_micros = (time - Time::UNIX_EPOCH).in_micros();
    let unix_secs = unix_micros.div_euclid(MICROS_PER_SECOND);
    let days = unix_secs.div_euclid(SECONDS_PER_DAY);
    let secs_of_day = unix_secs.rem_euclid(SECONDS_PER_DAY);
    // 1970-01-01 was a Thursday.
    let day_name = DAY_NAMES[usize::try_from((days + 4).rem_euclid(7)).unwrap_or(0)];
    let (year, month, day) = civil_from_days(days);
    let month_name = MONTH_NAMES[usize::try_from(month - 1).unwrap_or(0)];
    format!(
        "{day_name}, {day:02} {month_name} {year:04} {:02}:{:02}:{:02} GMT",
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
    )
}

/// The proleptic Gregorian date of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// `TimeDelta` of the given whole seconds, for the tests.
#[cfg(test)]
fn secs(n: i64) -> chromium_base::time::TimeDelta {
    chromium_base::time::TimeDelta::from_secs(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn course_to_string() {
        let course = GlanceablesClassroomCourse::new("123", "10th Grade Biology");
        assert_eq!(course.to_string(), "id: 123, name: 10th Grade Biology");
    }

    #[test]
    fn aggregated_state_reset() {
        let mut state = GlanceablesClassroomAggregatedSubmissionsState::new(3, 2, 1);
        state.reset();
        assert_eq!(
            state,
            GlanceablesClassroomAggregatedSubmissionsState::default()
        );
    }

    #[test]
    fn http_date_format() {
        // The Unix epoch is a Thursday.
        assert_eq!(
            time_format_http(Time::UNIX_EPOCH),
            "Thu, 01 Jan 1970 00:00:00 GMT"
        );
        // 1994-11-06 08:49:37 UTC is a Sunday, the RFC 7231 example.
        let time = Time::UNIX_EPOCH + secs(784_111_777);
        assert_eq!(time_format_http(time), "Sun, 06 Nov 1994 08:49:37 GMT");
        // 2000-02-29 23:59:59 UTC, a leap day.
        let time = Time::UNIX_EPOCH + secs(951_868_799);
        assert_eq!(time_format_http(time), "Tue, 29 Feb 2000 23:59:59 GMT");
    }

    #[test]
    fn assignment_to_string_with_due_and_submissions() {
        let link = url_parse_s1::gurl("https://classroom.google.com/c/1");
        let assignment = GlanceablesClassroomAssignment::new(
            "Biology",
            "Homework 1",
            link,
            Some(Time::UNIX_EPOCH + secs(784_111_777)),
            Time::UNIX_EPOCH,
            Some(GlanceablesClassroomAggregatedSubmissionsState::new(
                30, 20, 10,
            )),
        );
        assert_eq!(
            assignment.to_string(),
            "Course Title: Biology, Course Work Title: Homework 1, \
             Link: https://classroom.google.com/c/1, Due: Sun, 06 Nov 1994 08:49:37 GMT, \
             Last Update: Thu, 01 Jan 1970 00:00:00 GMT, total_submission_count: 30, \
             number turned in: 20, number graded:10"
        );
    }

    #[test]
    fn assignment_to_string_without_optional_fields() {
        let link = url_parse_s1::gurl("https://classroom.google.com/c/2");
        let assignment = GlanceablesClassroomAssignment::new(
            "Art",
            "Sketch",
            link,
            None,
            Time::UNIX_EPOCH,
            None,
        );
        assert_eq!(
            assignment.to_string(),
            "Course Title: Art, Course Work Title: Sketch, \
             Link: https://classroom.google.com/c/2, Last Update: Thu, 01 Jan 1970 00:00:00 GMT"
        );
    }
}
