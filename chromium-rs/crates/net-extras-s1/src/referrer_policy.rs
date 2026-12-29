// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::ReferrerPolicy` from `net/url_request/referrer_policy.h` and `.cc`.

use http_util::trim_lws;

/// `net::ReferrerPolicy`: how the Referer header changes when a request
/// follows HTTP redirects. The values are persisted to histograms, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ReferrerPolicy {
    /// Clear the referrer header if the header value is HTTPS but the request
    /// destination is HTTP. This is the default behavior of URLRequest.
    ClearOnTransitionFromSecureToInsecure = 0,
    /// A slight variant on `ClearOnTransitionFromSecureToInsecure`: an HTTPS
    /// referrer is cleared when the destination is HTTP, and a cross-origin
    /// destination gets only the origin of the referrer.
    ReduceGranularityOnTransitionCrossOrigin = 1,
    /// Strip the referrer down to an origin when the origin of the referrer is
    /// different from the destination's origin.
    OriginOnlyOnTransitionCrossOrigin = 2,
    /// Never change the referrer.
    NeverClear = 3,
    /// Strip the referrer down to the origin regardless of the redirect
    /// location.
    Origin = 4,
    /// Clear the referrer when the request's referrer is cross-origin with
    /// the request's destination.
    ClearOnTransitionCrossOrigin = 5,
    /// Strip the referrer down to the origin, but clear it entirely if the
    /// referrer value is HTTPS and the destination is HTTP.
    OriginClearOnTransitionFromSecureToInsecure = 6,
    /// Always clear the referrer regardless of the request destination.
    NoReferrer = 7,
}

impl ReferrerPolicy {
    /// `ReferrerPolicy::MAX`, which is `NO_REFERRER`.
    pub const MAX: Self = Self::NoReferrer;
}

/// The policy names of the `Referrer-Policy` header, in lower case. C++ sorts
/// them so that the compiler can build a flat map. Lookup here is a linear
/// search of the same table.
const TOKEN_TO_REFERRER_POLICY: [(&[u8], ReferrerPolicy); 8] = [
    (b"no-referrer", ReferrerPolicy::NoReferrer),
    (
        b"no-referrer-when-downgrade",
        ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
    ),
    (b"origin", ReferrerPolicy::Origin),
    (
        b"origin-when-cross-origin",
        ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin,
    ),
    (b"same-origin", ReferrerPolicy::ClearOnTransitionCrossOrigin),
    (
        b"strict-origin",
        ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure,
    ),
    (
        b"strict-origin-when-cross-origin",
        ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin,
    ),
    (b"unsafe-url", ReferrerPolicy::NeverClear),
];

/// `ReferrerPolicyFromHeader`. Converts the last known value of a header that
/// may hold several comma-separated values, such as "origin, strict-origin",
/// to its policy. Unknown values are ignored. Returns `None` if no known value
/// was found.
pub fn referrer_policy_from_header(referrer_policy_header_value: &[u8]) -> Option<ReferrerPolicy> {
    // Each token keeps its whitespace, and then only HTTP tab and space are
    // trimmed from it. Empty tokens are skipped, as SPLIT_WANT_NONEMPTY does.
    referrer_policy_header_value
        .split(|&byte| byte == b',')
        .filter(|token| !token.is_empty())
        .rev()
        .find_map(|token| {
            let lowered = trim_lws(token).to_ascii_lowercase();
            TOKEN_TO_REFERRER_POLICY
                .iter()
                .find(|(name, _)| *name == lowered.as_slice())
                .map(|(_, policy)| *policy)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_known_values() {
        assert_eq!(
            referrer_policy_from_header(b"no-referrer"),
            Some(ReferrerPolicy::NoReferrer)
        );
        assert_eq!(
            referrer_policy_from_header(b"no-referrer-when-downgrade"),
            Some(ReferrerPolicy::ClearOnTransitionFromSecureToInsecure)
        );
        assert_eq!(
            referrer_policy_from_header(b"origin"),
            Some(ReferrerPolicy::Origin)
        );
        assert_eq!(
            referrer_policy_from_header(b"origin-when-cross-origin"),
            Some(ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin)
        );
        assert_eq!(
            referrer_policy_from_header(b"same-origin"),
            Some(ReferrerPolicy::ClearOnTransitionCrossOrigin)
        );
        assert_eq!(
            referrer_policy_from_header(b"strict-origin"),
            Some(ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure)
        );
        assert_eq!(
            referrer_policy_from_header(b"strict-origin-when-cross-origin"),
            Some(ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin)
        );
        assert_eq!(
            referrer_policy_from_header(b"unsafe-url"),
            Some(ReferrerPolicy::NeverClear)
        );
    }

    #[test]
    fn last_known_value_wins() {
        assert_eq!(
            referrer_policy_from_header(b"origin, strict-origin"),
            Some(ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure)
        );
        assert_eq!(
            referrer_policy_from_header(b"strict-origin, origin"),
            Some(ReferrerPolicy::Origin)
        );
    }

    #[test]
    fn unknown_values_are_ignored() {
        assert_eq!(
            referrer_policy_from_header(b"origin, bogus"),
            Some(ReferrerPolicy::Origin)
        );
        assert_eq!(referrer_policy_from_header(b"bogus"), None);
        assert_eq!(referrer_policy_from_header(b""), None);
        assert_eq!(referrer_policy_from_header(b",,"), None);
    }

    #[test]
    fn case_and_spaces_are_ignored() {
        assert_eq!(
            referrer_policy_from_header(b"  ORIGIN\t"),
            Some(ReferrerPolicy::Origin)
        );
        assert_eq!(
            referrer_policy_from_header(b"Strict-Origin-When-Cross-Origin"),
            Some(ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin)
        );
    }

    #[test]
    fn max_is_no_referrer() {
        assert_eq!(ReferrerPolicy::MAX, ReferrerPolicy::NoReferrer);
        assert_eq!(ReferrerPolicy::NoReferrer as u8, 7);
    }
}
