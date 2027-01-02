// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/regional_capabilities/regional_capabilities_metrics.h`
//! and `.cc`.
//!
//! The `base::UmaHistogram*` functions of C++ are global. Here the samples go
//! to a per-thread [`Histograms`], which [`histograms`] returns so that tests
//! can read them back. The functions that take a
//! `metrics::ProfileMetricsService` record through that service.

use std::collections::HashSet;

use chromium_base::metrics::Histograms;
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_prefs_s1::country_codes::CountryId;

pub use crate::regional_capabilities_enums::SearchEngineChoiceScreenConditions;

thread_local! {
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that the global `base::UmaHistogram*` functions record to on
/// this thread.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Histograms::clone)
}

/// The service that records the global histograms. It has no profile suffix.
fn global_service() -> ProfileMetricsService {
    ProfileMetricsService::new(None, histograms())
}

/// `ToString(SearchEngineChoiceScreenConditions)`.
pub fn to_string(condition: SearchEngineChoiceScreenConditions) -> String {
    use SearchEngineChoiceScreenConditions as C;
    let name = match condition {
        C::HasCustomSearchEngine => "HasCustomSearchEngine",
        C::NotInRegionalScope => "NotInRegionalScope",
        C::ControlledByPolicy => "ControlledByPolicy",
        C::ExtensionControlled => "ExtensionControlled",
        C::Eligible => "Eligible",
        C::AlreadyCompleted => "AlreadyCompleted",
        C::UnsupportedBrowserType => "UnsupportedBrowserType",
        C::FeatureSuppressed => "FeatureSuppressed",
        C::SuppressedByOtherDialog => "SuppressedByOtherDialog",
        C::BrowserWindowTooSmall => "BrowserWindowTooSmall",
        C::HasDistributionCustomSearchEngine => "HasDistributionCustomSearchEngine",
        C::HasRemovedPrepopulatedSearchEngine => "HasRemovedPrepopulatedSearchEngine",
        C::HasNonGoogleSearchEngine => "HasNonGoogleSearchEngine",
        C::AppStartedByExternalIntent => "AppStartedByExternalIntent",
        C::AlreadyBeingShown => "AlreadyBeingShown",
        C::UsingPersistedGuestSessionChoice => "UsingPersistedGuestSessionChoice",
        C::IncompatibleCurrentLocation => "IncompatibleCurrentLocation",
        C::AccountNotEligible => "AccountNotEligible",
        C::IneligibleSurface => "IneligibleSurface",
        C::HasNonHighlightablePrepopulatedSearchEngine => {
            "HasNonHighlightablePrepopulatedSearchEngine"
        }
        C::Managed => "Managed",
        C::EligibleForRestore => "EligibleForRestore",
        C::UnavailableCurrentLocation => "UnavailableCurrentLocation",
        C::AlreadyCompletedImported => "AlreadyCompletedImported",
    };
    name.to_string()
}

/// `IsEligible(SearchEngineChoiceScreenConditions)`.
pub fn is_eligible(condition: SearchEngineChoiceScreenConditions) -> bool {
    matches!(
        condition,
        SearchEngineChoiceScreenConditions::Eligible
            | SearchEngineChoiceScreenConditions::EligibleForRestore
    )
}

/// `ActiveRegionalProgram`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ActiveRegionalProgram {
    // kUnknown = 0 is not used.
    Default = 1,
    Mixed = 2,
    Waffle = 3,
    Taiyaki = 4,
    Scone = 5,
}

impl ActiveRegionalProgram {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Scone;
}

/// `LoadedCountrySource`.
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

impl LoadedCountrySource {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CurrentPreferred;
}

/// `AndroidProgramResolution`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AndroidProgramResolution {
    Success = 0,
    DefaultForOutOfProgramCountry = 1,
}

impl AndroidProgramResolution {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DefaultForOutOfProgramCountry;
}

/// `ProgramAndLocationMatch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProgramAndLocationMatch {
    SameAsProfileCountry = 0,
    SameRegionAsProgram = 1,
    NoMatch = 2,
}

impl ProgramAndLocationMatch {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoMatch;
}

/// `FunnelStage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FunnelStage {
    NotInRegionalScope = 0,
    AlreadyCompleted = 1,
    Eligible = 2,
    NotEligible = 3,
}

impl FunnelStage {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotEligible;
}

