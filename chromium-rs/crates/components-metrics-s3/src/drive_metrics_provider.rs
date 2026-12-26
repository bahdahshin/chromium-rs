// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/drive_metrics_provider.{h,cc}`: whether the drives that
//! hold the executable and the user data have a seek penalty (are not SSDs).
//!
//! The C++ asks `base::GetFileDriveInfo` on a background thread and then
//! records the answer on its sequence. The crates have no drive query, so the
//! query is the trait [`DriveInfoReader`], and the path lookup is the trait
//! [`PathService`]. [`DriveMetricsProvider::async_init`] runs the query inline:
//! it does not post it to a background pool.
//!
//! The Windows and macOS lines that set `is_removable` and `is_usb` are compiled
//! with `cfg!`, as the C++ uses `#if`. The histograms are recorded on the
//! platforms that the C++ records them on.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_proto::third_party::metrics_proto::system_profile::{
    SystemProfileProto, SystemProfileProto_Hardware_Drive,
};
use components_metrics_s1::metrics_pref_names::prefs::{
    METRICS_APP_DRIVE_HAS_SEEK_PENALTY, METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY,
};
use components_metrics_s1::metrics_provider::MetricsProvider;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;

/// A `base::PathService` key. The values are those of `base/base_paths.h`.
pub type PathKey = i32;

/// `base::FILE_EXE`: the path of the current executable. `PATH_START` is 0, and
/// `FILE_EXE` is the next value in `BasePathKey`.
pub const FILE_EXE: PathKey = 1;

/// `base::PathService::Get`.
pub trait PathService {
    /// Returns the path for `key`, or `None` when the key is not set.
    fn get(&self, key: PathKey) -> Option<PathBuf>;
}

/// The information that `base::GetFileDriveInfo` gives for a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriveInfo {
    pub has_seek_penalty: bool,
    pub is_removable: bool,
    pub is_usb: bool,
}

/// `base::GetFileDriveInfo`. Returns `None` when the drive cannot be queried.
pub trait DriveInfoReader {
    fn get_file_drive_info(&self, path: &Path) -> Option<DriveInfo>;
}

/// A response to querying a drive as to whether it incurs a seek penalty.
/// `has_seek_penalty` is set if the query succeeded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeekPenaltyResponse {
    pub has_seek_penalty: Option<bool>,
    pub is_removable: Option<bool>,
    pub is_usb: Option<bool>,
}

/// The answers for the drive of the executable and the drive of the user data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriveMetrics {
    pub app_drive: SeekPenaltyResponse,
    pub user_data_drive: SeekPenaltyResponse,
}

