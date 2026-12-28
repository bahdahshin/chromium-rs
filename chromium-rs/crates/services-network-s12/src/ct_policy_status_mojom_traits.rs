// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/ct_policy_status_mojom_traits.h` and
//! `.cc`: conversions between the mojom enums and the Certificate Transparency
//! enums.
//!
//! The C++ `CT_POLICY_COUNT` value is a placeholder for UMA that is never sent
//! over IPC. It has no Rust variant, so there is nothing to convert.

use chromium_mojom::services::network::public::mojom::ct_policy_status as mojom;
use net_cert_s2::ct_policy_status::CtRequirementsStatus;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;

/// Conversions of `net::ct::CTPolicyCompliance` (the C++ `EnumTraits`).
pub struct CtPolicyComplianceTraits;

impl CtPolicyComplianceTraits {
    /// Converts to the mojom enum.
    pub fn to_mojom(status: CtPolicyCompliance) -> mojom::CTPolicyCompliance {
        match status {
            CtPolicyCompliance::CompliesViaScts => {
                mojom::CTPolicyCompliance::kCtPolicyCompliesViaScts
            }
            CtPolicyCompliance::NotEnoughScts => mojom::CTPolicyCompliance::kCtPolicyNotEnoughScts,
            CtPolicyCompliance::NotDiverseScts => {
                mojom::CTPolicyCompliance::kCtPolicyNotDiverseScts
            }
            CtPolicyCompliance::BuildNotTimely => {
                mojom::CTPolicyCompliance::kCtPolicyBuildNotTimely
            }
            CtPolicyCompliance::ComplianceDetailsNotAvailable => {
                mojom::CTPolicyCompliance::kCtPolicyComplianceDetailsNotAvailable
            }
        }
    }

    /// Converts from the mojom enum.
    pub fn from_mojom(input: mojom::CTPolicyCompliance) -> CtPolicyCompliance {
        match input {
            mojom::CTPolicyCompliance::kCtPolicyCompliesViaScts => {
                CtPolicyCompliance::CompliesViaScts
            }
            mojom::CTPolicyCompliance::kCtPolicyNotEnoughScts => CtPolicyCompliance::NotEnoughScts,
            mojom::CTPolicyCompliance::kCtPolicyNotDiverseScts => {
                CtPolicyCompliance::NotDiverseScts
            }
            mojom::CTPolicyCompliance::kCtPolicyBuildNotTimely => {
                CtPolicyCompliance::BuildNotTimely
            }
            mojom::CTPolicyCompliance::kCtPolicyComplianceDetailsNotAvailable => {
                CtPolicyCompliance::ComplianceDetailsNotAvailable
            }
        }
    }
}

/// Conversions of `net::ct::CTRequirementsStatus` (the C++ `EnumTraits`).
pub struct CtRequirementsStatusTraits;

impl CtRequirementsStatusTraits {
    /// Converts to the mojom enum.
    pub fn to_mojom(status: CtRequirementsStatus) -> mojom::CTRequirementsStatus {
        match status {
            CtRequirementsStatus::NotRequired => mojom::CTRequirementsStatus::kNotRequired,
            CtRequirementsStatus::RequirementsMet => mojom::CTRequirementsStatus::kRequirementsMet,
            CtRequirementsStatus::RequirementsNotMet => {
                mojom::CTRequirementsStatus::kRequirementsNotMet
            }
            CtRequirementsStatus::RequirementOverridden => {
                mojom::CTRequirementsStatus::kRequirementOverridden
            }
            CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames => {
                mojom::CTRequirementsStatus::kRequirementOverriddenAppliesAcrossNames
            }
        }
    }

    /// Converts from the mojom enum.
    pub fn from_mojom(input: mojom::CTRequirementsStatus) -> CtRequirementsStatus {
        match input {
            mojom::CTRequirementsStatus::kNotRequired => CtRequirementsStatus::NotRequired,
            mojom::CTRequirementsStatus::kRequirementsMet => CtRequirementsStatus::RequirementsMet,
            mojom::CTRequirementsStatus::kRequirementsNotMet => {
                CtRequirementsStatus::RequirementsNotMet
            }
            mojom::CTRequirementsStatus::kRequirementOverridden => {
                CtRequirementsStatus::RequirementOverridden
            }
            mojom::CTRequirementsStatus::kRequirementOverriddenAppliesAcrossNames => {
                CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_COMPLIANCE: [CtPolicyCompliance; 5] = [
        CtPolicyCompliance::CompliesViaScts,
        CtPolicyCompliance::NotEnoughScts,
        CtPolicyCompliance::NotDiverseScts,
        CtPolicyCompliance::BuildNotTimely,
        CtPolicyCompliance::ComplianceDetailsNotAvailable,
    ];

    const ALL_REQUIREMENTS: [CtRequirementsStatus; 5] = [
        CtRequirementsStatus::NotRequired,
        CtRequirementsStatus::RequirementsMet,
        CtRequirementsStatus::RequirementsNotMet,
        CtRequirementsStatus::RequirementOverridden,
        CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames,
    ];

    #[test]
    fn policy_compliance_round_trips() {
        for status in ALL_COMPLIANCE {
            let mojom = CtPolicyComplianceTraits::to_mojom(status);
            assert_eq!(CtPolicyComplianceTraits::from_mojom(mojom), status);
        }
    }

    #[test]
    fn policy_compliance_values() {
        assert_eq!(
            CtPolicyComplianceTraits::to_mojom(CtPolicyCompliance::CompliesViaScts),
            mojom::CTPolicyCompliance::kCtPolicyCompliesViaScts
        );
        assert_eq!(
            CtPolicyComplianceTraits::to_mojom(CtPolicyCompliance::NotEnoughScts),
            mojom::CTPolicyCompliance::kCtPolicyNotEnoughScts
        );
        assert_eq!(
            CtPolicyComplianceTraits::to_mojom(CtPolicyCompliance::NotDiverseScts),
            mojom::CTPolicyCompliance::kCtPolicyNotDiverseScts
        );
        assert_eq!(
            CtPolicyComplianceTraits::to_mojom(CtPolicyCompliance::BuildNotTimely),
            mojom::CTPolicyCompliance::kCtPolicyBuildNotTimely
        );
        assert_eq!(
            CtPolicyComplianceTraits::to_mojom(CtPolicyCompliance::ComplianceDetailsNotAvailable),
            mojom::CTPolicyCompliance::kCtPolicyComplianceDetailsNotAvailable
        );
    }

    #[test]
    fn requirements_status_round_trips() {
        for status in ALL_REQUIREMENTS {
            let mojom = CtRequirementsStatusTraits::to_mojom(status);
            assert_eq!(CtRequirementsStatusTraits::from_mojom(mojom), status);
        }
    }

    #[test]
    fn requirements_status_values() {
        assert_eq!(
            CtRequirementsStatusTraits::to_mojom(CtRequirementsStatus::NotRequired),
            mojom::CTRequirementsStatus::kNotRequired
        );
        assert_eq!(
            CtRequirementsStatusTraits::to_mojom(
                CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames
            ),
            mojom::CTRequirementsStatus::kRequirementOverriddenAppliesAcrossNames
        );
    }
}
