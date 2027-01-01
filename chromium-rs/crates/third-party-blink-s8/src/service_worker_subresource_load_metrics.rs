// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/service_worker/service_worker_subresource_load_metrics.h`.
//!
//! The header has only the struct, whose fields are all public.

use chromium_base::time::TimeDelta;

/// `blink::ServiceWorkerSubresourceLoadMetrics`: how the subresources of a page
/// were handled by a service worker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceWorkerSubresourceLoadMetrics {
    pub image_handled: bool,
    pub image_fallback: bool,
    pub css_handled: bool,
    pub css_fallback: bool,
    pub script_handled: bool,
    pub script_fallback: bool,
    pub font_handled: bool,
    pub font_fallback: bool,
    pub raw_handled: bool,
    pub raw_fallback: bool,
    pub svg_handled: bool,
    pub svg_fallback: bool,
    pub xsl_handled: bool,
    pub xsl_fallback: bool,
    pub link_prefetch_handled: bool,
    pub link_prefetch_fallback: bool,
    pub text_track_handled: bool,
    pub text_track_fallback: bool,
    pub audio_handled: bool,
    pub audio_fallback: bool,
    pub video_handled: bool,
    pub video_fallback: bool,
    pub manifest_handled: bool,
    pub manifest_fallback: bool,
    pub speculation_rules_handled: bool,
    pub speculation_rules_fallback: bool,
    pub mock_handled: bool,
    pub mock_fallback: bool,
    pub dictionary_handled: bool,
    pub dictionary_fallback: bool,
    pub matched_network_router_source_count: u32,
    pub matched_fetch_event_router_source_count: u32,
    pub matched_cache_router_source_count: u32,
    pub matched_race_network_and_fetch_router_source_count: u32,
    pub matched_race_network_and_cache_router_source_count: u32,
    pub total_router_evaluation_time_for_subresources: TimeDelta,
    pub total_cache_lookup_time_for_subresources: TimeDelta,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_handled_subresources() {
        let metrics = ServiceWorkerSubresourceLoadMetrics::default();
        assert!(!metrics.image_handled);
        assert!(!metrics.dictionary_fallback);
        assert_eq!(metrics.matched_network_router_source_count, 0);
        assert_eq!(
            metrics.total_cache_lookup_time_for_subresources,
            TimeDelta::default()
        );
    }

    #[test]
    fn equal_values_compare_equal() {
        let a = ServiceWorkerSubresourceLoadMetrics {
            script_handled: true,
            ..Default::default()
        };
        let b = a;
        assert_eq!(a, b);
        assert_ne!(a, ServiceWorkerSubresourceLoadMetrics::default());
    }
}
