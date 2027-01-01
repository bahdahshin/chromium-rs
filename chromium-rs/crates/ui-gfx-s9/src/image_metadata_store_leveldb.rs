// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/image_fetcher/core/cache/image_metadata_store_leveldb.{h,cc}`.
//!
//! The store keeps its state in `Inner`, which the callbacks reach through a
//! `Weak` pointer, as the C++ binds its callbacks with a weak pointer factory.
//! A callback whose store is gone is dropped without running, as in C++.
//!
//! The database is shared as `Rc<RefCell<..>>`. The store never holds the
//! borrow of its state while it calls the database or a callback of the
//! caller.
//!
//! The C++ `base::Clock*` is owned by the service that creates the store. Here
//! the store keeps an `Rc<dyn Clock>` of the same clock. The metrics that the C++
//! records in the global UMA system are recorded in the `Histograms` that the
//! constructor takes.
//!
//! Debug log messages (`DVLOG`) are not ported.

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::path::Path;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_download_s2::image_fetcher_metrics_reporter::{
    ImageFetcherCacheResult, ImageFetcherMetricsReporter,
};
use components_download_s2::image_store_types::{
    CacheOption, ExpirationInterval, ImageMetadataCallback, InitializationStatus, KeysCallback,
    StoreKeysCallback,
};
use components_history_s1::proto_database::{create_simple_options, InitStatus};
use components_segmentation_platform_s6::leveldb_proto::public::proto_database_provider::{
    BoxedProtoDatabase, ProtoDatabaseFactory, ProtoDatabaseProvider,
};
use components_trusted_vault_s2::shared_proto_database_client_list::ProtoDbType;

use crate::cached_image_metadata_proto::{CacheStrategy, CachedImageMetadataProto};
use crate::image_metadata_store::ImageMetadataStore;

/// The database that stores the metadata, as the provider returns it.
pub type MetadataDatabase = BoxedProtoDatabase<CachedImageMetadataProto, CachedImageMetadataProto>;

/// `kImageDatabaseFolder`: the folder of the database, below the directory of
/// the provider.
const IMAGE_DATABASE_FOLDER: &str = "cached_image_fetcher_images";

/// `kDatabaseWriteBufferSizeBytes`: most writes are under 100 bytes.
const DATABASE_WRITE_BUFFER_SIZE_BYTES: usize = 1024;

/// `kLastUsedTimeUpdateInterval`: the minimum time since `last_used_time`
/// before another update is written.
const LAST_USED_TIME_UPDATE_INTERVAL: TimeDelta = TimeDelta::from_minutes(15);

/// The cache options in the order of the C++ `std::map`, which is the order
/// of their values.
const CACHE_OPTIONS: [CacheOption; 2] = [CacheOption::BestEffort, CacheOption::HoldUntilExpired];

/// `ToDatabaseTime`: microseconds since the origin of the database.
fn to_database_time(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `ToCacheOption`.
fn to_cache_option(cache_strategy: CacheStrategy) -> CacheOption {
    match cache_strategy {
        CacheStrategy::BestEffort => CacheOption::BestEffort,
        CacheStrategy::HoldUntilExpired => CacheOption::HoldUntilExpired,
    }
}

/// `ReportMetadataReadResult`.
fn report_metadata_read_result(histograms: &Histograms, success: bool, found_entry: bool) {
    let result = if success {
        if found_entry {
            ImageFetcherCacheResult::MetadataStoreReadSucceeded
        } else {
            ImageFetcherCacheResult::MetadataStoreReadMiss
        }
    } else {
        ImageFetcherCacheResult::MetadataStoreReadFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(histograms, result);
}

/// `ImageMetadataStoreLevelDB`'s state, shared with its callbacks.
struct Inner {
    /// `estimated_size_`, indexed by `CacheOption`. A missing entry in the C++
    /// map reads as 0, and so does every entry here until it is set.
    estimated_size: [i64; 2],
    initialization_status: InitializationStatus,
    database: Rc<RefCell<MetadataDatabase>>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

/// `image_fetcher::ImageMetadataStoreLevelDB`: stores image metadata in a
/// database.
pub struct ImageMetadataStoreLevelDB {
    inner: Rc<RefCell<Inner>>,
}

impl ImageMetadataStoreLevelDB {
    /// `ImageMetadataStoreLevelDB(proto_database_provider, database_dir,
    /// task_runner, clock)`. The database is in `database_dir` under the
    /// folder `cached_image_fetcher_images`.
    pub fn with_provider<F: ProtoDatabaseFactory + 'static>(
        proto_database_provider: &ProtoDatabaseProvider<F>,
        database_dir: &Path,
        task_runner: TaskQueue,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        let database = proto_database_provider
            .get_db::<CachedImageMetadataProto, CachedImageMetadataProto>(
                ProtoDbType::CachedImageMetadataStore,
                database_dir.join(IMAGE_DATABASE_FOLDER),
                task_runner,
            );
        Self::with_database(database, clock, histograms)
    }

    /// `ImageMetadataStoreLevelDB(database, clock)`. Creates the store on the
    /// given database, which the tests use with a fake.
    pub fn with_database(
        database: MetadataDatabase,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                estimated_size: [0; 2],
                initialization_status: InitializationStatus::Uninitialized,
                database: Rc::new(RefCell::new(database)),
                clock,
                histograms,
            })),
        }
    }

    fn database(&self) -> Rc<RefCell<MetadataDatabase>> {
        Rc::clone(&self.inner.borrow().database)
    }
}

