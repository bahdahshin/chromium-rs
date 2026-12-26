// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/report/utils/uma_utils.h` and `.cc`.
//!
//! The UMA functions record into a [`Histograms`], which the caller passes in,
//! in place of the global histogram functions.

use chromium_base::metrics::Histograms;

/// `PsmRequest` (the "PsmRequest" variants of histograms.xml). The values are
/// the histogram samples and must stay in sync with that list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsmRequest {
    Import = 0,
    Oprf = 1,
    Query = 2,
}

/// `PsmUseCase` (the "PsmUseCase" variants of histograms.xml). The values must stay
/// in sync with that list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PsmUseCase {
    OneDA = 0,
    TwentyEightDA = 1,
    Cohort = 2,
    Observation = 3,
}

/// `CheckMembershipResponseCases`: the failed check membership cases, recorded
/// in UMA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckMembershipResponseCases {
    Unknown = 0,
    CreateOprfRequestFailed = 1,
    OprfResponseBodyFailed = 2,
    NotHasRlweOprfResponse = 3,
    CreateQueryRequestFailed = 4,
    QueryResponseBodyFailed = 5,
    NotHasRlweQueryResponse = 6,
    ProcessQueryResponseFailed = 7,
    MembershipResponsesSizeIsNotOne = 8,
    IsNotPsmIdMember = 9,
    SuccessfullySetLocalState = 10,
}

impl CheckMembershipResponseCases {
    /// `kMaxValue`, which is the same value as `kSuccessfullySetLocalState`.
    pub const MAX_VALUE: Self = Self::SuccessfullySetLocalState;
}

/// Converts a [`PsmRequest`] to the histogram variant name.
fn psm_request_histogram_variant(psm_request: PsmRequest) -> &'static str {
    match psm_request {
        PsmRequest::Import => "Import",
        PsmRequest::Oprf => "Oprf",
        PsmRequest::Query => "Query",
    }
}

/// Converts a [`PsmUseCase`] to the histogram variant name.
fn psm_use_case_histogram_variant(psm_use_case: PsmUseCase) -> &'static str {
    match psm_use_case {
        PsmUseCase::OneDA => "1DA",
        PsmUseCase::TwentyEightDA => "28DA",
        PsmUseCase::Cohort => "Cohort",
        PsmUseCase::Observation => "Observation",
    }
}

/// Records the UMA boolean for whether a ping is required for a use case.
pub fn record_is_device_ping_required(
    histograms: &Histograms,
    use_case: PsmUseCase,
    is_ping_required: bool,
) {
    let variant_name = format!(
        "Ash.Report.{}.IsDevicePingRequired",
        psm_use_case_histogram_variant(use_case)
    );
    histograms.record(&variant_name, i64::from(is_ping_required));
}

/// Records the UMA sparse histogram of the net error code for a use case and a
/// request.
pub fn record_net_error_code(
    histograms: &Histograms,
    use_case: PsmUseCase,
    request: PsmRequest,
    net_code: i32,
) {
    let variant_name = format!(
        "Ash.Report.Psm{}{}ResponseNetErrorCode",
        psm_use_case_histogram_variant(use_case),
        psm_request_histogram_variant(request)
    );
    histograms.record(&variant_name, i64::from(net_code));
}

/// Records the UMA enumeration of the check membership response for a PSM use case.
pub fn record_check_membership_cases(
    histograms: &Histograms,
    use_case: PsmUseCase,
    response_case: CheckMembershipResponseCases,
) {
    let variant_name = format!(
        "Ash.Report.{}CheckMembershipCases",
        psm_use_case_histogram_variant(use_case)
    );
    histograms.record(&variant_name, response_case as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_net_error_code_test() {
        let histograms = Histograms::default();
        let net_code = 0; // Successful net code.
        record_net_error_code(&histograms, PsmUseCase::OneDA, PsmRequest::Import, net_code);
        record_net_error_code(
            &histograms,
            PsmUseCase::TwentyEightDA,
            PsmRequest::Import,
            net_code,
        );
        record_net_error_code(
            &histograms,
            PsmUseCase::Cohort,
            PsmRequest::Import,
            net_code,
        );
        record_net_error_code(
            &histograms,
            PsmUseCase::Observation,
            PsmRequest::Import,
            net_code,
        );

        let import = PsmRequest::Import as i64;
        assert_eq!(
            1,
            histograms.count("Ash.Report.Psm1DAImportResponseNetErrorCode", import)
        );
        assert_eq!(
            1,
            histograms.count("Ash.Report.Psm28DAImportResponseNetErrorCode", import)
        );
        assert_eq!(
            1,
            histograms.count("Ash.Report.PsmCohortImportResponseNetErrorCode", import)
        );
        assert_eq!(
            1,
            histograms.count(
                "Ash.Report.PsmObservationImportResponseNetErrorCode",
                import
            )
        );
    }

    #[test]
    fn record_check_membership_cases_test() {
        let histograms = Histograms::default();
        let response_case = CheckMembershipResponseCases::NotHasRlweOprfResponse;
        record_check_membership_cases(&histograms, PsmUseCase::OneDA, response_case);
        record_check_membership_cases(&histograms, PsmUseCase::TwentyEightDA, response_case);
        record_check_membership_cases(&histograms, PsmUseCase::Cohort, response_case);
        record_check_membership_cases(&histograms, PsmUseCase::Observation, response_case);

        let sample = response_case as i64;
        assert_eq!(
            1,
            histograms.count("Ash.Report.1DACheckMembershipCases", sample)
        );
        assert_eq!(
            1,
            histograms.count("Ash.Report.28DACheckMembershipCases", sample)
        );
        assert_eq!(
            1,
            histograms.count("Ash.Report.CohortCheckMembershipCases", sample)
        );
        assert_eq!(
            1,
            histograms.count("Ash.Report.ObservationCheckMembershipCases", sample)
        );
    }
}