/// `ProgramSpecificExclusion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ProgramSpecificExclusion {
    NotRecordingChoiceFromSettings = 0,
    NotPreservingChoiceFromOtherProgram = 1,
}

impl ProgramSpecificExclusion {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NotPreservingChoiceFromOtherProgram;
}

/// `CountryMatchingStatus`, private to the .cc file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum CountryMatchingStatus {
    CountryMissing = 1,
    VariationsCountryMissing = 2,
    MatchesVariationsLatest = 3,
    DoesNotMatchVariationsLatest = 4,
}

impl CountryMatchingStatus {
    /// `kMaxValue`.
    const MAX_VALUE: Self = Self::DoesNotMatchVariationsLatest;
}

/// `ComputeCountryMatchingStatus`.
fn compute_country_matching_status(
    country_id: CountryId,
    variations_latest_country: CountryId,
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

/// `base::UmaHistogramEnumeration` for an enum with a `kMaxValue`.
fn record_enumeration(name: &str, sample: i64, max_value: i64) {
    global_service().uma_histogram_enumeration_with_max(name, sample, max_value);
}

/// `RecordLoadedCountrySource`.
pub fn record_loaded_country_source(source: LoadedCountrySource) {
    record_enumeration(
        "RegionalCapabilities.LoadedCountrySource",
        source as i64,
        LoadedCountrySource::MAX_VALUE as i64,
    );
}

/// `RecordVariationsCountryMatching`.
pub fn record_variations_country_matching(
    variations_latest_country: CountryId,
    persisted_profile_country: CountryId,
    current_device_country: CountryId,
    is_current_device_country_from_fallback: bool,
) {
    record_enumeration(
        "RegionalCapabilities.PersistedCountryMatching",
        compute_country_matching_status(persisted_profile_country, variations_latest_country)
            as i64,
        CountryMatchingStatus::MAX_VALUE as i64,
    );
    let name = if is_current_device_country_from_fallback {
        "RegionalCapabilities.FallbackCountryMatching"
    } else {
        "RegionalCapabilities.FetchedCountryMatching"
    };
    record_enumeration(
        name,
        compute_country_matching_status(current_device_country, variations_latest_country) as i64,
        CountryMatchingStatus::MAX_VALUE as i64,
    );
}

/// `RecordProgramAndLocationMatch`.
pub fn record_program_and_location_match(program_and_location_match: ProgramAndLocationMatch) {
    record_enumeration(
        "RegionalCapabilities.FunnelStage.RegionalPresence",
        program_and_location_match as i64,
        ProgramAndLocationMatch::MAX_VALUE as i64,
    );
}

/// `RecordAndroidProgramResolution`.
pub fn record_android_program_resolution(resolution: AndroidProgramResolution) {
    record_enumeration(
        "RegionalCapabilities.Debug.AndroidProgramResolution",
        resolution as i64,
        AndroidProgramResolution::MAX_VALUE as i64,
    );
}

/// `RecordFunnelStage`.
pub fn record_funnel_stage(stage: FunnelStage, profile_metrics_service: &ProfileMetricsService) {
    profile_metrics_service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.FunnelStage.Reported",
        stage as i64,
        FunnelStage::MAX_VALUE as i64,
    );
}

/// `RecordEligibilityFunnelStageDetails`.
pub fn record_eligibility_funnel_stage_details(
    conditions: SearchEngineChoiceScreenConditions,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.FunnelStage.Eligibility",
        conditions as i64,
        SearchEngineChoiceScreenConditions::MAX_VALUE as i64,
    );
}

/// `RecordTriggeringFunnelStageDetails`.
pub fn record_triggering_funnel_stage_details(
    conditions: SearchEngineChoiceScreenConditions,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.FunnelStage.Triggering",
        conditions as i64,
        SearchEngineChoiceScreenConditions::MAX_VALUE as i64,
    );
}

/// `RecordActiveRegionalProgram`.
pub fn record_active_regional_program(programs: HashSet<ActiveRegionalProgram>) {
    let service = global_service();
    service.uma_histogram_boolean(
        "RegionalCapabilities.Debug.HasActiveRegionalProgram",
        !programs.is_empty(),
    );
    if programs.is_empty() {
        return;
    }
    let mut non_default_programs = programs;
    non_default_programs.remove(&ActiveRegionalProgram::Default);
    let merged_program = match non_default_programs.len() {
        0 => ActiveRegionalProgram::Default,
        1 => non_default_programs
            .iter()
            .copied()
            .next()
            .unwrap_or(ActiveRegionalProgram::Default),
        _ => ActiveRegionalProgram::Mixed,
    };
    service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.ActiveRegionalProgram2",
        merged_program as i64,
        ActiveRegionalProgram::MAX_VALUE as i64,
    );
}

