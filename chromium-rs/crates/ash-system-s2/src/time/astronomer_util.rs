// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/time/astronomer_util.{h,cc}`.
//!
//! The C++ uses `base::Time::LocalExplode` and `mktime`, which depend on the
//! system time zone. This port takes the time zone as a [`LocalTimeZone`].
//! Calendar fields are computed here from the proleptic Gregorian calendar.

use std::f64::consts::PI;

use chromium_base::time::{Time, TimeDelta};

const MICROS_PER_SECOND: i64 = 1_000_000;
const MICROS_PER_DAY: i64 = 86_400 * MICROS_PER_SECOND;

/// Errors of [`get_sunrise_sunset`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SunRiseSetError {
    /// The current geolocation has no sunrise or sunset: 24 hours of daylight
    /// or darkness.
    NoSunRiseSet,
    /// Sunrise and sunset are temporarily unavailable, including the default
    /// values of 6 AM and 6 PM local time. The caller should try again later.
    Unavailable,
}

/// Sunrise and sunset of one day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SunRiseSetTime {
    pub sunrise: Time,
    pub sunset: Time,
}

/// The offset of local time from UTC. This replaces the system time zone of
/// `base::Time::LocalExplode`.
pub trait LocalTimeZone {
    /// The amount that local time is ahead of UTC at `time`.
    fn utc_offset(&self, time: Time) -> TimeDelta;
}

/// A time zone whose local time is UTC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UtcTimeZone;

impl LocalTimeZone for UtcTimeZone {
    fn utc_offset(&self, _time: Time) -> TimeDelta {
        TimeDelta::from_micros(0)
    }
}

/// Calendar fields of a time, like `base::Time::Exploded`. Fields are in the
/// time zone that the value was exploded in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Exploded {
    year: i64,
    month: i64,
    day_of_month: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millisecond: i64,
}

fn unix_micros(time: Time) -> i64 {
    (time - Time::UNIX_EPOCH).in_micros()
}

/// Splits microseconds since 1970-01-01 00:00 UTC into calendar fields.
fn explode_unix_micros(micros: i64) -> Exploded {
    let days = micros.div_euclid(MICROS_PER_DAY);
    let rem = micros.rem_euclid(MICROS_PER_DAY);
    let (year, month, day_of_month) = civil_from_days(days);
    let secs = rem / MICROS_PER_SECOND;
    Exploded {
        year,
        month,
        day_of_month,
        hour: secs / 3600,
        minute: (secs / 60) % 60,
        second: secs % 60,
        millisecond: (rem % MICROS_PER_SECOND) / 1000,
    }
}

/// `base::Time::UTCExplode`.
fn utc_explode(time: Time) -> Exploded {
    explode_unix_micros(unix_micros(time))
}

/// `base::Time::LocalExplode`.
fn local_explode(time_zone: &dyn LocalTimeZone, time: Time) -> Exploded {
    utc_explode(time + time_zone.utc_offset(time))
}

