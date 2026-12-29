// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/ukm_data_manager.h`.

use std::path::Path;

use chromium_mojom::services::metrics::public::mojom::ukm_interface::UkmEntry;
use services_metrics_s1::ukm_source_id::SourceId;
use url_s2::gurl::GURL;

use super::database::ukm_database::UkmDatabase;

/// `UkmDataManager`: manages the lifetime of the UKM classes: the database, the
/// observer and the signal handler. There is one manager per browser process.
///
/// The observer, the signal handler and the config are declared in other files,
/// so they are associated types here. The database, the signal handler and the
/// observer have different lifetimes, as the C++ comments say.
pub trait UkmDataManager {
    /// `UkmDatabase`, which is the database of this manager.
    type Database: UkmDatabase;
    /// `UrlSignalHandler`.
    type UrlSignalHandler;
    /// `UkmObserver`.
    type UkmObserver;
    /// `UkmConfig`.
    type UkmConfig;

    /// Initializes the UKM database and the observer of all UKM events.
    fn initialize(&mut self, database_path: &Path, in_memory: bool);

    /// Informs the manager that shutdown has begun. Cleanup runs once the last
    /// reference to the manager is released.
    fn begin_shutdown(&mut self);

    /// Starts the observation with `ukm_observer`.
    fn start_observation(&mut self, ukm_observer: &Self::UkmObserver);

    /// Returns true when the UKM engine is usable. When it is false, the
    /// observer, the signal handler and the database are not created.
    fn is_ukm_engine_enabled(&mut self) -> bool;

    /// Starts observing UKM with `config`. It runs at any time after
    /// `initialize`.
    fn start_observing_ukm(&mut self, config: &Self::UkmConfig);

    /// Pauses or resumes the observation of UKM, at any time.
    fn pause_or_resume_observation(&mut self, pause: bool);

    /// Returns the URL signal handler, which is usable until all profiles are
    /// destroyed. `None` when the UKM engine is disabled.
    fn get_or_create_url_handler(&mut self) -> Option<&mut Self::UrlSignalHandler>;

    /// Returns the UKM database, which is usable until all profiles are
    /// destroyed. `None` in tests that do not initialize it.
    fn get_ukm_database(&mut self) -> Option<&mut Self::Database>;

    /// Returns true when the UKM database exists.
    fn has_ukm_database(&mut self) -> bool;

    /// Called when a new UKM entry is added.
    fn on_entry_added(&mut self, entry: Box<UkmEntry>);

    /// Called when the URL of a UKM source is updated.
    fn on_ukm_source_updated(&mut self, source_id: SourceId, urls: &[GURL]);

    /// Counts a segmentation service that holds a reference to this manager.
    fn add_ref(&mut self);

    /// Releases a reference to this manager.
    fn remove_ref(&mut self);
}
