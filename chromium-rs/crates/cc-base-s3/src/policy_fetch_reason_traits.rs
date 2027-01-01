// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/enterprise_companion/mojom/policy_fetch_reason_traits.h`
//! and `.cc`.
//!
//! The C++ `EnumTraits` converts between the mojom `PolicyFetchReason` and
//! `policy::PolicyFetchReason`. Only three reasons exist in the mojom. The C++
//! `ToMojom` hits `NOTREACHED()` for any other reason, which is `None` here.

use chromium_mojom::chrome::enterprise_companion::mojom::policy_fetch_reason::PolicyFetchReason as MojomPolicyFetchReason;
use components_policy_s2::policy_types::PolicyFetchReason;

/// `EnumTraits<mojom::PolicyFetchReason, policy::PolicyFetchReason>::ToMojom`.
/// Returns `None` for a reason the mojom does not have.
pub fn to_mojom(input: PolicyFetchReason) -> Option<MojomPolicyFetchReason> {
    match input {
        PolicyFetchReason::Unspecified => Some(MojomPolicyFetchReason::UNSPECIFIED),
        PolicyFetchReason::UserRequest => Some(MojomPolicyFetchReason::USER_REQUEST),
        PolicyFetchReason::Scheduled => Some(MojomPolicyFetchReason::SCHEDULED),
        _ => None,
    }
}

/// `EnumTraits<mojom::PolicyFetchReason, policy::PolicyFetchReason>::FromMojom`.
pub fn from_mojom(input: MojomPolicyFetchReason) -> PolicyFetchReason {
    match input {
        MojomPolicyFetchReason::UNSPECIFIED => PolicyFetchReason::Unspecified,
        MojomPolicyFetchReason::USER_REQUEST => PolicyFetchReason::UserRequest,
        MojomPolicyFetchReason::SCHEDULED => PolicyFetchReason::Scheduled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mojom_values_map_both_ways() {
        let pairs = [
            (
                PolicyFetchReason::Unspecified,
                MojomPolicyFetchReason::UNSPECIFIED,
            ),
            (
                PolicyFetchReason::UserRequest,
                MojomPolicyFetchReason::USER_REQUEST,
            ),
            (
                PolicyFetchReason::Scheduled,
                MojomPolicyFetchReason::SCHEDULED,
            ),
        ];
        for (reason, mojom) in pairs {
            assert_eq!(Some(mojom), to_mojom(reason));
            assert_eq!(reason, from_mojom(mojom));
        }
    }

    #[test]
    fn other_reasons_have_no_mojom_value() {
        assert_eq!(None, to_mojom(PolicyFetchReason::BrowserStart));
        assert_eq!(None, to_mojom(PolicyFetchReason::Signin));
    }
}
