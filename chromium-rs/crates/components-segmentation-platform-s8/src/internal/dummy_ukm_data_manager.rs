// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/dummy_ukm_data_manager.h`
//! and `.cc`.

use std::path::Path;

use chromium_base::time::Time;
use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use components_segmentation_platform_s1::internal::database::ukm_types::{
    CleanupItem, UmaMetricEntry,
};
use components_segmentation_platform_s2::internal::database::ukm_database::{
    QueryCallback, QueryList, SuccessCallback, UkmDatabase,
};
use components_segmentation_platform_s2::internal::ukm_data_manager::UkmDataManager;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

/// The database type of [`DummyUkmDataManager`]. It has no value, because the
/// dummy manager never has a database: [`DummyUkmDataManager::get_ukm_database`]
/// gives `None`, so no method of this type is ever called.
#[derive(Debug)]
pub enum NoUkmDatabase {}

impl UkmDatabase for NoUkmDatabase {
    fn init_database(&mut self, _callback: SuccessCallback) {
        match *self {}
    }

    fn store_ukm_entry(&mut self, _ukm_entry: Box<UkmEntry>) {
        match *self {}
    }

    fn update_url_for_ukm_source(
        &mut self,
        _source_id: SourceId,
        _url: &GURL,
        _is_validated: bool,
        _profile_id: &str,
    ) {
        match *self {}
    }

    fn on_url_validated(&mut self, _url: &GURL, _profile_id: &str) {
        match *self {}
    }

    fn remove_urls(&mut self, _urls: &[GURL], _all_urls: bool) {
        match *self {}
    }

    fn add_uma_metric(&mut self, _profile_id: &str, _row: &UmaMetricEntry) {
        match *self {}
    }

    fn run_read_only_queries(&mut self, _queries: QueryList, _callback: QueryCallback) {
        match *self {}
    }

    fn cleanup_old_entries(&mut self, _ukm_time_limit: Time, _uma_time_limit: Time) {
        match *self {}
    }

    fn cleanup_items(&mut self, _profile_id: &str, _cleanup_items: Vec<CleanupItem>) {
        match *self {}
    }

    fn commit_transaction_for_testing(&mut self) {
        match *self {}
    }
}

/// `DummyUkmDataManager`: a UKM data manager that does nothing. The UKM engine
/// is never enabled, and there is no database and no URL handler.
#[derive(Debug, Default)]
pub struct DummyUkmDataManager;

impl DummyUkmDataManager {
    /// `DummyUkmDataManager::DummyUkmDataManager`.
    pub fn new() -> Self {
        DummyUkmDataManager
    }
}

impl UkmDataManager for DummyUkmDataManager {
    type Database = NoUkmDatabase;
    /// The dummy manager has no URL handler, so the handler is `()`.
    type UrlSignalHandler = ();
    /// The dummy manager never starts an observation, so the observer is `()`.
    type UkmObserver = ();
    /// The dummy manager never observes UKM, so the config is `()`.
    type UkmConfig = ();

    fn initialize(&mut self, _database_path: &Path, _in_memory: bool) {}

    fn begin_shutdown(&mut self) {}

    fn start_observation(&mut self, _ukm_observer: &Self::UkmObserver) {}

    fn is_ukm_engine_enabled(&mut self) -> bool {
        false
    }

    fn start_observing_ukm(&mut self, _config: &Self::UkmConfig) {}

    fn pause_or_resume_observation(&mut self, _pause: bool) {}

    /// `GetOrCreateUrlHandler`: the C++ NOTREACHED()s. The Rust port gives
    /// `None`, since there is no handler.
    fn get_or_create_url_handler(&mut self) -> Option<&mut Self::UrlSignalHandler> {
        None
    }

    /// `GetUkmDatabase`: the C++ NOTREACHED()s. The Rust port gives `None`,
    /// since there is no database.
    fn get_ukm_database(&mut self) -> Option<&mut Self::Database> {
        None
    }

    fn has_ukm_database(&mut self) -> bool {
        false
    }

    fn on_entry_added(&mut self, _entry: Box<UkmEntry>) {}

    fn on_ukm_source_updated(&mut self, _source_id: SourceId, _urls: &[GURL]) {}

    fn add_ref(&mut self) {}

    fn remove_ref(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dummy_manager_has_no_engine_and_no_database() {
        let mut manager = DummyUkmDataManager::new();
        manager.initialize(Path::new("unused"), true);
        assert!(!manager.is_ukm_engine_enabled());
        assert!(!manager.has_ukm_database());
        assert!(manager.get_ukm_database().is_none());
        assert!(manager.get_or_create_url_handler().is_none());
        manager.pause_or_resume_observation(true);
        manager.begin_shutdown();
    }
}
