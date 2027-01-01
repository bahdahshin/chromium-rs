// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_event_logger.h` and `.cc`.
//!
//! The C++ `base::Time::LocalExplode` has no counterpart in `chromium-base`. The
//! default [`OfflineEventLogger::new`] writes the date in UTC. Use
//! [`OfflineEventLogger::with_local_explode`] to write it in another time zone,
//! for example the local one, with a function that the caller supplies.

use std::collections::VecDeque;
use std::rc::Weak;

use chromium_base::time::Time;
use components_offline_pages_s1::offline_clock::offline_time_now;

/// `kMaxLogCount`: how many records are kept.
pub const MAX_LOG_COUNT: usize = 50;

/// `base::Time::Exploded`: the calendar fields of a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exploded {
    pub year: i64,
    pub month: u32,
    pub day_of_month: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// `OfflineEventLogger::Client`: receives each record as it is logged. The
/// logger does not own it.
pub trait Client {
    fn custom_log(&self, message: &str);
}

/// Keeps the most recent activities of the offline pages, with the time of each.
pub struct OfflineEventLogger {
    /// Recorded offline page activities, newest first.
    activities: VecDeque<String>,
    /// Whether we are currently recording logs or not.
    is_logging: bool,
    /// Not owned.
    client: Option<Weak<dyn Client>>,
    /// Calendar fields of a time, in the zone that the records are written in.
    explode: Box<dyn Fn(Time) -> Exploded>,
}

impl Default for OfflineEventLogger {
    fn default() -> Self {
        Self::new()
    }
}

impl OfflineEventLogger {
    /// `OfflineEventLogger()`. The dates are in UTC.
    pub fn new() -> Self {
        Self::with_local_explode(Box::new(utc_explode))
    }

    /// Like [`OfflineEventLogger::new`], with the dates written by `explode`.
    pub fn with_local_explode(explode: Box<dyn Fn(Time) -> Exploded>) -> Self {
        Self {
            activities: VecDeque::new(),
            is_logging: false,
            client: None,
            explode,
        }
    }

    /// Clears the recorded activities.
    pub fn clear(&mut self) {
        self.activities.clear();
    }

    /// Turns logging on or off.
    pub fn set_is_logging(&mut self, is_logging: bool) {
        self.is_logging = is_logging;
    }

    /// Returns whether we are currently logging.
    pub fn get_is_logging(&self) -> bool {
        self.is_logging
    }

    /// Appends the activity list to `records`, oldest first in the order of the
    /// C++ `GetLogs`, which copies `activities_` from front to back.
    pub fn get_logs(&self, records: &mut Vec<String>) {
        records.extend(self.activities.iter().cloned());
    }

    /// Writes the activity into the cycling log if we are currently logging.
    pub fn record_activity(&mut self, activity: &str) {
        if !self.is_logging || activity.is_empty() {
            return;
        }

        let exploded = (self.explode)(offline_time_now());
        let date_string = format!(
            "{:04} {:02} {:02} {:02}:{:02}:{:02}: ",
            exploded.year,
            exploded.month,
            exploded.day_of_month,
            exploded.hour,
            exploded.minute,
            exploded.second,
        );

        // The client may call back into the logger, so nothing is borrowed here.
        if let Some(client) = self.client.as_ref().and_then(Weak::upgrade) {
            client.custom_log(activity);
        }

        if self.activities.len() == MAX_LOG_COUNT {
            self.activities.pop_back();
        }

        self.activities.push_front(date_string + activity);
    }

    /// Sets the client for custom logging, and turns logging on.
    pub fn set_client(&mut self, client: Weak<dyn Client>) {
        self.set_is_logging(true);
        self.client = Some(client);
    }
}

/// Calendar fields of `time` in UTC. Uses the proleptic Gregorian calendar.
fn utc_explode(time: Time) -> Exploded {
    let seconds = time.to_time_t();
    let days = seconds.div_euclid(86_400);
    let second_of_day = seconds.rem_euclid(86_400);

    // Converts a count of days since 1970-01-01 to a civil date.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);

    Exploded {
        year,
        month: month as u32,
        day_of_month: day as u32,
        hour: (second_of_day / 3600) as u32,
        minute: ((second_of_day / 60) % 60) as u32,
        second: (second_of_day % 60) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const MESSAGE: &str = "Message is ";
    const TIME_LENGTH: usize = 21;

    #[derive(Default)]
    struct EventLoggerTestClient {
        last_log_message: RefCell<String>,
    }

    impl Client for EventLoggerTestClient {
        fn custom_log(&self, message: &str) {
            *self.last_log_message.borrow_mut() = message.to_string();
        }
    }

    #[test]
    fn setting_client_enables_logging() {
        let client: Rc<dyn Client> = Rc::new(EventLoggerTestClient::default());
        let mut logger = OfflineEventLogger::new();
        logger.set_client(Rc::downgrade(&client));
        assert!(logger.get_is_logging());
    }

    #[test]
    fn setting_client_and_log() {
        let client = Rc::new(EventLoggerTestClient::default());
        let as_client: Rc<dyn Client> = Rc::clone(&client) as Rc<dyn Client>;
        let mut logger = OfflineEventLogger::new();
        logger.set_client(Rc::downgrade(&as_client));

        logger.set_is_logging(true);
        for i in 0..=MAX_LOG_COUNT {
            logger.record_activity(&format!("{MESSAGE}{i}"));
        }
        let mut log = Vec::new();
        logger.get_logs(&mut log);

        assert_eq!(MAX_LOG_COUNT, log.len());
        assert_eq!(
            client.last_log_message.borrow().as_str(),
            &log[0][TIME_LENGTH..]
        );
        assert_eq!(
            format!("{MESSAGE}{MAX_LOG_COUNT}"),
            *client.last_log_message.borrow()
        );
    }

    #[test]
    fn records_are_dropped_when_not_logging_or_empty() {
        let mut logger = OfflineEventLogger::new();
        logger.record_activity("not logged");
        let mut log = Vec::new();
        logger.get_logs(&mut log);
        assert!(log.is_empty());

        logger.set_is_logging(true);
        logger.record_activity("");
        logger.get_logs(&mut log);
        assert!(log.is_empty());
    }

    #[test]
    fn clear_removes_the_records() {
        let mut logger = OfflineEventLogger::new();
        logger.set_is_logging(true);
        logger.record_activity("one");
        logger.clear();
        let mut log = Vec::new();
        logger.get_logs(&mut log);
        assert!(log.is_empty());
    }

    #[test]
    fn utc_date_has_the_format_of_the_c_code() {
        let mut logger = OfflineEventLogger::with_local_explode(Box::new(|_| Exploded {
            year: 2024,
            month: 2,
            day_of_month: 29,
            hour: 3,
            minute: 4,
            second: 5,
        }));
        logger.set_is_logging(true);
        logger.record_activity("x");
        let mut log = Vec::new();
        logger.get_logs(&mut log);
        assert_eq!("2024 02 29 03:04:05: x", log[0]);
    }

    #[test]
    fn utc_explode_of_known_times() {
        assert_eq!(
            Exploded {
                year: 1970,
                month: 1,
                day_of_month: 1,
                hour: 0,
                minute: 0,
                second: 0,
            },
            utc_explode(Time::from_time_t(0))
        );
        assert_eq!(
            Exploded {
                year: 2000,
                month: 2,
                day_of_month: 29,
                hour: 23,
                minute: 59,
                second: 58,
            },
            utc_explode(Time::from_time_t(951_868_798))
        );
    }
}
