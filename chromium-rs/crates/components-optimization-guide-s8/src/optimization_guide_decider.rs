// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/optimization_guide/core/hints/optimization_guide_decider.h`.
//!
//! `OptimizationGuideDecider` is an interface with only pure virtual methods,
//! so it is a trait. The C++ friend classes that may call
//! `CanApplyOptimizationOnDemand` cannot be written in Rust. The method is
//! public here, and the callers in other crates must be reviewed against that
//! list.
//!
//! The two C++ overloads of `CanApplyOptimization` are two methods here:
//! [`OptimizationGuideDecider::can_apply_optimization`] takes a callback, and
//! [`OptimizationGuideDecider::can_apply_optimization_with_metadata`] returns
//! the decision.

use chromium_proto::components::optimization_guide::proto::common_types::RequestContext;
use chromium_proto::components::optimization_guide::proto::hints::{
    OptimizationType, RequestContextMetadata,
};
use components_omnibox_s1::optimization_guide_decision::{
    OnDemandOptimizationGuideDecisionRepeatingCallback, OptimizationGuideDecision,
    OptimizationGuideDecisionCallback, OptimizationTypeSet,
};
use components_omnibox_s1::optimization_metadata::OptimizationMetadata;
use url_s2::gurl::GURL;

/// `OptimizationGuideDecider`.
pub trait OptimizationGuideDecider {
    /// Registers the optimization types that are queried during the session.
    /// It is expected to be called after the browser has been initialized.
    ///
    /// Registering an optimization type causes its data to be fetched and cached
    /// on each page load.
    fn register_optimization_types(&self, optimization_types: OptimizationTypeSet);

    /// Calls `callback` with the decision for `url` and `optimization_type`,
    /// when enough information has been collected to make the decision.
    fn can_apply_optimization(
        &self,
        url: &GURL,
        optimization_type: OptimizationType,
        callback: OptimizationGuideDecisionCallback,
    );

    /// Returns whether `optimization_type` can be applied for `url`. This should
    /// only be called for main frame navigations or future main frame
    /// navigations. The metadata is written to `optimization_metadata` if it is
    /// given.
    fn can_apply_optimization_with_metadata(
        &self,
        url: &GURL,
        optimization_type: OptimizationType,
        optimization_metadata: Option<&mut OptimizationMetadata>,
    ) -> OptimizationGuideDecision;

    /// Calls `callback` with the decision for all types in
    /// `optimization_types` for each URL in `urls`, when enough information has
    /// been collected. `request_context` tells the request's permissions and
    /// accounting. Consumers must call [`Self::register_optimization_types`]
    /// once during the session before calling this method.
    fn can_apply_optimization_on_demand(
        &self,
        urls: &[GURL],
        optimization_types: OptimizationTypeSet,
        request_context: RequestContext,
        callback: OnDemandOptimizationGuideDecisionRepeatingCallback,
        request_context_metadata: Option<RequestContextMetadata>,
    );
}
