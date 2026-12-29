// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The metrics of `components/regional_capabilities/regional_capabilities_
//! metrics.h` and `.cc` that the regional service records. The metrics files
//! are not in any crate, so the enums and recorders are ported here. The
//! recorders write to a [`Histograms`], where C++ writes to UMA.
//!
//! The values of the enums are the ones C++ records. The histogram names are
//! the ones in the C++ file.

use chromium_base::metrics::Histograms;
use components_prefs_s1::country_codes::CountryId;

/// `ActiveRegionalProgram`: the program for logging only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ActiveRegionalProgram {
    Default = 1,
    Mixed = 2,
    Waffle = 3,
    Taiyaki = 4,
    Scone = 5,
}

/// `LoadedCountrySource`: where the profile country was loaded from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum LoadedCountrySource {
    NoneAvailable = 0,
    CurrentOnly = 1,
    PersistedOnly = 2,
    BothMatch = 3,
    PersistedPreferred = 4,
    PersistedPreferredOverFallback = 5,
    CurrentPreferred = 6,
}

/// `ProgramAndLocationMatch`: how the program matches the variations country.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProgramAndLocationMatch {
    SameAsProfileCountry = 0,
    SameRegionAsProgram = 1,
    NoMatch = 2,
}

/// `CountryMatchingStatus`, in `regional_capabilities_metrics.cc`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum CountryMatchingStatus {
    CountryMissing = 1,
    VariationsCountryMissing = 2,
    MatchesVariationsLatest = 3,
    DoesNotMatchVariationsLatest = 4,
}

/// `ComputeCountryMatchingStatus`.
fn compute_country_matching_status(
    country_id: &CountryId,
    variations_latest_country: &CountryId,
) -> CountryMatchingStatus {
    if !country_id.is_valid() {
        return CountryMatchingStatus::CountryMissing;
    }
    if !variations_latest_country.is_valid() {
        return CountryMatchingStatus::VariationsCountryMissing;
    }
    if country_id == variations_latest_country {
        return CountryMatchingStatus::MatchesVariationsLatest;
    }

    CountryMatchingStatus::DoesNotMatchVariationsLatest
}

/// `RecordLoadedCountrySource`.
pub fn record_loaded_country_source(histograms: &Histograms, source: LoadedCountrySource) {
    histograms.record(
        "RegionalCapabilities.LoadedCountrySource",
        i64::from(source as i32),
    );
}

/// `RecordVariationsCountryMatching`.
pub fn record_variations_country_matching(
    histograms: &Histograms,
    variations_latest_country: &CountryId,
    persisted_profile_country: &CountryId,
    current_device_country: &CountryId,
    is_current_device_country_from_fallback: bool,
) {
    histograms.record(
        "RegionalCapabilities.PersistedCountryMatching",
        i64::from(compute_country_matching_status(
            persisted_profile_country,
            variations_latest_country,
        ) as i32),
    );
    let name = if is_current_device_country_from_fallback {
        "RegionalCapabilities.FallbackCountryMatching"
    } else {
        "RegionalCapabilities.FetchedCountryMatching"
    };
    histograms.record(
        name,
        i64::from(
            compute_country_matching_status(current_device_country, variations_latest_country)
                as i32,
        ),
    );
}

/// `RecordProgramAndLocationMatch`.
pub fn record_program_and_location_match(
    histograms: &Histograms,
    program_and_location_match: ProgramAndLocationMatch,
) {
    histograms.record(
        "RegionalCapabilities.FunnelStage.RegionalPresence",
        i64::from(program_and_location_match as i32),
    );
}
