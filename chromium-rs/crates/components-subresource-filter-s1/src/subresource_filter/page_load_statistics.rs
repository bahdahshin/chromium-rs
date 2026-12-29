// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/content/browser/page_load_statistics.h`
//! and `.cc`.
//!
//! The C++ `base::UmaHistogram*` functions write to a global registry. Here the
//! samples go to the [`Histograms`] that the caller passes in. The sample values
//! are the ones that C++ records.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_mojom::components::subresource_filter::core::mojom::subresource_filter::{
    ActivationLevel, ActivationState, DocumentLoadStatistics,
};

/// `PageLoadStatistics`: aggregates the metrics of the documents of a page, and
/// logs them when the page load is complete.
pub struct PageLoadStatistics<'a> {
    activation_state: ActivationState,
    uma_filter_tag: &'a str,
    /// Statistics about subresource loads, aggregated across all frames of the
    /// current page.
    aggregated_document_statistics: DocumentLoadStatistics,
}

impl<'a> PageLoadStatistics<'a> {
    /// Constructs the statistics of a page with the activation `state`. The
    /// histogram names start with `uma_filter_tag`.
    pub fn new(state: &ActivationState, uma_filter_tag: &'a str) -> Self {
        Self {
            activation_state: state.clone(),
            uma_filter_tag,
            aggregated_document_statistics: DocumentLoadStatistics::default(),
        }
    }

    /// `OnDocumentLoadStatistics`: adds the statistics of one document.
    /// Overflow wraps, as in the C++ 32-bit additions, which the C++ calls
    /// negligible.
    pub fn on_document_load_statistics(&mut self, statistics: &DocumentLoadStatistics) {
        let aggregated = &mut self.aggregated_document_statistics;
        aggregated.num_loads_total = aggregated
            .num_loads_total
            .wrapping_add(statistics.num_loads_total);
        aggregated.num_loads_evaluated = aggregated
            .num_loads_evaluated
            .wrapping_add(statistics.num_loads_evaluated);
        aggregated.num_loads_matching_rules = aggregated
            .num_loads_matching_rules
            .wrapping_add(statistics.num_loads_matching_rules);
        aggregated.num_loads_disallowed = aggregated
            .num_loads_disallowed
            .wrapping_add(statistics.num_loads_disallowed);
        aggregated.evaluation_total_wall_duration += statistics.evaluation_total_wall_duration;
        aggregated.evaluation_total_cpu_duration += statistics.evaluation_total_cpu_duration;
    }

    /// `OnDidFinishLoad`: records the aggregated metrics to `histograms`. Only
    /// collects incognito-specific metrics when `record_incognito_metrics` is
    /// true.
    ///
    /// # Panics
    ///
    /// Panics if `measure_performance` is set while the activation level is
    /// disabled, as the C++ CHECK does.
    pub fn on_did_finish_load(&self, histograms: &Histograms, record_incognito_metrics: bool) {
        let tag = self.uma_filter_tag;
        let aggregated = &self.aggregated_document_statistics;
        if self.activation_state.activation_level != ActivationLevel::kDisabled {
            if record_incognito_metrics {
                counts_1000(
                    histograms,
                    &format!("{tag}.PageLoad.NumSubresourceLoads.Total.Incognito"),
                    aggregated.num_loads_total,
                );
                counts_1000(
                    histograms,
                    &format!("{tag}.PageLoad.NumSubresourceLoads.Evaluated.Incognito"),
                    aggregated.num_loads_evaluated,
                );
                counts_1000(
                    histograms,
                    &format!("{tag}.PageLoad.NumSubresourceLoads.MatchedRules.Incognito"),
                    aggregated.num_loads_matching_rules,
                );
                counts_1000(
                    histograms,
                    &format!("{tag}.PageLoad.NumSubresourceLoads.Disallowed.Incognito"),
                    aggregated.num_loads_disallowed,
                );
            }
            counts_1000(
                histograms,
                &format!("{tag}.PageLoad.NumSubresourceLoads.Total"),
                aggregated.num_loads_total,
            );
            counts_1000(
                histograms,
                &format!("{tag}.PageLoad.NumSubresourceLoads.Evaluated"),
                aggregated.num_loads_evaluated,
            );
            counts_1000(
                histograms,
                &format!("{tag}.PageLoad.NumSubresourceLoads.MatchedRules"),
                aggregated.num_loads_matching_rules,
            );
            counts_1000(
                histograms,
                &format!("{tag}.PageLoad.NumSubresourceLoads.Disallowed"),
                aggregated.num_loads_disallowed,
            );
        }
        if self.activation_state.measure_performance {
            assert!(
                self.activation_state.activation_level != ActivationLevel::kDisabled,
                "measure_performance requires an activation level"
            );
            if record_incognito_metrics {
                custom_times(
                    histograms,
                    &format!("{tag}.PageLoad.SubresourceEvaluation.TotalWallDuration.Incognito"),
                    aggregated.evaluation_total_wall_duration,
                );
                custom_times(
                    histograms,
                    &format!("{tag}.PageLoad.SubresourceEvaluation.TotalCPUDuration.Incognito"),
                    aggregated.evaluation_total_cpu_duration,
                );
            }
            custom_times(
                histograms,
                &format!("{tag}.PageLoad.SubresourceEvaluation.TotalWallDuration"),
                aggregated.evaluation_total_wall_duration,
            );
            custom_times(
                histograms,
                &format!("{tag}.PageLoad.SubresourceEvaluation.TotalCPUDuration"),
                aggregated.evaluation_total_cpu_duration,
            );
        }
        // Theoretically, the evaluation durations would be zero when the
        // measurement is off. The C++ does not CHECK that, because the renderer
        // and the browser can get out of sync (crbug.com/372883698), so this does
        // not check it either.
    }
}

