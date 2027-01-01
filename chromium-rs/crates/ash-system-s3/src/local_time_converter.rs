// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/time/local_time_converter.{h,cc}`.
//!
//! The converter exists so that tests can simulate a local time conversion
//! that fails for a valid `base::Time`. The calls of `base::Time` are the
//! methods of [`LocalTimeConverter`], and [`DefaultLocalTimeConverter`] calls
//! them with the UTC time zone, as explained in the crate documentation.

use chromium_base::time::Time;
use google_apis_common_s1::time_util::{explode, from_exploded, Exploded, UtcLocalTimeZone};

/// Calls the local time operations of `base::Time`.
pub trait LocalTimeConverter {
    /// `base::Time::FromLocalExploded`. Returns false on failure. The time is
    /// only set on success.
    fn time_from_local_exploded(&self, exploded: &Exploded, time: &mut Time) -> bool;

    /// `base::Time::LocalExplode`. On failure, the fields are invalid.
    fn local_explode(&self, time: Time, exploded: &mut Exploded);
}

/// Calls the default implementation of all local time operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DefaultLocalTimeConverter;

static DEFAULT_INSTANCE: DefaultLocalTimeConverter = DefaultLocalTimeConverter;

/// Returns the default converter. It always gives a result.
pub fn get_default_instance() -> &'static DefaultLocalTimeConverter {
    &DEFAULT_INSTANCE
}

impl LocalTimeConverter for DefaultLocalTimeConverter {
    fn time_from_local_exploded(&self, exploded: &Exploded, time: &mut Time) -> bool {
        match from_exploded(exploded, Some(&UtcLocalTimeZone)) {
            Some(converted) => {
                *time = converted;
                true
            }
            None => false,
        }
    }

    fn local_explode(&self, time: Time, exploded: &mut Exploded) {
        *exploded = explode(time, Some(&UtcLocalTimeZone));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_instance_round_trips_a_time() {
        let converter = get_default_instance();
        let mut exploded = Exploded::default();
        converter.local_explode(Time::UNIX_EPOCH, &mut exploded);
        assert_eq!(exploded.year, 1970);
        assert_eq!(exploded.month, 1);
        assert_eq!(exploded.day_of_month, 1);

        let mut time = Time::default();
        assert!(converter.time_from_local_exploded(&exploded, &mut time));
        assert_eq!(time, Time::UNIX_EPOCH);
    }

    #[test]
    fn invalid_fields_are_not_converted() {
        let converter = DefaultLocalTimeConverter;
        let invalid = Exploded {
            month: 13,
            ..Exploded::default()
        };
        let mut time = Time::from_time_t(5);
        assert!(!converter.time_from_local_exploded(&invalid, &mut time));
        assert_eq!(time, Time::from_time_t(5));
    }
}