/// `RecordActiveRegionalProgramPerProfile`.
pub fn record_active_regional_program_per_profile(
    program: ActiveRegionalProgram,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.ActiveRegionalProgram3",
        program as i64,
        ActiveRegionalProgram::MAX_VALUE as i64,
    );
}

/// `RecordDynamicCountryRegionalProgram`.
pub fn record_dynamic_country_regional_program(
    program: ActiveRegionalProgram,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_enumeration_with_max(
        "RegionalCapabilities.Debug.DynamicCountryRegionalProgram",
        program as i64,
        ActiveRegionalProgram::MAX_VALUE as i64,
    );
}

/// `RecordProgramSpecificExclusion`.
pub fn record_program_specific_exclusion(exclusion: ProgramSpecificExclusion) {
    record_enumeration(
        "RegionalCapabilities.Debug.ProgramSpecificExclusion",
        exclusion as i64,
        ProgramSpecificExclusion::MAX_VALUE as i64,
    );
}

/// `RecordDebugTriggeringEligibility`.
pub fn record_debug_triggering_eligibility(
    conditions: SearchEngineChoiceScreenConditions,
    is_first_run: bool,
) {
    let histogram_name = if is_first_run {
        "RegionalCapabilities.Debug.TriggeringEligibility.FirstRun"
    } else {
        "RegionalCapabilities.Debug.TriggeringEligibility.NotFirstRun"
    };
    record_enumeration(
        histogram_name,
        conditions as i64,
        SearchEngineChoiceScreenConditions::MAX_VALUE as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HistogramTester::ExpectUniqueSample`.
    fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
        assert_eq!(histograms.count(name, sample), 1, "{name}");
        assert_eq!(histograms.total(name), 1, "{name}");
    }

    /// `HistogramTester::ExpectTotalCount`.
    fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
        assert_eq!(histograms.total(name), count, "{name}");
    }

    #[test]
    fn record_active_regional_program_empty() {
        let histograms = histograms();
        record_active_regional_program(HashSet::new());
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.Debug.HasActiveRegionalProgram",
            0,
        );
        expect_total_count(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram2",
            0,
        );
    }

    #[test]
    fn record_active_regional_program_default() {
        let histograms = histograms();
        record_active_regional_program(HashSet::from([ActiveRegionalProgram::Default]));
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.Debug.HasActiveRegionalProgram",
            1,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram2",
            ActiveRegionalProgram::Default as i64,
        );
    }

    #[test]
    fn record_active_regional_program_one_non_default() {
        let histograms = histograms();
        record_active_regional_program(HashSet::from([ActiveRegionalProgram::Waffle]));
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.Debug.HasActiveRegionalProgram",
            1,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram2",
            ActiveRegionalProgram::Waffle as i64,
        );
    }

    #[test]
    fn record_active_regional_program_multiple_non_default() {
        let histograms = histograms();
        record_active_regional_program(HashSet::from([
            ActiveRegionalProgram::Waffle,
            ActiveRegionalProgram::Taiyaki,
        ]));
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.Debug.HasActiveRegionalProgram",
            1,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram2",
            ActiveRegionalProgram::Mixed as i64,
        );
    }

    #[test]
    fn record_active_regional_program_default_and_non_default() {
        let histograms = histograms();
        record_active_regional_program(HashSet::from([
            ActiveRegionalProgram::Default,
            ActiveRegionalProgram::Waffle,
        ]));
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.Debug.HasActiveRegionalProgram",
            1,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram2",
            ActiveRegionalProgram::Waffle as i64,
        );
    }

    #[test]
    fn record_active_regional_program_per_profile_test() {
        let histograms = histograms();
        let profile_metrics_service = ProfileMetricsService::new(Some(1), histograms.clone());
        record_active_regional_program_per_profile(
            ActiveRegionalProgram::Waffle,
            &profile_metrics_service,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram3",
            ActiveRegionalProgram::Waffle as i64,
        );
        expect_unique_sample(
            &histograms,
            "RegionalCapabilities.ActiveRegionalProgram3.Profile1",
            ActiveRegionalProgram::Waffle as i64,
        );
    }
}
