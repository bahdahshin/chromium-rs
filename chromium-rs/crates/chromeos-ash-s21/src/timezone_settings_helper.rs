// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/timezone_settings_helper.{h,cc}`.
//!
//! The C++ uses `icu::TimeZone`. ICU is not a crate of this tree, so the calls
//! the function makes are the trait [`IcuTimeZone`], which the caller
//! implements for its time zones.

/// The calls of `icu::TimeZone` that `GetKnownTimezoneOrNull` makes.
pub trait IcuTimeZone {
    /// `getID`: the ID of the time zone, such as `Asia/Ulan_Bator`.
    fn get_id(&self) -> String;

    /// `icu::TimeZone::getCanonicalID(id, canonical_id, status)`. Returns the
    /// canonical ID, or the ICU error code of `status` when it is a failure.
    fn get_canonical_id(&self, id: &str) -> Result<String, i32>;

    /// `operator==` of `icu::TimeZone`.
    fn equals(&self, other: &dyn IcuTimeZone) -> bool;

    /// `hasSameRules`.
    fn has_same_rules(&self, other: &dyn IcuTimeZone) -> bool;
}

/// `GetKnownTimezoneOrNull`. Returns the time zone of `timezone_list` that
/// matches `timezone`, or `None`.
///
/// The first time zone that is equal to `timezone` is returned at once. Then the
/// first one with the same canonical ID. Otherwise the last one with the same
/// rules. The C++ DCHECKs the ICU status of the canonical IDs. Here a failed
/// status is a debug assertion, and the canonical ID is then the empty string.
pub fn get_known_timezone_or_null<'a>(
    timezone: &dyn IcuTimeZone,
    timezone_list: &'a [Box<dyn IcuTimeZone>],
) -> Option<&'a dyn IcuTimeZone> {
    let mut known_timezone: Option<&'a dyn IcuTimeZone> = None;
    let id = timezone.get_id();
    let canonical_id = timezone.get_canonical_id(&id);
    debug_assert!(canonical_id.is_ok());
    let canonical_id = canonical_id.unwrap_or_default();

    for entry in timezone_list {
        if entry.equals(timezone) {
            return Some(entry.as_ref());
        }
        // Compare the canonical IDs as well.
        // For instance, Asia/Ulan_Bator -> Asia/Ulaanbaatar or
        // Canada/Pacific -> America/Vancouver
        let entry_id = entry.get_id();
        let entry_canonical_id = entry.get_canonical_id(&entry_id);
        debug_assert!(entry_canonical_id.is_ok());
        if entry_canonical_id.unwrap_or_default() == canonical_id {
            return Some(entry.as_ref());
        }
        // Last resort: If no match is found, the last timezone in the list
        // with matching rules will be returned.
        if entry.has_same_rules(timezone) {
            known_timezone = Some(entry.as_ref());
        }
    }
    // May return None if we did not find a matching timezone in our list.
    known_timezone
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A time zone with an ID and a canonical ID. Its rules are the region of
    /// the ID, such as `America` for `America/Chicago`.
    #[derive(Debug)]
    struct FakeZone {
        id: &'static str,
        canonical: &'static str,
    }

    fn region(id: &str) -> &str {
        id.split('/').next().unwrap_or_default()
    }

    impl IcuTimeZone for FakeZone {
        fn get_id(&self) -> String {
            self.id.to_owned()
        }

        fn get_canonical_id(&self, id: &str) -> Result<String, i32> {
            if id == self.id {
                Ok(self.canonical.to_owned())
            } else {
                Err(1)
            }
        }

        fn equals(&self, other: &dyn IcuTimeZone) -> bool {
            other.get_id() == self.id
        }

        fn has_same_rules(&self, other: &dyn IcuTimeZone) -> bool {
            region(&other.get_id()) == region(self.id)
        }
    }

    fn zone(id: &'static str, canonical: &'static str) -> Box<dyn IcuTimeZone> {
        Box::new(FakeZone { id, canonical })
    }

    fn found_id(found: Option<&dyn IcuTimeZone>) -> Option<String> {
        found.map(|zone| zone.get_id())
    }

    #[test]
    fn equal_zone_is_returned() {
        let list = vec![zone("Europe/Paris", "Europe/Paris")];
        let timezone = FakeZone {
            id: "Europe/Paris",
            canonical: "Europe/Paris",
        };
        assert_eq!(
            found_id(get_known_timezone_or_null(&timezone, &list)),
            Some("Europe/Paris".to_owned())
        );
    }

    #[test]
    fn canonical_id_match_is_returned() {
        let list = vec![
            zone("Asia/Ulaanbaatar", "Asia/Ulaanbaatar"),
            zone("Asia/Dubai", "Asia/Dubai"),
        ];
        let timezone = FakeZone {
            id: "Asia/Ulan_Bator",
            canonical: "Asia/Ulaanbaatar",
        };
        assert_eq!(
            found_id(get_known_timezone_or_null(&timezone, &list)),
            Some("Asia/Ulaanbaatar".to_owned())
        );
    }

    #[test]
    fn last_zone_with_same_rules_is_returned() {
        let list = vec![
            zone("America/Chicago", "America/Chicago"),
            zone("Europe/Paris", "Europe/Paris"),
            zone("America/Denver", "America/Denver"),
            zone("America/Chicago2", "America/Chicago2"),
        ];
        let timezone = FakeZone {
            id: "America/Phoenix",
            canonical: "America/Phoenix",
        };
        assert_eq!(
            found_id(get_known_timezone_or_null(&timezone, &list)),
            Some("America/Chicago2".to_owned())
        );
    }

    #[test]
    fn no_match_gives_none() {
        let list = vec![zone("Asia/Dubai", "Asia/Dubai")];
        let timezone = FakeZone {
            id: "Europe/Paris",
            canonical: "Europe/Paris",
        };
        assert!(get_known_timezone_or_null(&timezone, &list).is_none());
        assert!(get_known_timezone_or_null(&timezone, &[]).is_none());
    }
}
