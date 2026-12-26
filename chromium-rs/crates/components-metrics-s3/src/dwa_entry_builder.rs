// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/dwa/dwa_entry_builder_base.{h,cc}` and
//! `components/metrics/dwa/dwa_entry_builder.{h,cc}`: the builder that makes a
//! [`DwaEntry`] and records it.
//!
//! The C++ `SetContent` keeps the registry-controlled domain of the content URL,
//! which it gets from `net::registry_controlled_domains`. Here the public suffix
//! list is the argument `graph`, which the caller gives. The C++ uses the list
//! that Chromium is built with.

use chromium_mojom::components::metrics::dwa::mojom::dwa_interface::DwaEntry;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_url, PrivateRegistryFilter, SuffixSet,
};
use url_parse_s1::{gurl, Url};

use crate::dwa_recorder::DwaRecorder;
use crate::histogram_encoder::MetricNameHasher;

/// Builds one [`DwaEntry`] for an event, and records it in a [`DwaRecorder`].
pub struct DwaEntryBuilder {
    entry: DwaEntry,
}

impl DwaEntryBuilder {
    /// Starts an entry for the event named `event_name`. The C++
    /// `DwaEntryBuilderBase` hashes the name with `base::HashMetricName`.
    pub fn new(event_name: &str, hasher: &dyn MetricNameHasher) -> Self {
        Self {
            entry: DwaEntry {
                event_hash: hasher.hash_metric_name(event_name),
                content_hash: 0,
                studies_of_interest: Default::default(),
                metrics: Default::default(),
            },
        }
    }

    /// Sets the content of the entry. The content is a URL, and the hash is of
    /// its registry-controlled domain. A URL that does not parse gives the
    /// hash of the empty string.
    pub fn set_content(
        &mut self,
        content: &str,
        hasher: &dyn MetricNameHasher,
        graph: &dyn SuffixSet,
    ) {
        let url = gurl(content);
        let domain = get_domain_and_registry_for_url(
            &Url::default(),
            graph,
            &url,
            PrivateRegistryFilter::IncludePrivateRegistries,
        );
        self.entry.content_hash = hasher.hash_metric_name(&domain);
    }

    /// Sets the value of a metric. A metric that is set twice keeps the last
    /// value, as the C++ `insert_or_assign` does.
    pub fn set_metric(&mut self, metric_name: &str, value: i64, hasher: &dyn MetricNameHasher) {
        self.entry
            .metrics
            .insert(hasher.hash_metric_name(metric_name), value);
    }

    /// Adds a field trial whose group is recorded with the entry.
    pub fn add_to_studies_of_interest(&mut self, study_name: &str) {
        self.entry
            .studies_of_interest
            .insert(study_name.to_string(), true);
    }

    /// Records the entry in `recorder`. Without a recorder the entry is dropped,
    /// as the C++ `Record(nullptr)` does.
    pub fn record(self, recorder: Option<&mut DwaRecorder>) {
        if let Some(recorder) = recorder {
            recorder.add_entry(self.entry);
        }
    }
}