/// Registers the local state prefs used by [`DriveMetricsProvider`].
pub fn register_prefs(registry: &PrefRegistrySimple) {
    registry.register_boolean_pref(
        METRICS_APP_DRIVE_HAS_SEEK_PENALTY,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(
        METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY,
        false,
        NO_REGISTRATION_FLAGS,
    );
}

/// Records a tri-state value as `OptionalBoolRecord`: 0 is unknown, 1 is false,
/// and 2 is true.
fn record_tri_state_metric(histograms: &Histograms, name: &str, sample: Option<bool>) {
    let value = match sample {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    histograms.record(name, value);
}

/// `DriveMetricsProvider::QuerySeekPenalty`: fills `response` for the file that
/// `path_service_key` names.
pub fn query_seek_penalty(
    paths: &dyn PathService,
    drives: &dyn DriveInfoReader,
    path_service_key: PathKey,
    response: &mut SeekPenaltyResponse,
) {
    let Some(path) = paths.get(path_service_key) else {
        return;
    };
    if let Some(drive_info) = drives.get_file_drive_info(&path) {
        response.has_seek_penalty = Some(drive_info.has_seek_penalty);
        if cfg!(any(target_os = "windows", target_os = "macos")) {
            response.is_removable = Some(drive_info.is_removable);
            response.is_usb = Some(drive_info.is_usb);
        }
    }
}

/// `DriveMetricsProvider::GetDriveMetricsOnBackgroundThread`.
pub fn get_drive_metrics_on_background_thread(
    paths: &dyn PathService,
    drives: &dyn DriveInfoReader,
    local_state_path_key: PathKey,
) -> DriveMetrics {
    let mut metrics = DriveMetrics::default();
    query_seek_penalty(paths, drives, FILE_EXE, &mut metrics.app_drive);
    query_seek_penalty(
        paths,
        drives,
        local_state_path_key,
        &mut metrics.user_data_drive,
    );
    metrics
}

/// Provides metrics about the local drives on a user's computer. Currently it
/// only checks whether they incur a seek-time penalty (for example, whether they
/// are SSDs).
pub struct DriveMetricsProvider {
    /// The key to give to the path service to obtain the path to local state.
    local_state_path_key: PathKey,
    local_state: Rc<PrefService>,
    histograms: Histograms,
    paths: Rc<dyn PathService>,
    drives: Rc<dyn DriveInfoReader>,
    /// Information gathered about the important drives.
    metrics: DriveMetrics,
    emitted: bool,
}

impl DriveMetricsProvider {
    /// Creates a provider. The C++ checks that `local_state` is not null. The
    /// type does not allow null here.
    pub fn new(
        local_state_path_key: PathKey,
        local_state: Rc<PrefService>,
        histograms: Histograms,
        paths: Rc<dyn PathService>,
        drives: Rc<dyn DriveInfoReader>,
    ) -> Self {
        Self {
            local_state_path_key,
            local_state,
            histograms,
            paths,
            drives,
            metrics: DriveMetrics::default(),
            emitted: false,
        }
    }

    /// `GotDriveMetrics`: stores the answers and runs `done_callback`.
    fn got_drive_metrics(&mut self, metrics: DriveMetrics, done_callback: Box<dyn FnOnce()>) {
        self.metrics = metrics;
        done_callback();
    }

    /// `FillDriveMetrics`: fills `drive` from a successful `response`, and stores
    /// the answer in the local state under `pref_name`. If the query has not
    /// finished, the value comes from the local state.
    pub fn fill_drive_metrics(
        &self,
        response: &SeekPenaltyResponse,
        drive: &mut SystemProfileProto_Hardware_Drive,
        pref_name: &str,
    ) {
        if let Some(has_seek_penalty) = response.has_seek_penalty {
            drive.has_seek_penalty = Some(has_seek_penalty);
            self.local_state.set_boolean(pref_name, has_seek_penalty);
        } else if self.local_state.has_pref_path(pref_name) {
            // The async task has not finished, so read the value from local state.
            drive.has_seek_penalty = Some(self.local_state.get_boolean(pref_name));
        }

        if cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )) {
            record_tri_state_metric(
                &self.histograms,
                "UMA.DriveIsRemovableResult",
                response.is_removable,
            );
        }
        if cfg!(any(target_os = "windows", target_os = "macos")) {
            record_tri_state_metric(&self.histograms, "UMA.DriveIsUSBResult", response.is_usb);
        }
    }
}

impl MetricsProvider for DriveMetricsProvider {
    fn emitted(&self) -> bool {
        self.emitted
    }

    fn set_emitted(&mut self, emitted: bool) {
        self.emitted = emitted;
    }

    fn async_init(&mut self, done_callback: Box<dyn FnOnce()>) {
        // The C++ posts the query to a background pool and replies on this
        // sequence. The query runs inline here, and the callback runs at once.
        let metrics = get_drive_metrics_on_background_thread(
            self.paths.as_ref(),
            self.drives.as_ref(),
            self.local_state_path_key,
        );
        self.got_drive_metrics(metrics, done_callback);
    }

    fn provide_system_profile_metrics(&mut self, system_profile_proto: &mut SystemProfileProto) {
        let hardware = system_profile_proto
            .hardware
            .get_or_insert_with(Default::default);
        let app_drive = hardware.app_drive.get_or_insert_with(Default::default);
        self.fill_drive_metrics(
            &self.metrics.app_drive,
            app_drive,
            METRICS_APP_DRIVE_HAS_SEEK_PENALTY,
        );
        let user_data_drive = hardware
            .user_data_drive
            .get_or_insert_with(Default::default);
        self.fill_drive_metrics(
            &self.metrics.user_data_drive,
            user_data_drive,
            METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::observers::ObserverList;
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use std::cell::RefCell;

    /// An in-memory user pref store, as the `TestingPrefServiceSimple` of the
    /// C++ tests has. Copied from the test helpers of `components-prefs-s2`,
    /// which are not public.
    #[derive(Default)]
    struct MemoryPrefStore {
        values: RefCell<Dict>,
        observers: ObserverList<dyn PrefStoreObserver>,
    }

    impl PrefStore for MemoryPrefStore {
        fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.add(observer);
        }

        fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
            self.observers.remove(observer);
        }

        fn has_observers(&self) -> bool {
            !self.observers.is_empty()
        }

        fn get_value(&self, key: &str) -> Option<Value> {
            find_by_dotted_path(&self.values.borrow(), key).cloned()
        }

        fn get_values(&self) -> Dict {
            self.values.borrow().clone()
        }
    }

