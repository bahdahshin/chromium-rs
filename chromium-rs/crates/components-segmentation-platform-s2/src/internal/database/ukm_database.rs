// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/ukm_database.{h,cc}`.

use std::collections::BTreeMap;

use chromium_base::time::Time;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use components_segmentation_platform_s1::internal::database::ukm_types::{
    CleanupItem, FeatureIndex, IndexedTensors, UmaMetricEntry,
};
use components_segmentation_platform_s1::public::types::processed_value::ProcessedValue;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// `UkmDatabase::SuccessCallback`.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// `UkmDatabase::CustomSqlQuery`: a SQL query and its bind values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomSqlQuery {
    pub query: String,
    pub bind_values: Vec<ProcessedValue>,
}

impl CustomSqlQuery {
    /// `CustomSqlQuery(std::string_view query, const std::vector<ProcessedValue>&)`.
    pub fn new(query: &str, bind_values: &[ProcessedValue]) -> Self {
        Self {
            query: query.to_owned(),
            bind_values: bind_values.to_vec(),
        }
    }
}

/// `UkmDatabase::QueryList`: the queries of each feature index.
pub type QueryList = BTreeMap<FeatureIndex, CustomSqlQuery>;

/// `UkmDatabase::QueryCallback`. It gets `None` on failure.
pub type QueryCallback = Box<dyn FnOnce(Option<IndexedTensors>)>;

/// `UkmDatabase`: the single UKM database of the browser process. It stores and
/// queries the UKM data of all the segmentation platform services.
///
/// The `profile_id` arguments are the identifiers of the profiles that the
/// embedder gives, and they are text.
pub trait UkmDatabase {
    /// Initializes the database.
    fn init_database(&mut self, callback: SuccessCallback);

    /// Called once when a UKM event is added. Its metrics go to the metrics
    /// table.
    fn store_ukm_entry(&mut self, ukm_entry: Box<UkmEntry>);

    /// Called when the URL of a source ID is updated. Only validated URLs are
    /// written to the URL table. A URL is validated by `is_validated`, or later
    /// by `on_url_validated`. This is called even when `is_validated` is false,
    /// so that metrics with the same source ID can be indexed with the URL.
    fn update_url_for_ukm_source(
        &mut self,
        source_id: SourceId,
        url: &GURL,
        is_validated: bool,
        profile_id: &str,
    );

    /// Validates a URL. It is safe to call with URLs that are not needed. Future
    /// URLs of `update_url_for_ukm_source` are not validated by this call.
    fn on_url_validated(&mut self, url: &GURL, profile_id: &str);

    /// Removes the URLs from the URL table and the metrics that refer to them.
    /// Metrics added later are kept, without a URL. When `all_urls` is true, all
    /// URLs are removed, and `urls` is not used.
    fn remove_urls(&mut self, urls: &[GURL], all_urls: bool);

    /// Called once when a new UMA metric is recorded in the database.
    fn add_uma_metric(&mut self, profile_id: &str, row: &UmaMetricEntry);

    /// Queries the UKM database. The result is a map from feature index to the
    /// tensor, or `None` in `callback` on failure.
    fn run_read_only_queries(&mut self, queries: QueryList, callback: QueryCallback);

    /// Removes the UKM metrics at or before `ukm_time_limit`, and the UMA metrics
    /// before `uma_time_limit`. URLs are removed when no metric refers to them.
    fn cleanup_old_entries(&mut self, ukm_time_limit: Time, uma_time_limit: Time);

    /// Removes old items of the profile. Only UMA entries are cleaned up.
    fn cleanup_items(&mut self, profile_id: &str, cleanup_items: Vec<CleanupItem>);

    /// Commits the transaction. For tests only.
    fn commit_transaction_for_testing(&mut self);
}
