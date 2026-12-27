// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_entry_builder_base.{h,cc}`.
//!
//! The C++ class is a base class with protected members. Here other builders
//! own it, so those members are public.

use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use services_metrics_s1::ukm_source_id::{SourceId, SourceIdObj};

use super::ukm_recorder::UkmRecorder;

/// `ukm::internal::UkmEntryBuilderBase`.
#[derive(Debug)]
pub struct UkmEntryBuilderBase {
    entry: Option<Box<UkmEntry>>,
}

impl UkmEntryBuilderBase {
    /// `UkmEntryBuilderBase(SourceId, uint64_t)`.
    pub fn new(source_id: SourceId, event_hash: u64) -> Self {
        Self {
            entry: Some(Box::new(UkmEntry {
                source_id,
                event_hash,
                ..UkmEntry::default()
            })),
        }
    }

    /// `UkmEntryBuilderBase(SourceIdObj, uint64_t)`.
    pub fn from_source_id_obj(source_id: SourceIdObj, event_hash: u64) -> Self {
        Self::new(source_id.to_int64(), event_hash)
    }

    /// `SetMetricInternal`: adds a metric, or replaces its value. Does nothing
    /// after the entry has been recorded or taken.
    pub fn set_metric_internal(&mut self, metric_hash: u64, value: i64) {
        if let Some(entry) = &mut self.entry {
            entry.metrics.insert(metric_hash, value);
        }
    }

    /// `Record`: records the complete entry. Without a recorder the entry is
    /// discarded. The entry is used up, so further calls do nothing.
    pub fn record(&mut self, recorder: Option<&dyn UkmRecorder>) {
        if let (Some(entry), Some(recorder)) = (self.entry.take(), recorder) {
            recorder.add_entry(entry);
        }
    }

    /// `GetEntryForTesting`: a copy of the entry.
    pub fn get_entry_for_testing(&self) -> Option<Box<UkmEntry>> {
        self.entry.clone()
    }

    /// `TakeEntry`: gives the entry away.
    pub fn take_entry(&mut self) -> Option<Box<UkmEntry>> {
        self.entry.take()
    }
}
