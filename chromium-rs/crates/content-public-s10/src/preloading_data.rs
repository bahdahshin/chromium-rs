// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/preloading_data.h`.

use std::rc::{Rc, Weak};

use content_public_s1::preloading::{
    PreloadingEligibility, PreloadingFailureReason, PreloadingHoldbackStatus, PreloadingPredictor,
    PreloadingTriggeringOutcome, PreloadingType,
};
use content_public_s2::navigation_handle::NavigationHandle;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// `content::PreloadingURLMatchCallback`.
pub type PreloadingURLMatchCallback = Rc<dyn Fn(&GURL) -> bool>;
/// `content::PredictorDomainCallback`.
pub type PredictorDomainCallback = Rc<dyn Fn(&dyn NavigationHandle) -> bool>;

/// `content::PreloadingAttempt`.
pub trait PreloadingAttempt {
    /// `SetEligibility(eligibility)`.
    fn set_eligibility(&self, eligibility: PreloadingEligibility);
    /// `ShouldHoldback()`.
    fn should_holdback(&self) -> bool;
    /// `SetHoldbackStatus(holdback_status)`.
    fn set_holdback_status(&self, holdback_status: PreloadingHoldbackStatus);
    /// `SetTriggeringOutcome(triggering_outcome)`.
    fn set_triggering_outcome(&self, triggering_outcome: PreloadingTriggeringOutcome);
    /// `SetFailureReason(failure_reason)`.
    fn set_failure_reason(&self, failure_reason: PreloadingFailureReason);
    /// `GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<dyn PreloadingAttempt>;
}

/// `content::PreloadingData`. The static accessors are `GetOrCreateForWebContents`,
/// `GetForWebContents`, and `GetSameURLMatcher`, which are associated functions
/// of the embedder.
pub trait PreloadingData {
    /// `content::WebContents`.
    type WebContents: ?Sized;

    /// `GetOrCreateForWebContents(web_contents)`.
    fn get_or_create_for_web_contents(
        web_contents: &Self::WebContents,
    ) -> Rc<dyn PreloadingData<WebContents = Self::WebContents>>
    where
        Self: Sized;
    /// `GetForWebContents(web_contents)`.
    fn get_for_web_contents(
        web_contents: &Self::WebContents,
    ) -> Option<Rc<dyn PreloadingData<WebContents = Self::WebContents>>>
    where
        Self: Sized;
    /// `GetSameURLMatcher(destination_url)`: a matcher for the exact URL.
    fn get_same_url_matcher(destination_url: &GURL) -> PreloadingURLMatchCallback
    where
        Self: Sized;
    /// `AddPreloadingAttempt(predictor, type, url_match_predicate, source_id)`.
    fn add_preloading_attempt(
        &self,
        predictor: PreloadingPredictor,
        preloading_type: PreloadingType,
        url_match_predicate: PreloadingURLMatchCallback,
        triggering_primary_page_source_id: SourceId,
    ) -> Option<Rc<dyn PreloadingAttempt>>;
    /// `AddPreloadingPrediction(predictor, confidence, url_match_predicate, source_id)`.
    fn add_preloading_prediction(
        &self,
        predictor: PreloadingPredictor,
        confidence: i32,
        url_match_predicate: PreloadingURLMatchCallback,
        triggering_primary_page_source_id: SourceId,
    );
    /// `SetIsNavigationInDomainCallback(predictor, callback)`.
    fn set_is_navigation_in_domain_callback(
        &self,
        predictor: PreloadingPredictor,
        is_navigation_in_domain_callback: PredictorDomainCallback,
    );
    /// `HasSpeculationRulesPrerender()`.
    fn has_speculation_rules_prerender(&self) -> bool;
}
