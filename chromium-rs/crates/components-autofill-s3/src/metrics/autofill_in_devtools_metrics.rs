// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/metrics/autofill_in_devtools_metrics.h`
//! and `.cc`.

use chromium_base::metrics::Histograms;

/// `AutofillInDevtoolsAvailableTestAddressesCountries`: the countries of the
/// test addresses. The values are recorded as metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum AutofillInDevtoolsAvailableTestAddressesCountries {
    UnitedStated = 0,
    Brazil = 1,
    Mexico = 2,
    Japan = 3,
    India = 4,
    Germany = 5,
}

impl AutofillInDevtoolsAvailableTestAddressesCountries {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Germany;
}

/// `AutofillInDevtoolsTestAddressesEvents`. The values are recorded as
/// metrics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i64)]
pub enum AutofillInDevtoolsTestAddressesEvents {
    /// Emitted when the top level test addresses suggestion is shown.
    TestAddressesSuggestionShown = 0,
    /// Emitted when a specific test address is chosen to fill the form.
    TestAddressesSuggestionSelected = 1,
}

impl AutofillInDevtoolsTestAddressesEvents {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::TestAddressesSuggestionSelected;
}

/// `OnDevtoolsTestAddressesShown`.
pub fn on_devtools_test_addresses_shown(histograms: &Histograms) {
    histograms.record(
        "Autofill.TestAddressesEvent",
        AutofillInDevtoolsTestAddressesEvents::TestAddressesSuggestionShown as i64,
    );
}

/// `OnDevtoolsTestAddressesAccepted(country)`: records that a test address of
/// `country` was chosen. The country is the name in English, as in the C++.
///
/// A country that is not one of the six is not recorded. The C++ reaches
/// `NOTREACHED()` for it.
pub fn on_devtools_test_addresses_accepted(histograms: &Histograms, country: &[u16]) {
    histograms.record(
        "Autofill.TestAddressesEvent",
        AutofillInDevtoolsTestAddressesEvents::TestAddressesSuggestionSelected as i64,
    );
    // The comparison is on the UTF-16 units, as in the C++, so no unit is lost.
    let is = |name: &str| country.iter().copied().eq(name.encode_utf16());
    let country = if is("United States") {
        AutofillInDevtoolsAvailableTestAddressesCountries::UnitedStated
    } else if is("Brazil") {
        AutofillInDevtoolsAvailableTestAddressesCountries::Brazil
    } else if is("Japan") {
        AutofillInDevtoolsAvailableTestAddressesCountries::Japan
    } else if is("Mexico") {
        AutofillInDevtoolsAvailableTestAddressesCountries::Mexico
    } else if is("India") {
        AutofillInDevtoolsAvailableTestAddressesCountries::India
    } else if is("Germany") {
        AutofillInDevtoolsAvailableTestAddressesCountries::Germany
    } else {
        return;
    };
    histograms.record("Autofill.TestAddressSelected", country as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn shown_and_accepted_events() {
        let histograms = Histograms::default();
        on_devtools_test_addresses_shown(&histograms);
        on_devtools_test_addresses_accepted(&histograms, &utf16("Japan"));
        assert_eq!(
            histograms.samples("Autofill.TestAddressesEvent"),
            vec![0, 1]
        );
        assert_eq!(histograms.samples("Autofill.TestAddressSelected"), vec![3]);
    }

    #[test]
    fn every_country_has_its_number() {
        let histograms = Histograms::default();
        for (name, expected) in [
            ("United States", 0),
            ("Brazil", 1),
            ("Mexico", 2),
            ("Japan", 3),
            ("India", 4),
            ("Germany", 5),
        ] {
            on_devtools_test_addresses_accepted(&histograms, &utf16(name));
            assert_eq!(
                histograms.count("Autofill.TestAddressSelected", expected),
                1,
                "{name}"
            );
        }
    }

    #[test]
    fn unknown_country_only_records_the_event() {
        let histograms = Histograms::default();
        on_devtools_test_addresses_accepted(&histograms, &utf16("France"));
        assert_eq!(histograms.samples("Autofill.TestAddressesEvent"), vec![1]);
        assert_eq!(histograms.total("Autofill.TestAddressSelected"), 0);
    }
}