/// `base::UmaHistogramCounts1000`: the sample as an int.
fn counts_1000(histograms: &Histograms, name: &str, sample: i32) {
    histograms.record(name, i64::from(sample));
}

/// `base::UmaHistogramCustomTimes` with 50 buckets: the sample in milliseconds,
/// saturated to 32 bits.
fn custom_times(histograms: &Histograms, name: &str, sample: TimeDelta) {
    let millis = sample.in_millis();
    let saturated = i32::try_from(millis).unwrap_or(if millis < 0 { i32::MIN } else { i32::MAX });
    histograms.record(name, i64::from(saturated));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(level: ActivationLevel, measure: bool) -> ActivationState {
        ActivationState {
            activation_level: level,
            measure_performance: measure,
            ..ActivationState::default()
        }
    }

    #[test]
    fn aggregates_and_records_counts() {
        let histograms = Histograms::default();
        let mut stats = PageLoadStatistics::new(&state(ActivationLevel::kEnabled, false), "Tag");
        let document = DocumentLoadStatistics {
            num_loads_total: 3,
            num_loads_evaluated: 2,
            num_loads_matching_rules: 1,
            num_loads_disallowed: 1,
            ..DocumentLoadStatistics::default()
        };
        stats.on_document_load_statistics(&document);
        stats.on_document_load_statistics(&document);
        stats.on_did_finish_load(&histograms, true);
        assert_eq!(
            vec![6],
            histograms.samples("Tag.PageLoad.NumSubresourceLoads.Total")
        );
        assert_eq!(
            vec![4],
            histograms.samples("Tag.PageLoad.NumSubresourceLoads.Evaluated")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Tag.PageLoad.NumSubresourceLoads.MatchedRules")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Tag.PageLoad.NumSubresourceLoads.Disallowed")
        );
        assert_eq!(
            vec![6],
            histograms.samples("Tag.PageLoad.NumSubresourceLoads.Total.Incognito")
        );
        assert!(histograms
            .samples("Tag.PageLoad.SubresourceEvaluation.TotalWallDuration")
            .is_empty());
    }

    #[test]
    fn disabled_page_records_nothing_without_performance() {
        let histograms = Histograms::default();
        let stats = PageLoadStatistics::new(&state(ActivationLevel::kDisabled, false), "Tag");
        stats.on_did_finish_load(&histograms, true);
        assert_eq!(
            0,
            histograms.total("Tag.PageLoad.NumSubresourceLoads.Total")
        );
    }

    #[test]
    fn records_performance_in_milliseconds() {
        let histograms = Histograms::default();
        let mut stats = PageLoadStatistics::new(&state(ActivationLevel::kDryRun, true), "Tag");
        stats.on_document_load_statistics(&DocumentLoadStatistics {
            evaluation_total_wall_duration: TimeDelta::from_millis(7),
            evaluation_total_cpu_duration: TimeDelta::from_millis(2),
            ..DocumentLoadStatistics::default()
        });
        stats.on_did_finish_load(&histograms, false);
        assert_eq!(
            vec![7],
            histograms.samples("Tag.PageLoad.SubresourceEvaluation.TotalWallDuration")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Tag.PageLoad.SubresourceEvaluation.TotalCPUDuration")
        );
    }
}
