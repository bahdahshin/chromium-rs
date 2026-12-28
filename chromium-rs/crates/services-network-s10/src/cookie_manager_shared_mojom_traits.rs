// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of services/network/public/cpp/cookie_manager_shared_mojom_traits.{h,cc}
//! that cookie_manager_mojom_traits uses: `CookieInclusionStatus`, its reason
//! bitsets and `CookieExemptionReason`. The other traits of that file (for
//! `SiteForCookies`) are not called by this slice, and are not ported here.
//!
//! The C++ `EnumMask` bitsets are `BTreeSet`s here. The bitmask of a set is
//! the sum of `1 << value` over its reasons, as in `ToEnumBitmask`.

use std::collections::BTreeSet;

use chromium_mojom::services::network::public::mojom::cookie_manager as wire;
use net_cookies_s2::cookie_inclusion_status::{
    CookieInclusionStatus, ExclusionReason, ExclusionReasonBitset, ExemptionReason, WarningReason,
    WarningReasonBitset, ALL_EXCLUSION_REASONS, ALL_WARNING_REASONS,
};

/// `EnumTraits<network::mojom::CookieExemptionReason, ExemptionReason>::ToMojom`.
pub fn exemption_reason_to_mojom(input: ExemptionReason) -> wire::CookieExemptionReason {
    match input {
        ExemptionReason::None => wire::CookieExemptionReason::kNone,
        ExemptionReason::UserSetting => wire::CookieExemptionReason::kUserSetting,
        ExemptionReason::EnterprisePolicy => wire::CookieExemptionReason::kEnterprisePolicy,
        ExemptionReason::StorageAccess => wire::CookieExemptionReason::kStorageAccess,
        ExemptionReason::Scheme => wire::CookieExemptionReason::kScheme,
        ExemptionReason::SameSiteNoneCookiesInSandbox => {
            wire::CookieExemptionReason::kSameSiteNoneCookiesInSandbox
        }
    }
}

/// `EnumTraits<network::mojom::CookieExemptionReason, ExemptionReason>::FromMojom`.
pub fn exemption_reason_from_mojom(input: wire::CookieExemptionReason) -> ExemptionReason {
    match input {
        wire::CookieExemptionReason::kNone => ExemptionReason::None,
        wire::CookieExemptionReason::kUserSetting => ExemptionReason::UserSetting,
        wire::CookieExemptionReason::kEnterprisePolicy => ExemptionReason::EnterprisePolicy,
        wire::CookieExemptionReason::kStorageAccess => ExemptionReason::StorageAccess,
        wire::CookieExemptionReason::kScheme => ExemptionReason::Scheme,
        wire::CookieExemptionReason::kSameSiteNoneCookiesInSandbox => {
            ExemptionReason::SameSiteNoneCookiesInSandbox
        }
    }
}

/// `ExclusionReasonBitset::ToEnumBitmask`.
pub fn exclusion_reasons_to_bitmask(reasons: &ExclusionReasonBitset) -> u64 {
    reasons
        .iter()
        .fold(0u64, |mask, reason| mask | (1u64 << (*reason as u32)))
}

/// `ExclusionReasonBitset::FromEnumBitmask`, followed by the check of the Read
/// function: `None` if the bitmask has a bit that is no reason, so that the
/// round trip does not give the same mask.
pub fn exclusion_reasons_from_bitmask(mask: u64) -> Option<ExclusionReasonBitset> {
    let set: BTreeSet<ExclusionReason> = ALL_EXCLUSION_REASONS
        .iter()
        .copied()
        .filter(|reason| mask & (1u64 << (*reason as u32)) != 0)
        .collect();
    (exclusion_reasons_to_bitmask(&set) == mask).then_some(set)
}

/// `WarningReasonBitset::ToEnumBitmask`.
pub fn warning_reasons_to_bitmask(reasons: &WarningReasonBitset) -> u64 {
    reasons
        .iter()
        .fold(0u64, |mask, reason| mask | (1u64 << (*reason as u32)))
}

/// `WarningReasonBitset::FromEnumBitmask`, with the round trip check of Read.
pub fn warning_reasons_from_bitmask(mask: u64) -> Option<WarningReasonBitset> {
    let set: BTreeSet<WarningReason> = ALL_WARNING_REASONS
        .iter()
        .copied()
        .filter(|reason| mask & (1u64 << (*reason as u32)) != 0)
        .collect();
    (warning_reasons_to_bitmask(&set) == mask).then_some(set)
}

/// The getters of `StructTraits<CookieInclusionStatusDataView, CookieInclusionStatus>`.
pub fn cookie_inclusion_status_to_mojom(
    status: &CookieInclusionStatus,
) -> wire::CookieInclusionStatus {
    wire::CookieInclusionStatus {
        exclusion_reasons: wire::ExclusionReasons {
            exclusions_bitmask: exclusion_reasons_to_bitmask(status.exclusion_reasons()),
        },
        warning_reasons: wire::WarningReasons {
            warnings_bitmask: warning_reasons_to_bitmask(status.warning_reasons()),
        },
        exemption_reason: exemption_reason_to_mojom(status.exemption_reason()),
    }
}

/// `StructTraits<CookieInclusionStatusDataView, CookieInclusionStatus>::Read`.
/// `None` if a bitmask has an unknown bit, or if `MakeFromComponents` refuses
/// the combination.
pub fn cookie_inclusion_status_from_mojom(
    input: &wire::CookieInclusionStatus,
) -> Option<CookieInclusionStatus> {
    let exclusions = exclusion_reasons_from_bitmask(input.exclusion_reasons.exclusions_bitmask)?;
    let warnings = warning_reasons_from_bitmask(input.warning_reasons.warnings_bitmask)?;
    let exemption = exemption_reason_from_mojom(input.exemption_reason);
    CookieInclusionStatus::make_from_components(exclusions, warnings, exemption)
}
