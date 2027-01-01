// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/eea_countries_ids.h`: the
//! countries of the EEA choice screen.
//!
//! The C++ is a `FixedFlatSet` built at compile time. Here it is a `BTreeSet`
//! built on each call, since `CountryId::new` is not `const`.

use std::collections::BTreeSet;

pub use components_prefs_s1::country_codes::CountryId;

/// The codes of the countries, in the order of the C++ file. The names are
/// the comments of the C++.
const EEA_CHOICE_COUNTRY_CODES: [&str; 47] = [
    "AT", // Austria
    "AX", // Åland Islands
    "BE", // Belgium
    "BG", // Bulgaria
    "BL", // St. Barthélemy
    "CY", // Cyprus
    "CZ", // Czech Republic
    "DE", // Germany
    "DK", // Denmark
    "EA", // Ceuta & Melilla
    "EE", // Estonia
    "ES", // Spain
    "FI", // Finland
    "FR", // France
    "GF", // French Guiana
    "GP", // Guadeloupe
    "GR", // Greece
    "HR", // Croatia
    "HU", // Hungary
    "IC", // Canary Islands
    "IE", // Ireland
    "IS", // Iceland
    "IT", // Italy
    "LI", // Liechtenstein
    "LT", // Lithuania
    "LU", // Luxembourg
    "LV", // Latvia
    "MF", // St. Martin
    "MQ", // Martinique
    "MT", // Malta
    "NC", // New Caledonia
    "NL", // Netherlands
    "NO", // Norway
    "PF", // French Polynesia
    "PL", // Poland
    "PM", // St. Pierre & Miquelon
    "PT", // Portugal
    "RE", // Réunion
    "RO", // Romania
    "SE", // Sweden
    "SI", // Slovenia
    "SJ", // Svalbard & Jan Mayen
    "SK", // Slovakia
    "TF", // French Southern Territories
    "VA", // Vatican City
    "WF", // Wallis & Futuna
    "YT", // Mayotte
];

/// `regional_capabilities::kEeaChoiceCountriesIds`.
pub fn eea_choice_countries_ids() -> BTreeSet<CountryId> {
    EEA_CHOICE_COUNTRY_CODES
        .iter()
        .map(|code| CountryId::new(code))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_the_countries_of_the_list() {
        let ids = eea_choice_countries_ids();
        assert_eq!(ids.len(), 47);
        assert!(ids.contains(&CountryId::new("AT")));
        assert!(ids.contains(&CountryId::new("DE")));
        assert!(ids.contains(&CountryId::new("YT")));
        assert!(!ids.contains(&CountryId::new("US")));
        assert!(!ids.contains(&CountryId::new("CH")));
    }

    #[test]
    fn first_and_last_entries() {
        let ids = eea_choice_countries_ids();
        assert_eq!(ids.iter().next().map(|id| id.country_code()), Some("AT"));
        assert_eq!(ids.iter().last().map(|id| id.country_code()), Some("YT"));
    }
}