/// `ImageMetadataStoreLevelDB::OnDatabaseInitialized`.
fn on_database_initialized(
    inner: &Weak<RefCell<Inner>>,
    callback: Box<dyn FnOnce()>,
    status: InitStatus,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let (initialized, histograms) = {
        let mut inner = inner.borrow_mut();
        let initialized = status == InitStatus::Ok;
        inner.initialization_status = if initialized {
            InitializationStatus::Initialized
        } else {
            InitializationStatus::InitFailure
        };
        (initialized, inner.histograms.clone())
    };
    let result = if initialized {
        ImageFetcherCacheResult::MetadataStoreInitializationSucceeded
    } else {
        ImageFetcherCacheResult::MetadataStoreInitializationFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
    callback();
}

/// `ImageMetadataStoreLevelDB::LoadImageMetadataImpl`.
fn load_image_metadata_impl(
    inner: &Weak<RefCell<Inner>>,
    callback: ImageMetadataCallback<CachedImageMetadataProto>,
    success: bool,
    entry: Option<CachedImageMetadataProto>,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let histograms = inner.borrow().histograms.clone();
    report_metadata_read_result(&histograms, success, success && entry.is_some());
    callback(if success { entry } else { None });
}

/// `ImageMetadataStoreLevelDB::OnImageUpdated`. The debug log is not ported.
fn on_image_updated(inner: &Weak<RefCell<Inner>>, success: bool) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let histograms = inner.borrow().histograms.clone();
    let result = if success {
        ImageFetcherCacheResult::MetadataStoreUpdateSucceeded
    } else {
        ImageFetcherCacheResult::MetadataStoreUpdateFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
}

/// `ImageMetadataStoreLevelDB::UpdateImageMetadataImpl`.
fn update_image_metadata_impl(
    inner: &Weak<RefCell<Inner>>,
    success: bool,
    entry: Option<CachedImageMetadataProto>,
) {
    let Some(inner_rc) = inner.upgrade() else {
        return;
    };
    let (histograms, now, database) = {
        let inner = inner_rc.borrow();
        (
            inner.histograms.clone(),
            to_database_time(inner.clock.now()),
            Rc::clone(&inner.database),
        )
    };
    report_metadata_read_result(&histograms, success, success && entry.is_some());

    // A failure, or an entry that was not found, leaves nothing to do.
    let Some(mut entry) = entry.filter(|_| success) else {
        return;
    };
    if now.wrapping_sub(entry.last_used_time()) < LAST_USED_TIME_UPDATE_INTERVAL.in_micros() {
        return;
    }
    entry.set_last_used_time(now);
    let key = entry.key().to_vec();
    let weak = Weak::clone(inner);
    database.borrow_mut().update_entries(
        vec![(key, entry)],
        Vec::new(),
        Box::new(move |success: bool| on_image_updated(&weak, success)),
    );
}

/// `ImageMetadataStoreLevelDB::GetAllKeysImpl`.
fn get_all_keys_impl(
    inner: &Weak<RefCell<Inner>>,
    callback: StoreKeysCallback,
    success: bool,
    keys: Option<Vec<Vec<u8>>>,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let histograms = inner.borrow().histograms.clone();
    // A success without a list of keys is handled as a failed read.
    let keys = if success { keys } else { None };
    let result = if keys.is_some() {
        ImageFetcherCacheResult::MetadataStoreReadSucceeded
    } else {
        ImageFetcherCacheResult::MetadataStoreReadFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
    callback(keys);
}

/// `ImageMetadataStoreLevelDB::GetMetadataToRemove`. Appends the keys to
/// remove, and sets the estimated size and the report of one cache option.
///
/// The C++ `std::sort` is not stable. This uses a stable sort, so entries with
/// the same last used time keep the order in which they were loaded.
fn get_metadata_to_remove(
    inner: &mut Inner,
    cache_option: CacheOption,
    mut entries: Vec<&CachedImageMetadataProto>,
    expiration_time: Time,
    bytes_left: usize,
    keys_to_remove: &mut Vec<Vec<u8>>,
) {
    // The byte counts are `size_t` in C++, so they wrap like it does.
    let mut total_bytes_stored: usize = 0;
    let expiration_database_time = to_database_time(expiration_time);
    let mut total_entries_count: i32 = 0;
    match cache_option {
        CacheOption::BestEffort => {
            // Removes the expired entries.
            for entry in &entries {
                debug_assert_eq!(entry.cache_strategy(), CacheStrategy::BestEffort);
                if entry.creation_time() <= expiration_database_time {
                    keys_to_remove.push(entry.key().to_vec());
                } else {
                    total_bytes_stored =
                        total_bytes_stored.wrapping_add(entry.data_size() as usize);
                    total_entries_count += 1;
                }
            }
            // Sorts and removes more only if the byte limit is not satisfied.
            if total_bytes_stored > bytes_left {
                entries.sort_by_key(|entry| entry.last_used_time());
                for entry in &entries {
                    if total_bytes_stored <= bytes_left {
                        break;
                    }
                    keys_to_remove.push(entry.key().to_vec());
                    total_bytes_stored =
                        total_bytes_stored.wrapping_sub(entry.data_size() as usize);
                    total_entries_count -= 1;
                }
            }
        }
        CacheOption::HoldUntilExpired => {
            let now = to_database_time(inner.clock.now());
            for entry in &entries {
                debug_assert_eq!(entry.cache_strategy(), CacheStrategy::HoldUntilExpired);
                debug_assert!(entry.has_expiration_interval());
                if entry
                    .last_used_time()
                    .wrapping_add(entry.expiration_interval())
                    < now
                {
                    keys_to_remove.push(entry.key().to_vec());
                } else {
                    total_bytes_stored =
                        total_bytes_stored.wrapping_add(entry.data_size() as usize);
                    total_entries_count += 1;
                }
            }
        }
    }
    inner.estimated_size[cache_option as usize] = total_bytes_stored as i64;
    ImageFetcherMetricsReporter::report_cache_status(
        &inner.histograms,
        cache_option,
        total_bytes_stored,
        total_entries_count,
    );
}

/// `ImageMetadataStoreLevelDB::EvictImageMetadataImpl`.
fn evict_image_metadata_impl(
    inner: &Weak<RefCell<Inner>>,
    expiration_time: Time,
    bytes_left: usize,
    callback: KeysCallback,
    success: bool,
    entries: Option<Vec<CachedImageMetadataProto>>,
) {
    let Some(inner_rc) = inner.upgrade() else {
        return;
    };
    // A success without the entries is handled as a failed load.
    let entries = if success { entries } else { None };
    let histograms = inner_rc.borrow().histograms.clone();
    let result = if entries.is_some() {
        ImageFetcherCacheResult::MetadataStoreReadSucceeded
    } else {
        ImageFetcherCacheResult::MetadataStoreReadFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
    // If the entries failed to load, there is nothing to do.
    let Some(entries) = entries else {
        callback(Vec::new());
        return;
    };

    let mut groups: [Vec<&CachedImageMetadataProto>; 2] = [Vec::new(), Vec::new()];
    for entry in &entries {
        groups[to_cache_option(entry.cache_strategy()) as usize].push(entry);
    }
    let mut keys_to_remove: Vec<Vec<u8>> = Vec::new();
    {
        let mut inner = inner_rc.borrow_mut();
        for (cache_option, group) in CACHE_OPTIONS.into_iter().zip(groups) {
            // The C++ map has an entry only for the options that are present.
            if group.is_empty() {
                continue;
            }
            get_metadata_to_remove(
                &mut inner,
                cache_option,
                group,
                expiration_time,
                bytes_left,
                &mut keys_to_remove,
            );
        }
    }

    if keys_to_remove.is_empty() {
        callback(Vec::new());
        return;
    }
    let database = Rc::clone(&inner_rc.borrow().database);
    let weak = Weak::clone(inner);
    let deleted_keys = keys_to_remove.clone();
    database.borrow_mut().update_entries(
        Vec::new(),
        keys_to_remove,
        Box::new(move |success: bool| {
            on_evict_image_metadata_done(&weak, callback, deleted_keys, success)
        }),
    );
}

/// `ImageMetadataStoreLevelDB::OnEvictImageMetadataDone`.
fn on_evict_image_metadata_done(
    inner: &Weak<RefCell<Inner>>,
    callback: KeysCallback,
    deleted_keys: Vec<Vec<u8>>,
    success: bool,
) {
    let Some(inner) = inner.upgrade() else {
        return;
    };
    let histograms = inner.borrow().histograms.clone();
    let result = if success {
        ImageFetcherCacheResult::MetadataStoreUpdateSucceeded
    } else {
        ImageFetcherCacheResult::MetadataStoreUpdateFailed
    };
    ImageFetcherMetricsReporter::report_cache_result(&histograms, result);
    // If the entries failed to update, the list is empty.
    callback(if success { deleted_keys } else { Vec::new() });
}

impl ImageMetadataStore<CachedImageMetadataProto> for ImageMetadataStoreLevelDB {
    fn initialize(&mut self, callback: Box<dyn FnOnce()>) {
        let database = self.database();
        // `CreateSimpleOptions()` with the write buffer of this store. The
        // other options do not depend on the device.
        let mut options = create_simple_options(false);
        options.write_buffer_size = DATABASE_WRITE_BUFFER_SIZE_BYTES;
        let weak = Rc::downgrade(&self.inner);
        database.borrow_mut().init_with_options(
            &options,
            Box::new(move |status: InitStatus| on_database_initialized(&weak, callback, status)),
        );
    }

    fn is_initialized(&mut self) -> bool {
        self.inner.borrow().initialization_status == InitializationStatus::Initialized
    }

    fn load_image_metadata(
        &mut self,
        key: &[u8],
        callback: ImageMetadataCallback<CachedImageMetadataProto>,
    ) {
        debug_assert!(self.is_initialized());
        let weak = Rc::downgrade(&self.inner);
        self.database().borrow_mut().get_entry(
            key,
            Box::new(
                move |success: bool, entry: Option<CachedImageMetadataProto>| {
                    load_image_metadata_impl(&weak, callback, success, entry)
                },
            ),
        );
    }

    fn save_image_metadata(
        &mut self,
        key: &[u8],
        data_size: usize,
        needs_transcoding: bool,
        expiration_interval: ExpirationInterval,
    ) {
        // If the database is not initialized yet, the request is ignored.
        if !self.is_initialized() {
            return;
        }
        let mut proto = CachedImageMetadataProto::default();
        let database = {
            let mut inner = self.inner.borrow_mut();
            let current_time = to_database_time(inner.clock.now());
            proto.set_key(key.to_vec());
            proto.set_data_size(data_size as i64);
            proto.set_creation_time(current_time);
            proto.set_last_used_time(current_time);
            proto.set_needs_transcoding(needs_transcoding);
            let cache_option = match expiration_interval {
                Some(interval) => {
                    proto.set_cache_strategy(CacheStrategy::HoldUntilExpired);
                    proto.set_expiration_interval(interval.in_micros());
                    CacheOption::HoldUntilExpired
                }
                None => CacheOption::BestEffort,
            };
            let size = &mut inner.estimated_size[cache_option as usize];
            *size = size.saturating_add(data_size as i64);
            Rc::clone(&inner.database)
        };
        let weak = Rc::downgrade(&self.inner);
        database.borrow_mut().update_entries(
            vec![(key.to_vec(), proto)],
            Vec::new(),
            Box::new(move |success: bool| on_image_updated(&weak, success)),
        );
    }

    fn delete_image_metadata(&mut self, key: &[u8]) {
        // If the database is not initialized yet, the request is ignored.
        if !self.is_initialized() {
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        self.database().borrow_mut().update_entries(
            Vec::new(),
            vec![key.to_vec()],
            Box::new(move |success: bool| on_image_updated(&weak, success)),
        );
    }

    fn update_image_metadata(&mut self, key: &[u8]) {
        // If the database is not initialized yet, the request is ignored.
        if !self.is_initialized() {
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        self.database().borrow_mut().get_entry(
            key,
            Box::new(
                move |success: bool, entry: Option<CachedImageMetadataProto>| {
                    update_image_metadata_impl(&weak, success, entry)
                },
            ),
        );
    }

    fn get_all_keys(&mut self, callback: StoreKeysCallback) {
        // If the database is not initialized yet, the request is ignored.
        if !self.is_initialized() {
            callback(None);
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        self.database().borrow_mut().load_keys(Box::new(
            move |success: bool, keys: Option<Vec<Vec<u8>>>| {
                get_all_keys_impl(&weak, callback, success, keys)
            },
        ));
    }

    fn get_estimated_size(&mut self, cache_option: CacheOption) -> i64 {
        self.inner.borrow().estimated_size[cache_option as usize]
    }

    fn evict_image_metadata(
        &mut self,
        expiration_time: Time,
        bytes_left: usize,
        callback: KeysCallback,
    ) {
        // If the database is not initialized yet, the request is ignored.
        if !self.is_initialized() {
            callback(Vec::new());
            return;
        }
        let weak = Rc::downgrade(&self.inner);
        self.database().borrow_mut().load_entries(Box::new(
            move |success: bool, entries: Option<Vec<CachedImageMetadataProto>>| {
                evict_image_metadata_impl(
                    &weak,
                    expiration_time,
                    bytes_left,
                    callback,
                    success,
                    entries,
                )
            },
        ));
    }
}
