// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/history_clusters/core/cluster_metrics_utils.h` and `.cc`.

use chromium_base::metrics::Histograms;

/// `history_clusters::ScopedFilterClusterMetricsRecorder`: records whether a
/// cluster was filtered, under the reason, when it is dropped.
///
/// The C++ records to the global UMA system. Here the samples go to the
/// `Histograms` that the caller passes in.
#[must_use]
pub struct ScopedFilterClusterMetricsRecorder {
    /// Whether the cluster associated with this recorder was filtered.
    was_filtered: bool,
    /// The reason that the cluster was filtered. It must be one of the
    /// values of the patterned histogram in
    /// `tools/metrics/histograms/metadata/history/histograms.xml`.
    filtered_reason: String,
    histograms: Histograms,
}

impl ScopedFilterClusterMetricsRecorder {
    /// `ScopedFilterClusterMetricsRecorder(const std::string&)`.
    pub fn new(filtered_reason: &str, histograms: Histograms) -> Self {
        Self {
            was_filtered: false,
            filtered_reason: filtered_reason.to_owned(),
            histograms,
        }
    }

    /// `set_was_filtered()`.
    pub fn set_was_filtered(&mut self, was_filtered: bool) {
        self.was_filtered = was_filtered;
    }
}

impl Drop for ScopedFilterClusterMetricsRecorder {
    fn drop(&mut self) {
        // `base::UmaHistogramBoolean`: the boolean is recorded as 0 or 1.
        self.histograms.record(
            &format!(
                "History.Clusters.Backend.WasClusterFiltered.{}",
                self.filtered_reason
            ),
            i64::from(self.was_filtered),
        );
    }
}

/// `history_clusters::ClusterAction`. The values are those of the histogram
/// enum in `histograms.xml` and of the mojom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClusterAction {
    Deleted = 0,
    OpenedInTabGroup = 1,
    RelatedSearchClicked = 2,
    VisitClicked = 3,
}

/// `history_clusters::RelatedSearchAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RelatedSearchAction {
    Clicked = 0,
}

/// `history_clusters::VisitAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisitAction {
    Clicked = 0,
    Hidden = 1,
    Deleted = 2,
}

/// `history_clusters::VisitType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VisitType {
    Srp = 0,
    NonSrp = 1,
}

/// `history_clusters::ClusterActionToString()`.
pub fn cluster_action_to_string(action: ClusterAction) -> &'static str {
    match action {
        ClusterAction::Deleted => "Deleted",
        ClusterAction::OpenedInTabGroup => "OpenedInTabGroup",
        ClusterAction::RelatedSearchClicked => "RelatedSearchClicked",
        ClusterAction::VisitClicked => "VisitClicked",
    }
}

/// `history_clusters::VisitActionToString()`.
pub fn visit_action_to_string(action: VisitAction) -> &'static str {
    match action {
        VisitAction::Clicked => "Clicked",
        VisitAction::Hidden => "Hidden",
        VisitAction::Deleted => "Deleted",
    }
}

/// `history_clusters::VisitTypeToString()`.
pub fn visit_type_to_string(action: VisitType) -> &'static str {
    match action {
        VisitType::Srp => "SRP",
        VisitType::NonSrp => "nonSRP",
    }
}

/// `history_clusters::RelatedSearchActionToString()`.
pub fn related_search_action_to_string(action: RelatedSearchAction) -> &'static str {
    match action {
        RelatedSearchAction::Clicked => "Clicked",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_records_the_filtered_reason_when_dropped() {
        let histograms = Histograms::default();
        {
            let mut recorder =
                ScopedFilterClusterMetricsRecorder::new("Reason", histograms.clone());
            assert_eq!(
                histograms.total("History.Clusters.Backend.WasClusterFiltered.Reason"),
                0
            );
            recorder.set_was_filtered(true);
        }
        assert_eq!(
            histograms.samples("History.Clusters.Backend.WasClusterFiltered.Reason"),
            vec![1]
        );
    }

    #[test]
    fn recorder_records_false_by_default() {
        let histograms = Histograms::default();
        drop(ScopedFilterClusterMetricsRecorder::new(
            "Other",
            histograms.clone(),
        ));
        assert_eq!(
            histograms.samples("History.Clusters.Backend.WasClusterFiltered.Other"),
            vec![0]
        );
    }

    #[test]
    fn strings_match_the_histogram_names() {
        assert_eq!(
            cluster_action_to_string(ClusterAction::RelatedSearchClicked),
            "RelatedSearchClicked"
        );
        assert_eq!(visit_action_to_string(VisitAction::Hidden), "Hidden");
        assert_eq!(visit_type_to_string(VisitType::NonSrp), "nonSRP");
        assert_eq!(
            related_search_action_to_string(RelatedSearchAction::Clicked),
            "Clicked"
        );
    }
}
