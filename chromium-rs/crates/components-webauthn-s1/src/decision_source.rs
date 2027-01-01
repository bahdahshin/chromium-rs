// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/origin_gating/core/decision_source.{h,cc}`.

/// `origin_gating::DecisionSource`: which predicate reached a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DecisionSource {
    /// Predicate that allows if the origins in question are same-origin with
    /// each other. Not supported for `GateableEvent::kPageAction` events.
    AllowSameOrigin,
    /// Predicate that allows if the destination is a valid localhost URL with an
    /// http or https scheme.
    AllowHttpLocalhost,
    /// Predicate that allows if the destination is about:blank.
    AllowAboutBlank,
    /// Predicate that allows if the user has already confirmed the origin in
    /// question.
    CacheWithUserConfirmation,
    /// Predicate that allows if the origin is already present in the cache and
    /// the delegate does not require user confirmation for that origin.
    CacheWithoutUserConfirmation,
    /// Evaluates the destination against an enterprise policy allow/blocklist.
    /// The delegate provides the embedder-specific logic via
    /// `Delegate::EvaluateEnterprisePolicy`.
    EnterprisePolicy,
    /// Predicate that blocks if the destination's host is an IP address, unless
    /// it is a loopback/localhost IP address.
    ForbidNonLocalhostIpAddress,
    /// Predicate that blocks if the destination is invalid or its scheme is not
    /// https, unless the destination is localhost.
    RequireHttpsOrLocalhost,
    /// Predicate that blocks if the destination is invalid or its scheme is
    /// neither https nor http.
    RequireHttpsOrHttp,
    /// Predicate that evaluates the destination against the task policy
    /// configuration and blocks if blocked, otherwise returns no decision.
    BlockByTaskPolicyConfig,
    /// Predicate that evaluates the destination against the task policy
    /// configuration and allows if allowed, otherwise returns no decision.
    AllowByTaskPolicyConfig,
    /// No decision was reached before the OriginGating framework ran out of
    /// predicates to run.
    NoVerdict,
}

/// `DecisionSourceToString`: the name of the source, as in the C++ strings.
pub fn decision_source_to_string(source: DecisionSource) -> &'static str {
    match source {
        DecisionSource::AllowSameOrigin => "AllowSameOrigin",
        DecisionSource::AllowHttpLocalhost => "AllowHttpLocalhost",
        DecisionSource::AllowAboutBlank => "AllowAboutBlank",
        DecisionSource::CacheWithUserConfirmation => "CacheWithUserConfirmation",
        DecisionSource::CacheWithoutUserConfirmation => "CacheWithoutUserConfirmation",
        DecisionSource::EnterprisePolicy => "EnterprisePolicy",
        DecisionSource::ForbidNonLocalhostIpAddress => "ForbidNonLocalhostIpAddress",
        DecisionSource::RequireHttpsOrLocalhost => "RequireHttpsOrLocalhost",
        DecisionSource::RequireHttpsOrHttp => "RequireHttpsOrHttp",
        DecisionSource::BlockByTaskPolicyConfig => "BlockByTaskPolicyConfig",
        DecisionSource::AllowByTaskPolicyConfig => "AllowByTaskPolicyConfig",
        DecisionSource::NoVerdict => "NoVerdict",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_every_source() {
        let all = [
            (DecisionSource::AllowSameOrigin, "AllowSameOrigin"),
            (DecisionSource::AllowHttpLocalhost, "AllowHttpLocalhost"),
            (DecisionSource::AllowAboutBlank, "AllowAboutBlank"),
            (
                DecisionSource::CacheWithUserConfirmation,
                "CacheWithUserConfirmation",
            ),
            (
                DecisionSource::CacheWithoutUserConfirmation,
                "CacheWithoutUserConfirmation",
            ),
            (DecisionSource::EnterprisePolicy, "EnterprisePolicy"),
            (
                DecisionSource::ForbidNonLocalhostIpAddress,
                "ForbidNonLocalhostIpAddress",
            ),
            (
                DecisionSource::RequireHttpsOrLocalhost,
                "RequireHttpsOrLocalhost",
            ),
            (DecisionSource::RequireHttpsOrHttp, "RequireHttpsOrHttp"),
            (
                DecisionSource::BlockByTaskPolicyConfig,
                "BlockByTaskPolicyConfig",
            ),
            (
                DecisionSource::AllowByTaskPolicyConfig,
                "AllowByTaskPolicyConfig",
            ),
            (DecisionSource::NoVerdict, "NoVerdict"),
        ];
        for (source, name) in all {
            assert_eq!(decision_source_to_string(source), name);
        }
    }
}
