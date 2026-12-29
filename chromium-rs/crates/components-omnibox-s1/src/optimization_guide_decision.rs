// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/optimization_guide_decision.h`
//! and `.cc`.
//!
//! Differences from the C++:
//! - `base::EnumSet<OptimizationType>` is a `BTreeSet`, and `base::flat_map` is
//!   a `BTreeMap`. Both keep their keys in order.
//! - The `base::OnceCallback` and `base::RepeatingCallback` are boxed and
//!   reference-counted closures.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_proto::components::optimization_guide::proto::hints::OptimizationType;
use url_s2::gurl::GURL;

use crate::optimization_metadata::OptimizationMetadata;

/// `OptimizationGuideDecision`: the decision made by the optimization guide.
///
/// Keep in sync with `OptimizationGuideOptimizationGuideDecision` in enums.xml.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OptimizationGuideDecision {
    /// The necessary information to make the decision is not yet available.
    #[default]
    Unknown,
    /// The necessary information to make the decision is available and the
    /// decision is affirmative.
    True,
    /// The necessary information to make the decision is available and the
    /// decision is negative.
    False,
}

impl OptimizationGuideDecision {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::False;
}

/// `OptimizationTypeDecision`: the types of decisions that can be made for an
/// optimization type.
///
/// Keep in sync with `OptimizationGuideOptimizationTypeDecision` in enums.xml.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OptimizationTypeDecision {
    #[default]
    Unknown = 0,
    /// The optimization type was allowed for the page load by an optimization
    /// filter for the type.
    AllowedByOptimizationFilter = 1,
    /// The optimization type was not allowed for the page load by an
    /// optimization filter for the type.
    NotAllowedByOptimizationFilter = 2,
    /// An optimization filter for that type was on the device but was not loaded
    /// in time to make a decision. There is no guarantee that had the filter been
    /// loaded that the page load would have been allowed for the optimization
    /// type.
    HadOptimizationFilterButNotLoadedInTime = 3,
    /// The optimization type was allowed for the page load based on a hint.
    AllowedByHint = 4,
    /// A hint that matched the page load was present but the optimization type
    /// was not allowed to be applied.
    NotAllowedByHint = 5,
    /// A hint was available but there was not a page hint within that hint that
    /// matched the page load.
    NoMatchingPageHint = 6,
    /// A hint that matched the page load was on the device but was not loaded in
    /// time to make a decision. There is no guarantee that had the hint been
    /// loaded that the page load would have been allowed for the optimization
    /// type.
    HadHintButNotLoadedInTime = 7,
    /// No hints were available in the cache that matched the page load.
    NoHintAvailable = 8,
    /// The OptimizationGuideDecider was not initialized yet.
    DeciderNotInitialized = 9,
    /// A fetch to get the hint for the page load from the remote Optimization
    /// Guide Service was started, but was not available in time to make a
    /// decision.
    HintFetchStartedButNotAvailableInTime = 10,
    /// A fetch to get the hint for the page load from the remote Optimization
    /// Guide Service was started, but requested optimization type was not
    /// registered.
    RequestedUnregisteredType = 11,
    /// A fetch to get the hint for the page load from the remote Optimization
    /// Guide Service was started, but requested URL was invalid.
    InvalidUrl = 12,
}

impl OptimizationTypeDecision {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::InvalidUrl;
}

/// `OptimizationTypeSet`: `base::EnumSet<proto::OptimizationType>`.
pub type OptimizationTypeSet = BTreeSet<OptimizationType>;

/// `OptimizationGuideDecisionCallback`: `base::OnceCallback<void(decision,
/// const OptimizationMetadata&)>`.
pub type OptimizationGuideDecisionCallback =
    Box<dyn FnOnce(OptimizationGuideDecision, &OptimizationMetadata)>;

/// `OptimizationGuideDecisionWithMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptimizationGuideDecisionWithMetadata {
    /// The decision made by the optimization guide.
    pub decision: OptimizationGuideDecision,
    /// The metadata for the optimization type, if applicable.
    pub metadata: OptimizationMetadata,
}

/// `OnDemandOptimizationGuideDecisionRepeatingCallback`: a
/// `base::RepeatingCallback` is an `Rc` closure.
pub type OnDemandOptimizationGuideDecisionRepeatingCallback =
    Rc<dyn Fn(&GURL, &BTreeMap<OptimizationType, OptimizationGuideDecisionWithMetadata>)>;

/// `GetStringForOptimizationGuideDecision()`: a debug string for the decision.
pub fn get_string_for_optimization_guide_decision(
    decision: OptimizationGuideDecision,
) -> &'static str {
    match decision {
        OptimizationGuideDecision::Unknown => "Unknown",
        OptimizationGuideDecision::True => "True",
        OptimizationGuideDecision::False => "False",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_strings() {
        assert_eq!(
            "Unknown",
            get_string_for_optimization_guide_decision(OptimizationGuideDecision::Unknown)
        );
        assert_eq!(
            "True",
            get_string_for_optimization_guide_decision(OptimizationGuideDecision::True)
        );
        assert_eq!(
            "False",
            get_string_for_optimization_guide_decision(OptimizationGuideDecision::False)
        );
    }

    #[test]
    fn max_values_are_the_last_ones() {
        assert_eq!(
            OptimizationGuideDecision::False,
            OptimizationGuideDecision::MAX_VALUE
        );
        assert_eq!(12, OptimizationTypeDecision::MAX_VALUE as i32);
    }
}
