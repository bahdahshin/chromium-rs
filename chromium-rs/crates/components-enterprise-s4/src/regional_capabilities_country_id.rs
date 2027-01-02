// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/regional_capabilities_country_id.h`
//! and `.cc`.

use components_prefs_s1::country_codes::CountryId;

/// `regional_capabilities::CountryIdHolder`: a country ID that is read
/// through `get_restricted`, which needs an access key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountryIdHolder {
    country_id: CountryId,
}

impl CountryIdHolder {
    /// `explicit CountryIdHolder(CountryId)`.
    pub fn new(country_id: CountryId) -> Self {
        Self { country_id }
    }

    /// `GetForTesting`: returns the wrapped country ID, for test code only.
    ///
    /// # Panics
    ///
    /// Panics if `is_test` is false (`CHECK_IS_TEST()`).
    pub fn get_for_testing(&self, is_test: bool) -> CountryId {
        assert!(is_test, "get_for_testing is for test code only");
        self.country_id
    }

    /// `GetRestricted`: returns the wrapped country ID. The access key
    /// is a token of the caller, and the value is not logged yet
    /// (crbug.com/328040066).
    pub fn get_restricted<K>(&self, _access_key: K) -> CountryId {
        self.country_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_checks() {
        let us_holder = CountryIdHolder::new(CountryId::new("US"));
        let other_us_holder = CountryIdHolder::new(CountryId::new("US"));
        let fr_holder = CountryIdHolder::new(CountryId::new("FR"));
        let unknown_holder = CountryIdHolder::new(CountryId::default());
        assert_eq!(us_holder, other_us_holder);
        assert_ne!(us_holder, fr_holder);
        assert_ne!(us_holder, unknown_holder);
    }

    #[test]
    fn get_restricted() {
        let country_id = CountryId::new("US");
        let holder = CountryIdHolder::new(country_id);
        // The C++ test passes a CountryAccessKey for kProfileInternalsDisplayInDebugUi.
        let actual = holder.get_restricted(());
        assert_eq!(actual, country_id);
    }

    #[test]
    #[should_panic]
    fn get_for_testing_outside_tests_panics() {
        let holder = CountryIdHolder::new(CountryId::new("US"));
        let _ = holder.get_for_testing(false);
    }
}
