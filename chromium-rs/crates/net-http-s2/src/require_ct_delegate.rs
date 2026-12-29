// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/require_ct_delegate.h` and `.cc`: a way to change whether
//! Certificate Transparency is required for a host.

use net_base_s2::hash_value::SHA256HashValue;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::x509_certificate::X509Certificate;

// The `ct::CTRequirementsStatus` of the mojom file `ct_policy_status.mojom`.
use chromium_mojom::services::network::public::mojom::ct_policy_status::CTRequirementsStatus;

/// `RequireCTDelegate::CTRequirementLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CtRequirementLevel {
    /// The host must always supply Certificate Transparency information that
    /// complies with the CT policy.
    Required,
    /// The host is explicitly not required to supply compliant CT information.
    NotRequired,
    /// The certificate is not required to supply compliant CT information, and
    /// this applies to all Subject Alternative Names in the certificate.
    NotRequiredAppliesAcrossNames,
}

/// `RequireCTDelegate`: may override the default CT requirement of a host.
pub trait RequireCtDelegate: Send + Sync {
    /// Called by the TransportSecurityState. `hostname` is the host being
    /// contacted, which served `chain`, with the hashes `hashes`, in the same
    /// order as the chain (leaf to root).
    fn is_ct_required_for_host(
        &self,
        hostname: &str,
        chain: Option<&dyn X509Certificate>,
        hashes: &[SHA256HashValue],
    ) -> CtRequirementLevel;
}

/// `RequireCTDelegate::CheckCTRequirements`: returns `CT_REQUIREMENTS_NOT_MET`
/// if a connection violates the CT requirements. That is, the connection is
/// expected to carry valid CT information for the policy, and `policy_compliance`
/// shows that it does not.
///
/// `public_key_hashes` is in the same order as the chain (leaf to root). If
/// `delegate` is present, it may override whether CT is required.
pub fn check_ct_requirements(
    delegate: Option<&dyn RequireCtDelegate>,
    host: &str,
    is_issued_by_known_root: bool,
    public_key_hashes: &[SHA256HashValue],
    validated_certificate_chain: Option<&dyn X509Certificate>,
    policy_compliance: CtPolicyCompliance,
) -> CTRequirementsStatus {
    // CT is not required if the certificate does not chain to a publicly
    // trusted root certificate.
    if !is_issued_by_known_root {
        return CTRequirementsStatus::kNotRequired;
    }

    // A connection is compliant with the policy if it has enough SCTs, or if
    // the build is outdated. Other statuses are not compliant, including
    // `ComplianceDetailsNotAvailable`, since compliance must have been
    // evaluated to be compliant.
    if policy_compliance == CtPolicyCompliance::CompliesViaScts
        || policy_compliance == CtPolicyCompliance::BuildNotTimely
    {
        return CTRequirementsStatus::kRequirementsMet;
    }

    let ct_required = match delegate {
        // The delegate may override the CT requirement.
        Some(delegate) => {
            delegate.is_ct_required_for_host(host, validated_certificate_chain, public_key_hashes)
        }
        None => CtRequirementLevel::Required,
    };
    match ct_required {
        CtRequirementLevel::Required => CTRequirementsStatus::kRequirementsNotMet,
        CtRequirementLevel::NotRequired => CTRequirementsStatus::kRequirementOverridden,
        CtRequirementLevel::NotRequiredAppliesAcrossNames => {
            CTRequirementsStatus::kRequirementOverriddenAppliesAcrossNames
        }
    }
}
