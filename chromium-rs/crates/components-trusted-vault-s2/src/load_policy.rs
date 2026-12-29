// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/load_policy.h` and `.cc`.

/// `LoadPolicy`. The values are in order of restrictiveness, so the derived
/// order is the C++ `operator<` of the enum class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LoadPolicy {
    /// Policy for resources that are specifically allowed by the filter. Should
    /// be treated the same as `Allow`.
    ExplicitlyAllow,
    Allow,
    /// Policy for disallowed resources when the filter is running in dry run
    /// mode.
    WouldDisallow,
    Disallow,
}

/// `MoreRestrictiveLoadPolicy`: the more restrictive of the two policies.
pub fn more_restrictive_load_policy(a: LoadPolicy, b: LoadPolicy) -> LoadPolicy {
    a.max(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_restrictive_load_policy_test() {
        assert_eq!(
            more_restrictive_load_policy(LoadPolicy::Disallow, LoadPolicy::WouldDisallow),
            LoadPolicy::Disallow
        );
        assert_eq!(
            more_restrictive_load_policy(LoadPolicy::Disallow, LoadPolicy::Allow),
            LoadPolicy::Disallow
        );
        assert_eq!(
            more_restrictive_load_policy(LoadPolicy::WouldDisallow, LoadPolicy::Allow),
            LoadPolicy::WouldDisallow
        );
    }
}