/// `base::Time::FromUTCExploded`. Returns `None` if a field is out of range.
fn time_from_utc_exploded(exploded: &Exploded) -> Option<Time> {
    if !(1..=12).contains(&exploded.month) {
        return None;
    }
    if exploded.day_of_month < 1
        || exploded.day_of_month > days_in_month(exploded.year, exploded.month)
    {
        return None;
    }
    if !(0..=23).contains(&exploded.hour)
        || !(0..=59).contains(&exploded.minute)
        || !(0..=60).contains(&exploded.second)
        || !(0..=999).contains(&exploded.millisecond)
    {
        return None;
    }
    let days = days_from_civil(exploded.year, exploded.month, exploded.day_of_month);
    let micros = days
        .checked_mul(MICROS_PER_DAY)?
        .checked_add(exploded.hour * 3600 * MICROS_PER_SECOND)?
        .checked_add(exploded.minute * 60 * MICROS_PER_SECOND)?
        .checked_add(exploded.second * MICROS_PER_SECOND)?
        .checked_add(exploded.millisecond * 1000)?;
    let since_origin = micros.checked_add(Time::UNIX_EPOCH.since_origin().in_micros())?;
    Some(Time::from_origin(TimeDelta::from_micros(since_origin)))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The proleptic Gregorian date of a number of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// The time of day `hours_in_day` on the date of `exploded`, in UTC.
fn get_time(exploded: &Exploded, hours_in_day: f64) -> Result<Time, SunRiseSetError> {
    // We only need minutes level precision.
    let mut exploded = *exploded;
    exploded.hour = hours_in_day.floor() as i64;
    exploded.minute = ((hours_in_day * 60.0) % 60.0) as i64;
    exploded.second = 0;
    exploded.millisecond = 0;
    time_from_utc_exploded(&exploded).ok_or(SunRiseSetError::Unavailable)
}

/// Calculates the sunrise and sunset times of the local day of `time`, at the
/// location given by `latitude` and `longitude` in degrees.
pub fn get_sunrise_sunset(
    time_zone: &dyn LocalTimeZone,
    time: Time,
    latitude: f64,
    longitude: f64,
) -> Result<SunRiseSetTime, SunRiseSetError> {
    // `time` is local time.
    let exploded = local_explode(time_zone, time);
    let day_of_year = days_from_civil(exploded.year, exploded.month, exploded.day_of_month)
        - days_from_civil(exploded.year, 1, 1)
        + 1;

    let to_radians = |degrees: f64| degrees * PI / 180.0;
    let to_degrees = |radians: f64| radians * 180.0 / PI;

    // Zenith for sunrise/sunset calculation (official is 90 degrees 50 minutes).
    let zenith = 90.8333;

    // 2. Convert the longitude to hour value and calculate an approximate time.
    let day_of_year = day_of_year as f64;
    let lng_hour = longitude / 15.0;
    let t_rise = day_of_year + ((6.0 - lng_hour) / 24.0);
    let t_set = day_of_year + ((18.0 - lng_hour) / 24.0);

    // 3. Calculate the Sun's mean anomaly.
    let m_rise = (0.9856 * t_rise) - 3.289;
    let m_set = (0.9856 * t_set) - 3.289;

    // 4. Calculate the Sun's true longitude.
    let l_rise = m_rise
        + (1.916 * to_radians(m_rise).sin())
        + (0.020 * to_radians(2.0 * m_rise).sin())
        + 282.634;
    let l_set = m_set
        + (1.916 * to_radians(m_set).sin())
        + (0.020 * to_radians(2.0 * m_set).sin())
        + 282.634;
    let l_rise = l_rise % 360.0;
    let l_set = l_set % 360.0;

    // 5a. Calculate the Sun's right ascension.
    let ra_rise = to_degrees((0.91764 * to_radians(l_rise).tan()).atan());
    let ra_set = to_degrees((0.91764 * to_radians(l_set).tan()).atan());
    let ra_rise = ra_rise % 360.0;
    let ra_set = ra_set % 360.0;

    // 5b. The right ascension must be in the same quadrant as L.
    let l_quadrant_rise = (l_rise / 90.0).floor() * 90.0;
    let ra_quadrant_rise = (ra_rise / 90.0).floor() * 90.0;
    let ra_rise = ra_rise + (l_quadrant_rise - ra_quadrant_rise);
    let l_quadrant_set = (l_set / 90.0).floor() * 90.0;
    let ra_quadrant_set = (ra_set / 90.0).floor() * 90.0;
    let ra_set = ra_set + (l_quadrant_set - ra_quadrant_set);

    // 5c. Convert the right ascension into hours.
    let ra_rise_hours = ra_rise / 15.0;
    let ra_set_hours = ra_set / 15.0;

    // 6. Calculate the Sun's declination.
    let sin_dec_rise = 0.39782 * to_radians(l_rise).sin();
    let cos_dec_rise = sin_dec_rise.asin().cos();
    let sin_dec_set = 0.39782 * to_radians(l_set).sin();
    let cos_dec_set = sin_dec_set.asin().cos();

    // 7a. Calculate the Sun's local hour angle.
    let cos_h_rise = (to_radians(zenith).cos() - (sin_dec_rise * to_radians(latitude).sin()))
        / (cos_dec_rise * to_radians(latitude).cos());
    let cos_h_set = (to_radians(zenith).cos() - (sin_dec_set * to_radians(latitude).sin()))
        / (cos_dec_set * to_radians(latitude).cos());

    if cos_h_rise > 1.0 {
        return Err(SunRiseSetError::NoSunRiseSet);
    }
    if cos_h_set < -1.0 {
        return Err(SunRiseSetError::NoSunRiseSet);
    }

    // 7b. Finish calculating H and convert it into hours.
    let h_rise_deg = 360.0 - to_degrees(cos_h_rise.acos());
    let h_set_deg = to_degrees(cos_h_set.acos());
    let h_rise_hours = h_rise_deg / 15.0;
    let h_set_hours = h_set_deg / 15.0;

    // 8. Calculate the local mean time of rising and setting.
    let t_local_rise = h_rise_hours + ra_rise_hours - (0.06571 * t_rise) - 6.622;
    let t_local_set = h_set_hours + ra_set_hours - (0.06571 * t_set) - 6.622;

    // 9. Adjust back to UTC.
    let ut_rise = t_local_rise - lng_hour;
    let ut_set = t_local_set - lng_hour;

    // Normalize to 0-24.
    let sunrise_utc_hours = (ut_rise + 24.0) % 24.0;
    let sunset_utc_hours = (ut_set + 24.0) % 24.0;

    let mut result = SunRiseSetTime {
        sunrise: get_time(&exploded, sunrise_utc_hours)?,
        sunset: get_time(&exploded, sunset_utc_hours)?,
    };

    // The sunrise time is computed in UTC above, and it may result in the next
    // day.
    let exploded_sunrise_time = local_explode(time_zone, result.sunrise);
    if exploded_sunrise_time.day_of_month != exploded.day_of_month && time < result.sunrise {
        result.sunrise = result.sunrise - TimeDelta::from_days(1);
    }

    // Sunrise time may be 1 day earlier if the time was normalized to 24 hours.
    if result.sunset < result.sunrise {
        result.sunset = result.sunset + TimeDelta::from_days(1);
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc_time(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Time {
        let exploded = Exploded {
            year,
            month,
            day_of_month: day,
            hour,
            minute,
            second: 0,
            millisecond: 0,
        };
        time_from_utc_exploded(&exploded).expect("valid test date")
    }

    #[test]
    fn civil_dates_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        for days in [-800_000_i64, -1, 1, 59, 60, 11_000, 20_000, 400_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(1900, 2), 28);
    }

    #[test]
    fn time_from_utc_exploded_rejects_invalid_fields() {
        let base = Exploded {
            year: 2026,
            month: 2,
            day_of_month: 28,
            hour: 12,
            minute: 0,
            second: 0,
            millisecond: 0,
        };
        assert!(time_from_utc_exploded(&base).is_some());
        assert!(time_from_utc_exploded(&Exploded {
            day_of_month: 29,
            ..base
        })
        .is_none());
        assert!(time_from_utc_exploded(&Exploded { month: 13, ..base }).is_none());
        assert!(time_from_utc_exploded(&Exploded { hour: 24, ..base }).is_none());
        assert!(time_from_utc_exploded(&Exploded { minute: 60, ..base }).is_none());
    }

    #[test]
    fn polar_night_and_polar_day_have_no_sunrise() {
        let utc = UtcTimeZone;
        // At 80 degrees north the sun does not rise in December.
        assert_eq!(
            get_sunrise_sunset(&utc, utc_time(2026, 12, 21, 12, 0), 80.0, 0.0),
            Err(SunRiseSetError::NoSunRiseSet)
        );
        // At 80 degrees north the sun does not set in June.
        assert_eq!(
            get_sunrise_sunset(&utc, utc_time(2026, 6, 21, 12, 0), 80.0, 0.0),
            Err(SunRiseSetError::NoSunRiseSet)
        );
    }

    #[test]
    fn equator_sunrise_and_sunset_are_about_six_hours_from_noon() {
        let utc = UtcTimeZone;
        let result = get_sunrise_sunset(&utc, utc_time(2026, 3, 20, 12, 0), 0.0, 0.0)
            .expect("the sun rises at the equator");
        let sunrise_minutes = (result.sunrise - utc_time(2026, 3, 20, 0, 0)).in_secs() / 60;
        let sunset_minutes = (result.sunset - utc_time(2026, 3, 20, 0, 0)).in_secs() / 60;
        // Roughly 06:00 and 18:00 UTC, within half an hour.
        assert!(
            (sunrise_minutes - 360).abs() <= 30,
            "sunrise at {sunrise_minutes}"
        );
        assert!(
            (sunset_minutes - 1080).abs() <= 30,
            "sunset at {sunset_minutes}"
        );
    }
}
