// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/dwa/dwa_entry_builder_base.{h,cc}`.
//!
//! The C++ base class owns a `DwaEntryPtr` that `Record()` hands to the
//! recorder and then empties. Here the entry is an `Option`, which is `None`
//! after [`DwaEntryBuilderBase::record`]. The setters do nothing once the entry
//! has been recorded.
//!
//! The C++ `SanitizeContent()` uses the built-in public suffix list. Here the
//! caller passes the list as a [`SuffixSet`] and the URL functions as a
//! [`UrlFunctions`].

use std::collections::BTreeMap;

use chromium_mojom::components::metrics::dwa::mojom::dwa_interface::DwaEntry;
use components_metrics_s3::dwa_recorder::DwaRecorder;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter, SuffixSet,
};
use url_parse_s1::gurl;
use url_s2::url_util::UrlFunctions;

/// An internal base class for the generated DwaEntry builder objects and the
/// DwaEntryBuilder class. Use it only through those builders.
#[derive(Debug)]
pub struct DwaEntryBuilderBase {
    entry: Option<DwaEntry>,
}

impl DwaEntryBuilderBase {
    /// `DwaEntryBuilderBase(uint64_t event_hash)`.
    pub fn new(event_hash: u64) -> Self {
        Self {
            entry: Some(DwaEntry {
                event_hash,
                content_hash: 0,
                studies_of_interest: BTreeMap::new(),
                metrics: BTreeMap::new(),
            }),
        }
    }

    /// `SetContentInternal`: sets the content to the entry, as a hash.
    pub fn set_content_internal(&mut self, content_hash: u64) {
        if let Some(entry) = self.entry.as_mut() {
            entry.content_hash = content_hash;
        }
    }

    /// `SetMetricInternal`: adds a metric, a hash and a value. A metric with
    /// the same hash is replaced.
    pub fn set_metric_internal(&mut self, metric_hash: u64, value: i64) {
        if let Some(entry) = self.entry.as_mut() {
            entry.metrics.insert(metric_hash, value);
        }
    }

    /// `AddToStudiesOfInterestInternal`: adds a study name to the set of
    /// studies of interest. The value is always `true`.
    pub fn add_to_studies_of_interest_internal(&mut self, study_name: &str) {
        if let Some(entry) = self.entry.as_mut() {
            entry
                .studies_of_interest
                .insert(study_name.to_owned(), true);
        }
    }

    /// `Record(DwaRecorder*)`. Records the complete entry into `recorder`. If
    /// `recorder` is `None`, the entry is discarded. The entry is used up by
    /// this call, so later calls do nothing.
    pub fn record(&mut self, recorder: Option<&mut DwaRecorder>) {
        if let (Some(recorder), Some(entry)) = (recorder, self.entry.take()) {
            recorder.add_entry(entry);
        }
    }

    /// `GetEntryForTesting()`: the entry, or `None` once it has been recorded.
    pub fn get_entry_for_testing(&self) -> Option<&DwaEntry> {
        self.entry.as_ref()
    }

    /// `SanitizeContent(std::string_view)`. Sanitizes `content` and returns it
    /// as a string. For a URL, the eTLD+1 domain is returned. All content URLs
    /// logged by DWA are required to be eTLD+1.
    ///
    /// `graph` is the public suffix list that the C++ takes from the built-in
    /// data, and `deps` are the URL functions of the caller's `url` crate.
    pub fn sanitize_content<D: UrlFunctions>(
        deps: &D,
        graph: &dyn SuffixSet,
        content: &str,
    ) -> String {
        // `GURL(content)` is a parsed URL; `GetEtldPlusOne` then takes its host.
        let url = gurl(content);
        get_domain_and_registry_for_url(
            deps,
            graph,
            &url,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use url_parse_s1::Url;

    #[test]
    fn sanitize_content_returns_etld_plus_one() {
        let graph = RuleList::new(&["com"], &[]);
        assert_eq!(
            DwaEntryBuilderBase::sanitize_content(
                &Url::default(),
                &graph,
                "https://a.b.example.com/path?q=1"
            ),
            "example.com"
        );
    }

    #[test]
    fn record_without_recorder_discards_entry() {
        let mut builder = DwaEntryBuilderBase::new(7);
        builder.set_content_internal(9);
        builder.record(None);
        assert!(builder.get_entry_for_testing().is_none());
        // Later calls do nothing once the entry is used up.
        builder.set_metric_internal(1, 2);
        builder.add_to_studies_of_interest_internal("study");
        builder.record(None);
        assert!(builder.get_entry_for_testing().is_none());
    }

    #[test]
    fn setters_fill_entry() {
        let mut builder = DwaEntryBuilderBase::new(7);
        builder.set_content_internal(9);
        builder.set_metric_internal(1, 2);
        builder.set_metric_internal(1, 3);
        builder.add_to_studies_of_interest_internal("study");
        let entry = builder.get_entry_for_testing().expect("entry");
        assert_eq!(entry.event_hash, 7);
        assert_eq!(entry.content_hash, 9);
        assert_eq!(entry.metrics.get(&1), Some(&3));
        assert_eq!(entry.studies_of_interest.get("study"), Some(&true));
    }
}