    impl WriteablePrefStore for MemoryPrefStore {
        fn set_value(&self, key: &str, value: Value, flags: u32) {
            self.set_value_silently(key, value, flags);
            self.report_value_changed(key, flags);
        }

        fn remove_value(&self, key: &str, flags: u32) {
            if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
                self.report_value_changed(key, flags);
            }
        }

        fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
            match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
                Some(value) => {
                    visit(value);
                    true
                }
                None => false,
            }
        }

        fn report_value_changed(&self, key: &str, _flags: u32) {
            self.observers
                .notify(|observer| observer.on_pref_value_changed(key));
        }

        fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
            set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
        }

        fn remove_values_by_prefix_silently(&self, prefix: &str) {
            let dotted = format!("{prefix}.");
            self.values
                .borrow_mut()
                .retain(|key, _| key != prefix && !key.starts_with(&dotted));
        }
    }

    impl PersistentPrefStore for MemoryPrefStore {
        fn read_only(&self) -> bool {
            false
        }

        fn get_read_error(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs(&self) -> PrefReadError {
            PrefReadError::None
        }

        fn read_prefs_async(
            &self,
            _error_delegate: Option<
                Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
            >,
        ) {
        }

        fn commit_pending_write(
            &self,
            _reply_callback: Option<Box<dyn FnOnce()>>,
            _synchronous_done_callback: Option<Box<dyn FnOnce()>>,
            _task_queue: &chromium_base::task::TaskQueue,
        ) {
        }

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    struct NoPaths;

    impl PathService for NoPaths {
        fn get(&self, _key: PathKey) -> Option<PathBuf> {
            None
        }
    }

    struct NoDrives;

    impl DriveInfoReader for NoDrives {
        fn get_file_drive_info(&self, _path: &Path) -> Option<DriveInfo> {
            None
        }
    }

    /// The local state of the C++ test. It registers the two drive prefs the way
    /// [`register_prefs`] does, on a [`PrefRegistry`], since the service takes
    /// that registry.
    fn local_state() -> Rc<PrefService> {
        let registry = Rc::new(PrefRegistry::new());
        for name in [
            METRICS_APP_DRIVE_HAS_SEEK_PENALTY,
            METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY,
        ] {
            registry.register_preference(
                name,
                Value::Bool(false),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
        let store = Rc::new(MemoryPrefStore::default());
        let mut factory = PrefServiceFactory::default();
        factory.set_user_prefs(Some(store));
        factory.create(registry)
    }

    fn provider(local_state: &Rc<PrefService>) -> DriveMetricsProvider {
        DriveMetricsProvider::new(
            0,
            local_state.clone(),
            Histograms::default(),
            Rc::new(NoPaths),
            Rc::new(NoDrives),
        )
    }

    #[test]
    fn has_seek_penalty_fallback_to_local_state() {
        let local_state = local_state();
        // Set the pref indicating the app drive has a seek penalty.
        local_state.set_boolean(METRICS_APP_DRIVE_HAS_SEEK_PENALTY, true);
        let provider = provider(&local_state);
        let mut drive_proto = SystemProfileProto_Hardware_Drive::default();
        // Create an empty response, simulating that the async task has not
        // finished.
        let response = SeekPenaltyResponse::default();
        provider.fill_drive_metrics(
            &response,
            &mut drive_proto,
            METRICS_APP_DRIVE_HAS_SEEK_PENALTY,
        );
        assert!(drive_proto.has_seek_penalty.is_some());
        assert_eq!(drive_proto.has_seek_penalty, Some(true));
    }

    #[test]
    fn has_seek_penalty_writes_to_local_state() {
        let local_state = local_state();
        let provider = provider(&local_state);
        let mut drive_proto = SystemProfileProto_Hardware_Drive::default();
        let response = SeekPenaltyResponse {
            has_seek_penalty: Some(false),
            ..Default::default()
        };
        provider.fill_drive_metrics(
            &response,
            &mut drive_proto,
            METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY,
        );
        assert!(drive_proto.has_seek_penalty.is_some());
        assert_eq!(drive_proto.has_seek_penalty, Some(false));
        // Verify the pref is updated.
        assert!(local_state.has_pref_path(METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY));
        assert!(!local_state.get_boolean(METRICS_USER_DATA_DRIVE_HAS_SEEK_PENALTY));
    }
}
