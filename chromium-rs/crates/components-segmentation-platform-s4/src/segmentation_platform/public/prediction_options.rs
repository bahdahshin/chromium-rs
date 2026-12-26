// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/prediction_options.{h,cc}`.

/// `PredictionOptions`: options for the `SegmentationPlatformService` APIs.
///
/// The C++ constructor has default arguments. Rust has none, so
/// [`PredictionOptions::new`] takes all three, and `Default` gives the C++
/// default of all `false`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PredictionOptions {
    /// Set to true if the execution results can be reused for future API
    /// calls to fetch cached results.
    pub can_update_cache_for_future_requests: bool,
    /// Set to true if on demand execution is to be done.
    pub on_demand_execution: bool,
    /// Set to true if the fallback case is allowed. For example, with
    /// `can_fallback_to_cache` for the on demand option, returning a result
    /// from the cache is allowed. With `can_fallback_to_execution` for the
    /// cached option, executing the model is allowed.
    pub fallback_allowed: bool,
}

impl PredictionOptions {
    /// The C++ `explicit PredictionOptions(bool, bool, bool)` constructor.
    pub fn new(
        on_demand_execution: bool,
        can_update_cache_for_future_requests: bool,
        fallback_allowed: bool,
    ) -> Self {
        PredictionOptions {
            can_update_cache_for_future_requests,
            on_demand_execution,
            fallback_allowed,
        }
    }

    /// `ForCached`: gets cached results. With `can_fallback_to_execution`, the
    /// service tries executing the model when no cached result is available.
    /// `can_update_cache_for_future_requests` is true, so a successful
    /// execution updates the cached results.
    pub fn for_cached(can_fallback_to_execution: bool) -> Self {
        PredictionOptions::new(false, true, can_fallback_to_execution)
    }

    /// `ForOnDemand`: gets results by executing the model on demand. With
    /// `can_fallback_to_cache`, the service returns cached results when the
    /// execution gives no results.
    pub fn for_on_demand(can_fallback_to_cache: bool) -> Self {
        PredictionOptions::new(true, false, can_fallback_to_cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_all_false() {
        let options = PredictionOptions::default();
        assert!(!options.can_update_cache_for_future_requests);
        assert!(!options.on_demand_execution);
        assert!(!options.fallback_allowed);
    }

    #[test]
    fn for_cached_updates_cache_and_not_on_demand() {
        let options = PredictionOptions::for_cached(true);
        assert!(options.can_update_cache_for_future_requests);
        assert!(!options.on_demand_execution);
        assert!(options.fallback_allowed);
        assert!(!PredictionOptions::for_cached(false).fallback_allowed);
    }

    #[test]
    fn for_on_demand_does_not_update_cache() {
        let options = PredictionOptions::for_on_demand(true);
        assert!(!options.can_update_cache_for_future_requests);
        assert!(options.on_demand_execution);
        assert!(options.fallback_allowed);
        assert!(!PredictionOptions::for_on_demand(false).fallback_allowed);
    }
}
