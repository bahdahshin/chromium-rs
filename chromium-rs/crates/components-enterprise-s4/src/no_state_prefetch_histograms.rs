// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/no_state_prefetch/browser/no_state_prefetch_histograms.h`
//! and `.cc`: the final status histograms of a prefetched page.
//!
//! The C++ class has no state, and writes to the process-wide UMA. Here the
//! samples go to the [`Histograms`] given to the class.

use chromium_base::metrics::Histograms;
use components_language_detection_s1::no_state_prefetch_final_status::FinalStatus;
use components_viz_s3::no_state_prefetch_origin::Origin;
use components_webapps_s1::no_state_prefetch_utils::compose_histogram_name;

/// `prerender::NoStatePrefetchHistograms`.
#[derive(Clone, Debug, Default)]
pub struct NoStatePrefetchHistograms {
    histograms: Histograms,
}

impl NoStatePrefetchHistograms {
    pub fn new(histograms: Histograms) -> Self {
        Self { histograms }
    }

    /// `GetHistogramPrefix`: the prefix of the histograms of an origin. The
    /// strings are persisted in logs, and match the PrerenderSource token.
    pub fn get_histogram_prefix(origin: Origin) -> &'static str {
        match origin {
            Origin::None => "none",
            Origin::LinkRelPrerenderSameDomain => "websame",
            Origin::LinkRelPrerenderCrossDomain => "webcross",
        }
    }

    /// `GetHistogramName`: the histogram `name` of an origin.
    fn get_histogram_name(origin: Origin, name: &str) -> String {
        compose_histogram_name(Self::get_histogram_prefix(origin), name)
    }

    /// `RecordFinalStatus`: records the status in the histogram of the origin,
    /// and in the histogram for all origins.
    pub fn record_final_status(&self, origin: Origin, final_status: FinalStatus) {
        let origin_name = Self::get_histogram_name(origin, "FinalStatus");
        self.histograms.record(&origin_name, final_status as i64);
        let all_name = compose_histogram_name("", "FinalStatus");
        self.histograms.record(&all_name, final_status as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_and_samples() {
        let histograms = Histograms::default();
        let recorder = NoStatePrefetchHistograms::new(histograms.clone());
        recorder.record_final_status(Origin::LinkRelPrerenderSameDomain, FinalStatus::Used);
        recorder.record_final_status(Origin::None, FinalStatus::Evicted);

        assert_eq!(
            "none",
            NoStatePrefetchHistograms::get_histogram_prefix(Origin::None)
        );
        assert_eq!(
            "websame",
            NoStatePrefetchHistograms::get_histogram_prefix(Origin::LinkRelPrerenderSameDomain)
        );
        assert_eq!(
            "webcross",
            NoStatePrefetchHistograms::get_histogram_prefix(Origin::LinkRelPrerenderCrossDomain)
        );
        assert_eq!(
            2,
            histograms.total(&compose_histogram_name("", "FinalStatus"))
        );
        assert_eq!(
            1,
            histograms.count(
                &compose_histogram_name("", "FinalStatus"),
                FinalStatus::Used as i64
            )
        );
    }
}
