// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ct_policy_status.h` and `net/cert/ct_policy_status.cc`.
//! The enum [`CtPolicyCompliance`] is the one of `net-ssl-s1`. Its C++
//! `CT_POLICY_COUNT` marker is not a value of the Rust enum.

pub use net_ssl_s1::ct_policy_status::CtPolicyCompliance;

/// The requirement status of Certificate Transparency for a path, as the C++
/// `CTRequirementsStatus` enum class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum CtRequirementsStatus {
    /// CT was not required for the path.
    #[default]
    NotRequired = 0,
    /// CT was required and valid CT information was provided.
    RequirementsMet = 1,
    /// CT was required but valid CT information was not provided.
    RequirementsNotMet = 2,
    /// CT requirements were not met, but the delegate allowed it anyway.
    RequirementOverridden = 3,
    /// As `RequirementOverridden`, and the override applies to all SANs in the
    /// leaf certificate.
    RequirementOverriddenAppliesAcrossNames = 4,
}

/// Returns the name of a compliance value, as `CTPolicyComplianceToString`.
pub fn ct_policy_compliance_to_string(status: CtPolicyCompliance) -> &'static str {
    match status {
        CtPolicyCompliance::CompliesViaScts => "COMPLIES_VIA_SCTS",
        CtPolicyCompliance::NotEnoughScts => "NOT_ENOUGH_SCTS",
        CtPolicyCompliance::NotDiverseScts => "NOT_DIVERSE_SCTS",
        CtPolicyCompliance::BuildNotTimely => "BUILD_NOT_TIMELY",
        CtPolicyCompliance::ComplianceDetailsNotAvailable => "COMPLIANCE_DETAILS_NOT_AVAILABLE",
    }
}

/// Returns the name of a requirement status, as `CTRequirementStatusToString`.
pub fn ct_requirement_status_to_string(status: CtRequirementsStatus) -> &'static str {
    match status {
        CtRequirementsStatus::NotRequired => "CT_NOT_REQUIRED",
        CtRequirementsStatus::RequirementsMet => "CT_REQUIREMENTS_MET",
        CtRequirementsStatus::RequirementsNotMet => "CT_REQUIREMENTS_NOT_MET",
        CtRequirementsStatus::RequirementOverridden => "CT_REQUIREMENT_OVERRIDDEN",
        CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames => {
            "CT_REQUIREMENT_OVERRIDDEN_APPLIES_ACROSS_NAMES"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compliance_names() {
        assert_eq!(
            ct_policy_compliance_to_string(CtPolicyCompliance::CompliesViaScts),
            "COMPLIES_VIA_SCTS"
        );
        assert_eq!(
            ct_policy_compliance_to_string(CtPolicyCompliance::ComplianceDetailsNotAvailable),
            "COMPLIANCE_DETAILS_NOT_AVAILABLE"
        );
    }

    #[test]
    fn requirement_names() {
        assert_eq!(
            ct_requirement_status_to_string(CtRequirementsStatus::NotRequired),
            "CT_NOT_REQUIRED"
        );
        assert_eq!(
            ct_requirement_status_to_string(
                CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames
            ),
            "CT_REQUIREMENT_OVERRIDDEN_APPLIES_ACROSS_NAMES"
        );
    }
}
