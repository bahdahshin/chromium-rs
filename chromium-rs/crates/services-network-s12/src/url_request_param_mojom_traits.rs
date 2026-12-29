// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/url_request_param_mojom_traits.h` and
//! `.cc`: conversions of request priority and referrer policy between the
//! mojom enums and the `net` enums.

use chromium_mojom::services::network::public::mojom::referrer_policy as mojom_referrer;
use chromium_mojom::services::network::public::mojom::request_priority as mojom_priority;
use net_base_s2::request_priority::RequestPriority;
use net_extras_s1::referrer_policy::ReferrerPolicy;

/// Conversions of `net::RequestPriority` (the C++ `EnumTraits`).
pub struct RequestPriorityTraits;

impl RequestPriorityTraits {
    /// Converts to the mojom enum.
    pub fn to_mojom(priority: RequestPriority) -> mojom_priority::RequestPriority {
        match priority {
            RequestPriority::Throttled => mojom_priority::RequestPriority::kThrottled,
            RequestPriority::Idle => mojom_priority::RequestPriority::kIdle,
            RequestPriority::Lowest => mojom_priority::RequestPriority::kLowest,
            RequestPriority::Low => mojom_priority::RequestPriority::kLow,
            RequestPriority::Medium => mojom_priority::RequestPriority::kMedium,
            RequestPriority::Highest => mojom_priority::RequestPriority::kHighest,
        }
    }

    /// Converts from the mojom enum.
    pub fn from_mojom(input: mojom_priority::RequestPriority) -> RequestPriority {
        match input {
            mojom_priority::RequestPriority::kThrottled => RequestPriority::Throttled,
            mojom_priority::RequestPriority::kIdle => RequestPriority::Idle,
            mojom_priority::RequestPriority::kLowest => RequestPriority::Lowest,
            mojom_priority::RequestPriority::kLow => RequestPriority::Low,
            mojom_priority::RequestPriority::kMedium => RequestPriority::Medium,
            mojom_priority::RequestPriority::kHighest => RequestPriority::Highest,
        }
    }
}

/// Conversions of `net::ReferrerPolicy` (the C++ `EnumTraits`).
pub struct URLRequestReferrerPolicyTraits;

impl URLRequestReferrerPolicyTraits {
    /// Converts to the mojom enum.
    pub fn to_mojom(policy: ReferrerPolicy) -> mojom_referrer::URLRequestReferrerPolicy {
        use mojom_referrer::URLRequestReferrerPolicy as M;
        match policy {
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure => {
                M::kClearReferrerOnTransitionFromSecureToInsecure
            }
            ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin => {
                M::kReduceReferrerGranularityOnTransitionCrossOrigin
            }
            ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin => {
                M::kOriginOnlyOnTransitionCrossOrigin
            }
            ReferrerPolicy::NeverClear => M::kNeverClearReferrer,
            ReferrerPolicy::Origin => M::kOrigin,
            ReferrerPolicy::ClearOnTransitionCrossOrigin => {
                M::kClearReferrerOnTransitionCrossOrigin
            }
            ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure => {
                M::kOriginClearOnTransitionFromSecureToInsecure
            }
            ReferrerPolicy::NoReferrer => M::kNoReferrer,
        }
    }

    /// Converts from the mojom enum.
    pub fn from_mojom(input: mojom_referrer::URLRequestReferrerPolicy) -> ReferrerPolicy {
        use mojom_referrer::URLRequestReferrerPolicy as M;
        match input {
            M::kClearReferrerOnTransitionFromSecureToInsecure => {
                ReferrerPolicy::ClearOnTransitionFromSecureToInsecure
            }
            M::kReduceReferrerGranularityOnTransitionCrossOrigin => {
                ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin
            }
            M::kOriginOnlyOnTransitionCrossOrigin => {
                ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin
            }
            M::kNeverClearReferrer => ReferrerPolicy::NeverClear,
            M::kOrigin => ReferrerPolicy::Origin,
            M::kClearReferrerOnTransitionCrossOrigin => {
                ReferrerPolicy::ClearOnTransitionCrossOrigin
            }
            M::kOriginClearOnTransitionFromSecureToInsecure => {
                ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure
            }
            M::kNoReferrer => ReferrerPolicy::NoReferrer,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_priority_round_trips() {
        for priority in [
            RequestPriority::Throttled,
            RequestPriority::Idle,
            RequestPriority::Lowest,
            RequestPriority::Low,
            RequestPriority::Medium,
            RequestPriority::Highest,
        ] {
            let mojom = RequestPriorityTraits::to_mojom(priority);
            assert_eq!(RequestPriorityTraits::from_mojom(mojom), priority);
        }
    }

    #[test]
    fn referrer_policy_round_trips() {
        for policy in [
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin,
            ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin,
            ReferrerPolicy::NeverClear,
            ReferrerPolicy::Origin,
            ReferrerPolicy::ClearOnTransitionCrossOrigin,
            ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure,
            ReferrerPolicy::NoReferrer,
        ] {
            let mojom = URLRequestReferrerPolicyTraits::to_mojom(policy);
            assert_eq!(URLRequestReferrerPolicyTraits::from_mojom(mojom), policy);
        }
    }

    #[test]
    fn referrer_policy_values() {
        assert_eq!(
            URLRequestReferrerPolicyTraits::to_mojom(ReferrerPolicy::NoReferrer),
            mojom_referrer::URLRequestReferrerPolicy::kNoReferrer
        );
        assert_eq!(
            URLRequestReferrerPolicyTraits::to_mojom(ReferrerPolicy::NeverClear),
            mojom_referrer::URLRequestReferrerPolicy::kNeverClearReferrer
        );
    }
}
