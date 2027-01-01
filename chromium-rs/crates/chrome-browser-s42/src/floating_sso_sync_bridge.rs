// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of chrome/browser/ash/floating_sso/floating_sso_sync_bridge.{h,cc}.
//!
//! [`FloatingSsoSyncBridge`] syncs the floating SSO cookies. It keeps the
//! cookies in a store that caches them in memory, sends local changes to Sync
//! through the change processor, and tells its observers about the cookies
//! that Sync changed.
//!
//! ## Differences from the C++
//!
//! - The bridge is created as `Rc<RefCell<Self>>`, as the password sharing
//!   bridges are. The store callbacks hold a `Weak` of the bridge. A store must
//!   not run a callback while the bridge is borrowed. The C++ store posts its
//!   callbacks, and so must a Rust store.
//! - `DataTypeStore` is the `UnderlyingDataTypeStore` trait, and
//!   `DataTypeStoreWithInMemoryCache` is the cache of
//!   `components_sync_s14`. The conversions of `cookie_sync_conversions` need
//!   their dependencies, which the C++ gets from the profile. They are passed
//!   in as a [`CookieConversionEnv`], and the clock gives the current time.
//! - The observer class is [`FloatingSsoSyncBridgeObserver`], a trait of its
//!   own, and the observers are held in an `ObserverList`.
//! - `SetOnStoreCommitCallbackForTest` takes an `FnMut`, and the callbacks
//!   that the C++ passes as `OnceClosure` are `Box<dyn FnOnce()>`.
//! - The destructor's `DVLOG` about a non-empty event queue is not ported. It
//!   logs and does not change any result.
//! - The unit tests that read the store use snapshots of the cookie map, since
//!   a borrow of the bridge cannot live across the changes that the tests make.
//!   The test cookies are those of `cookie_sync_test_util`, copied into the
//!   tests because that helper is not in a crate that can be used here.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use chrome_browser_s23::cookie_sync_conversions::{from_sync_proto, serialized_key, to_sync_proto};
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::time::Clock;
use chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use components_history_s2::model::entity_change::{ChangeType, EntityChange};
use components_history_s2::model::mutable_data_batch::MutableDataBatch;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s14::model::data_type_store_with_in_memory_cache::{
    CacheWriteBatch, CallbackWithResult, DataTypeStoreWithInMemoryCache, StoreCallback,
    UnderlyingDataTypeStore,
};
use components_sync_s2::model::conflict_resolution::ConflictResolution;
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s5::data_type_sync_bridge::{model_starting, DataTypeSyncBridge};
use components_sync_s5::entity_data::EntityData;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s1::cookie_util::CookieEnv;
use third_party_api::icu::Idna;
use url_s2::url_util::UrlFunctions;

/// `FloatingSsoSyncBridge::Observer`: told about the cookies that Sync changed.
pub trait FloatingSsoSyncBridgeObserver {
    /// `OnCookiesAddedOrUpdatedRemotely`.
    fn on_cookies_added_or_updated_remotely(&self, cookies: &[CanonicalCookie]);

    /// `OnCookiesRemovedRemotely`.
    fn on_cookies_removed_remotely(&self, cookies: &[CanonicalCookie]);
}

/// The dependencies of the cookie conversions of `cookie_sync_conversions`.
pub struct CookieConversionEnv<D: UrlFunctions> {
    /// The URL functions.
    pub deps: D,
    /// The IDNA tables, for the canonicalization of hosts.
    pub idna: Box<dyn Idna>,
    /// The public suffix list.
    pub suffixes: Box<dyn SuffixSet>,
    /// The feature flags.
    pub features: FeatureList,
    /// The histograms that the conversions record to.
    pub histograms: Histograms,
    /// Whether a subsampled histogram is recorded.
    pub should_record_subsampled: Box<dyn Fn() -> bool>,
    /// The clock, whose time is the `now` of the conversions.
    pub clock: Rc<dyn Clock>,
}

/// The store that holds the cookies, keyed by storage key.
type CookieStore<S> = DataTypeStoreWithInMemoryCache<CookieSpecifics, S>;

/// The `CookieEnv` of the conversions, at the time of the call.
fn cookie_env<D: UrlFunctions>(conversion_env: &CookieConversionEnv<D>) -> CookieEnv<'_, D> {
    CookieEnv {
        deps: &conversion_env.deps,
        idna: &*conversion_env.idna,
        suffixes: &*conversion_env.suffixes,
        features: &conversion_env.features,
        now: conversion_env.clock.now(),
        histograms: &conversion_env.histograms,
        should_record_subsampled: &*conversion_env.should_record_subsampled,
    }
}

/// The store, which must be initialized for the calls that use it.
fn store_ref<S: UnderlyingDataTypeStore>(store: &Option<Box<CookieStore<S>>>) -> &CookieStore<S> {
    match store {
        Some(store) => store.as_ref(),
        None => panic!("the store is not initialized"),
    }
}

/// The store, which must be initialized for the calls that use it.
fn store_mut<S: UnderlyingDataTypeStore>(
    store: &mut Option<Box<CookieStore<S>>>,
) -> &mut CookieStore<S> {
    match store {
        Some(store) => store.as_mut(),
        None => panic!("the store is not initialized"),
    }
}

/// `CreateEntityData`: the entity that holds `specifics`.
fn create_entity_data(specifics: &CookieSpecifics) -> Box<EntityData> {
    let mut entity_data = EntityData::new();
    entity_data.specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Cookie(
            specifics.clone(),
        )),
        ..EntitySpecifics::default()
    };
    entity_data.name = specifics.unique_key().to_string();
    Box::new(entity_data)
}

/// `FloatingSsoSyncBridge`.
pub struct FloatingSsoSyncBridge<P, S: UnderlyingDataTypeStore, D: UrlFunctions> {
    change_processor: P,
    conversion_env: CookieConversionEnv<D>,
    /// `store_`: reads and writes the data, and keeps the cookies in memory.
    /// Empty until the store is created.
    store: Option<Box<CookieStore<S>>>,
    /// Whether the data and the metadata were read from the disk.
    is_initial_data_read_finished: bool,
    on_store_commit_callback_for_test: Option<Box<dyn FnMut()>>,
    /// Whether `MergeFullSyncData()` was executed.
    merge_full_sync_data_finished: bool,
    on_merge_full_sync_data_callback: Option<Box<dyn FnOnce()>>,
    /// The cookies to add or update while the store or the processor is not
    /// ready, by storage key.
    deferred_cookie_additions: BTreeMap<String, CanonicalCookie>,
    /// The storage keys of the cookies to delete while the store or the
    /// processor is not ready.
    deferred_cookie_deletions: BTreeSet<String>,
    /// Storage keys of the cookies whose local version is kept in conflicts.
    keep_local_cookie_keys: BTreeSet<String>,
    /// The observers of the remote changes.
    observers: ObserverList<dyn FloatingSsoSyncBridgeObserver>,
    weak_self: Weak<RefCell<Self>>,
}

impl<P, S, D> FloatingSsoSyncBridge<P, S, D>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData> + 'static,
    S: UnderlyingDataTypeStore + 'static,
    D: UrlFunctions + 'static,
{
    /// `FloatingSsoSyncBridge(change_processor, create_store_callback)`. The
    /// store is created with `create_store`, and the bridge is ready to sync
    /// when the store has been read.
    pub fn new(
        change_processor: P,
        create_store: Box<dyn FnOnce(DataType, StoreCallback<S>)>,
        conversion_env: CookieConversionEnv<D>,
    ) -> Rc<RefCell<Self>>
    where
        P: DataTypeLocalChangeProcessor<Bridge = RefCell<Self>>,
    {
        let bridge = Rc::new(RefCell::new(Self {
            change_processor,
            conversion_env,
            store: None,
            is_initial_data_read_finished: false,
            on_store_commit_callback_for_test: None,
            merge_full_sync_data_finished: false,
            on_merge_full_sync_data_callback: None,
            deferred_cookie_additions: BTreeMap::new(),
            deferred_cookie_deletions: BTreeSet::new(),
            keep_local_cookie_keys: BTreeSet::new(),
            observers: ObserverList::default(),
            weak_self: Weak::new(),
        }));
        bridge.borrow_mut().weak_self = Rc::downgrade(&bridge);
        model_starting(&bridge);
        let weak = Rc::downgrade(&bridge);
        CookieStore::<S>::create_and_load(
            create_store,
            DataType::Cookies,
            Box::new(move |error, store, metadata_batch| {
                if let Some(bridge) = weak.upgrade() {
                    bridge
                        .borrow_mut()
                        .on_store_created(error, store, metadata_batch);
                }
            }),
        );
        bridge
    }

    /// `AddOrUpdateCookie(cookie)`: tells Sync about a local cookie, unless the
    /// store already holds an equivalent cookie.
    pub fn add_or_update_cookie(&mut self, cookie: &CanonicalCookie) {
        let Some(storage_key) = serialized_key(&cookie_env(&self.conversion_env), cookie) else {
            return;
        };
        if !self.is_initial_data_read_finished {
            self.deferred_cookie_deletions.remove(&storage_key);
            self.deferred_cookie_additions
                .insert(storage_key, cookie.clone());
            return;
        }
        let Some(specifics) = to_sync_proto(&cookie_env(&self.conversion_env), cookie) else {
            return;
        };
        // Avoid sending no-op changes to Sync.
        let unchanged = match store_ref(&self.store)
            .in_memory_data()
            .get(specifics.unique_key())
        {
            Some(local_specifics) => {
                from_sync_proto(&cookie_env(&self.conversion_env), local_specifics)
                    .is_some_and(|in_store| in_store.has_equivalent_data_members(cookie))
            }
            None => false,
        };
        if unchanged {
            return;
        }
        let mut batch = store_mut(&mut self.store).create_write_batch();
        // Add or update this entry in the store and in the model.
        self.change_processor.put(
            &storage_key,
            create_entity_data(&specifics),
            batch.get_metadata_change_list(),
        );
        batch.write_data(&storage_key, specifics);
        self.commit_to_store(batch);
    }

    /// `DeleteCookie(cookie)`: tells Sync that a local cookie was deleted.
    pub fn delete_cookie(&mut self, cookie: &CanonicalCookie) {
        let Some(storage_key) = serialized_key(&cookie_env(&self.conversion_env), cookie) else {
            return;
        };
        if !self.is_initial_data_read_finished {
            self.deferred_cookie_additions.remove(&storage_key);
            self.deferred_cookie_deletions.insert(storage_key);
            return;
        }
        self.delete_cookie_with_key(&storage_key);
    }

    /// `AddObserver(observer)`.
    pub fn add_observer(&mut self, observer: &Rc<dyn FloatingSsoSyncBridgeObserver>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver(observer)`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn FloatingSsoSyncBridgeObserver>) {
        self.observers.remove(observer);
    }

    /// `SetOnMergeFullSyncDataCallback(callback)`: `callback` runs at once if
    /// `MergeFullSyncData` was already called.
    pub fn set_on_merge_full_sync_data_callback(&mut self, callback: Box<dyn FnOnce()>) {
        if self.merge_full_sync_data_finished {
            callback();
            return;
        }
        self.on_merge_full_sync_data_callback = Some(callback);
    }

    /// `AddToLocallyPreferredCookies(storage_key)`: the local cookie with this
    /// storage key is not overridden by the remote cookie in a conflict.
    pub fn add_to_locally_preferred_cookies(&mut self, storage_key: &str) {
        self.keep_local_cookie_keys.insert(storage_key.to_string());
    }

    /// `CookieSpecificsInStore()`. The store must be initialized.
    pub fn cookie_specifics_in_store(&self) -> &BTreeMap<String, CookieSpecifics> {
        store_ref(&self.store).in_memory_data()
    }

    /// `IsInitialDataReadFinishedForTest()`.
    pub fn is_initial_data_read_finished_for_test(&self) -> bool {
        self.is_initial_data_read_finished
    }

    /// `SetOnStoreCommitCallbackForTest(callback)`.
    pub fn set_on_store_commit_callback_for_test(&mut self, callback: Box<dyn FnMut()>) {
        self.on_store_commit_callback_for_test = Some(callback);
    }

    /// `OnStoreCreated(error, store, metadata_batch)`.
    fn on_store_created(
        &mut self,
        error: Option<ModelError>,
        store: Option<Box<CookieStore<S>>>,
        metadata_batch: Option<Box<MetadataBatch>>,
    ) {
        if let Some(error) = error {
            self.change_processor.report_error(&error);
            self.deferred_cookie_additions.clear();
            self.deferred_cookie_deletions.clear();
            return;
        }
        let Some(store) = store else {
            panic!("the store was created without an error or a store");
        };
        self.store = Some(store);
        self.change_processor.model_ready_to_sync(
            metadata_batch.unwrap_or_else(|| Box::new(MetadataBatch::default())),
        );
        self.is_initial_data_read_finished = true;
        self.process_queued_cookies();
    }

    /// `ProcessQueuedCookies()`: adds the deferred cookies, then deletes the
    /// deferred deletions. A cookie in both queues is deleted.
    fn process_queued_cookies(&mut self) {
        let additions = std::mem::take(&mut self.deferred_cookie_additions);
        let deletions = std::mem::take(&mut self.deferred_cookie_deletions);
        for (storage_key, cookie) in additions {
            if deletions.contains(&storage_key) {
                continue;
            }
            self.add_or_update_cookie(&cookie);
        }
        for storage_key in deletions {
            self.delete_cookie_with_key(&storage_key);
        }
    }

    /// `OnStoreCommit(error)`.
    fn on_store_commit(&mut self, error: Option<ModelError>) {
        if let Some(callback) = self.on_store_commit_callback_for_test.as_mut() {
            callback();
        }
        if let Some(error) = error {
            self.change_processor.report_error(&error);
        }
    }

    /// `CommitToStore(batch)`.
    fn commit_to_store(&mut self, batch: CacheWriteBatch<CookieSpecifics>) {
        let weak = self.weak_self.clone();
        store_mut(&mut self.store).commit_write_batch(
            batch,
            Box::new(move |error| {
                if let Some(bridge) = weak.upgrade() {
                    bridge.borrow_mut().on_store_commit(error);
                }
            }) as CallbackWithResult,
        );
    }

    /// `IsCookieInStore(storage_key)`.
    fn is_cookie_in_store(&self, storage_key: &str) -> bool {
        store_ref(&self.store)
            .in_memory_data()
            .contains_key(storage_key)
    }

    /// `OnMergeFullSyncDataFinished()`.
    fn on_merge_full_sync_data_finished(&mut self) {
        if let Some(callback) = self.on_merge_full_sync_data_callback.take() {
            callback();
        }
        self.merge_full_sync_data_finished = true;
    }

    /// `DeleteCookieWithKey(storage_key)`: a key that is not in the store is
    /// not deleted, to avoid sending no-op changes to Sync.
    fn delete_cookie_with_key(&mut self, storage_key: &str) {
        if !self.is_cookie_in_store(storage_key) {
            return;
        }
        let mut batch = store_mut(&mut self.store).create_write_batch();
        self.change_processor.delete(
            storage_key,
            &DeletionOrigin::unspecified(),
            batch.get_metadata_change_list(),
        );
        batch.delete_data(storage_key);
        self.commit_to_store(batch);
    }
}

impl<P, S, D> DataTypeSyncBridge for FloatingSsoSyncBridge<P, S, D>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData> + 'static,
    S: UnderlyingDataTypeStore + 'static,
    D: UrlFunctions + 'static,
{
    type EntityChange = Box<EntityChange>;
    type CommitError = ();
    type FailedCommitResponse = ();
    type ChangeProcessor = P;

    /// `MergeFullSyncData`: the local cookies that the remote data does not
    /// override are sent to Sync, then the remote cookies are applied.
    fn merge_full_sync_data(
        &mut self,
        mut metadata_change_list: Box<dyn MetadataChangeList>,
        remote_entities: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let mut local_keys_to_upload: BTreeSet<String> = store_ref(&self.store)
            .in_memory_data()
            .keys()
            .cloned()
            .collect();
        // Drop the remote entities that lose to the local data. When the
        // remote data wins, the local key is not uploaded.
        let mut remote_to_apply = Vec::new();
        for change in remote_entities {
            let Some(local_key) = local_keys_to_upload.get(change.storage_key()).cloned() else {
                remote_to_apply.push(change);
                continue;
            };
            match self.resolve_conflict(&local_key, change.data()) {
                ConflictResolution::UseLocal => {}
                ConflictResolution::UseRemote => {
                    local_keys_to_upload.remove(&local_key);
                    remote_to_apply.push(change);
                }
                other => panic!("unexpected conflict resolution for a cookie: {other:?}"),
            }
        }
        // Send the local entities that remain to Sync.
        let to_upload: Vec<(String, CookieSpecifics)> = local_keys_to_upload
            .iter()
            .filter_map(|key| {
                store_ref(&self.store)
                    .in_memory_data()
                    .get(key)
                    .map(|specifics| (key.clone(), specifics.clone()))
            })
            .collect();
        for (storage_key, specifics) in to_upload {
            self.change_processor.put(
                &storage_key,
                create_entity_data(&specifics),
                metadata_change_list.as_mut(),
            );
        }
        // Add the remote entities to the local data.
        let result = self.apply_incremental_sync_changes(metadata_change_list, remote_to_apply);
        self.on_merge_full_sync_data_finished();
        result
    }

    /// `ApplyIncrementalSyncChanges`: applies the remote changes to the store,
    /// then tells the observers about them.
    fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let mut added_or_updated = Vec::new();
        let mut deleted = Vec::new();
        let mut batch = store_mut(&mut self.store).create_write_batch();
        {
            let env = cookie_env(&self.conversion_env);
            for change in &entity_changes {
                match change.change_type() {
                    ChangeType::Add | ChangeType::Update => {
                        let specifics = change.data().specifics.cookie();
                        // A change that does not convert to a cookie is not
                        // stored, since the store keeps only valid cookies.
                        if let Some(cookie) = from_sync_proto(&env, specifics) {
                            added_or_updated.push(cookie);
                            batch.write_data(change.storage_key(), specifics.clone());
                        }
                    }
                    ChangeType::Delete => {
                        let Some(local_specifics) = store_ref(&self.store)
                            .in_memory_data()
                            .get(change.storage_key())
                        else {
                            // Nothing to delete in the local store.
                            continue;
                        };
                        batch.delete_data(change.storage_key());
                        if let Some(cookie) = from_sync_proto(&env, local_specifics) {
                            deleted.push(cookie);
                        }
                    }
                }
            }
        }
        batch.take_metadata_changes_from(metadata_change_list);
        self.commit_to_store(batch);
        self.observers.notify(|observer| {
            // No need to notify about empty lists of changes.
            if !added_or_updated.is_empty() {
                observer.on_cookies_added_or_updated_remotely(&added_or_updated);
            }
            if !deleted.is_empty() {
                observer.on_cookies_removed_remotely(&deleted);
            }
        });
        None
    }

    /// `GetStorageKey`: the unique key of the cookie.
    fn get_storage_key(&self, entity_data: &EntityData) -> String {
        self.get_client_tag(entity_data)
    }

    /// `GetClientTag`: the unique key of the cookie.
    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        entity_data.specifics.cookie().unique_key().to_string()
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics`: clears all the fields, to
    /// avoid the memory and I/O cost of a copy of the data.
    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        _entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        EntitySpecifics::default()
    }

    /// `IsEntityDataValid`: the cookie converts to a `CanonicalCookie`.
    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        from_sync_proto(
            &cookie_env(&self.conversion_env),
            entity_data.specifics.cookie(),
        )
        .is_some()
    }

    /// `GetDataForCommit(storage_keys)`: the entities of the keys that are in
    /// the store.
    fn get_data_for_commit(
        &mut self,
        storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        let store = store_ref(&self.store);
        for storage_key in storage_keys {
            if let Some(specifics) = store.in_memory_data().get(&storage_key) {
                batch.put(&storage_key, create_entity_data(specifics));
            }
        }
        Box::new(batch)
    }

    /// `GetAllDataForDebugging`: all the entities of the store.
    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
        let mut batch = MutableDataBatch::new();
        for (storage_key, specifics) in store_ref(&self.store).in_memory_data() {
            batch.put(storage_key, create_entity_data(specifics));
        }
        Box::new(batch)
    }

    /// `ResolveConflict`: the kept local cookies win. Otherwise the default
    /// rule applies.
    fn resolve_conflict(&self, storage_key: &str, remote_data: &EntityData) -> ConflictResolution {
        if self.keep_local_cookie_keys.contains(storage_key) {
            return ConflictResolution::UseLocal;
        }
        // The default of `DataTypeSyncBridge::ResolveConflict`.
        if remote_data.is_deleted() {
            ConflictResolution::UseLocal
        } else {
            ConflictResolution::UseRemote
        }
    }

    fn change_processor(&self) -> &P {
        &self.change_processor
    }

    fn change_processor_mut(&mut self) -> &mut P {
        &mut self.change_processor
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, VecDeque};
    use std::rc::{Rc, Weak};

    use chrome_browser_s23::cookie_sync_conversions::{
        from_sync_proto, to_micros_since_windows_epoch,
    };
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::time::{Clock, TestClock, Time};
    use chromium_proto::components::sync::protocol::cookie_specifics::{
        CookieSpecifics, CookieSpecifics_CookiePriority, CookieSpecifics_CookieSameSite,
        CookieSpecifics_CookieSourceScheme, CookieSpecifics_CookieSourceType,
        CookieSpecifics_SerializedCookiePartitionKey,
    };
    use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
    use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
    use chromium_proto::wire::Message;
    use components_history_s2::model::entity_change::EntityChange;
    use components_sync_base_2::data_type::DataType;
    use components_sync_s1::base::client_tag_hash::ClientTagHash;
    use components_sync_s1::base::deletion_origin::DeletionOrigin;
    use components_sync_s14::model::data_type_store_base::{
        create_metadata_change_list, Record, RecordList, WriteBatch,
    };
    use components_sync_s14::model::data_type_store_with_in_memory_cache::{
        CallbackWithResult, ReadAllDataAndMetadataCallback, StoreCallback, UnderlyingDataTypeStore,
    };
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
    use components_sync_s2::model::metadata_batch::MetadataBatch;
    use components_sync_s2::model::metadata_change_list::MetadataChangeList;
    use components_sync_s2::model::model_error::ModelError;
    use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;
    use components_sync_s5::entity_data::EntityData;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_cookies_s1::canonical_cookie::CanonicalCookie;
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;

    use super::{
        create_entity_data, CookieConversionEnv, FloatingSsoSyncBridge,
        FloatingSsoSyncBridgeObserver,
    };

    // The helpers below are those of `cookie_sync_test_util`.

    const K0: &str = "https://toplevelsite.comtrueFirstNamewww.example.com/baz219";
    const K1: &str = "https://toplevelsite.comtrueSecondNamewww.example.com/baz219";
    const K2: &str = "https://toplevelsite.comtrueThirdNamewww.example.com/baz219";
    const K3: &str = "https://toplevelsite.comtrueFourthNamewww.example.com/baz219";
    const NAME_0: &str = "FirstName";
    const NAME_1: &str = "SecondName";
    const NAME_2: &str = "ThirdName";
    const NAME_3: &str = "FourthName";
    const VALUE_FOR_TESTS: &str = "TestValue";
    const DOMAIN_FOR_TESTS: &str = "www.example.com";
    const PATH_FOR_TESTS: &str = "/baz";
    const TOP_LEVEL_SITE_FOR_TESTING: &str = "https://toplevelsite.com";
    const PORT_FOR_TESTS: i32 = 19;

    /// The key and name of the cookie that the tests add as new.
    const NEW_UNIQUE_KEY: &str = "https://toplevelsite.comtrueNewNamewww.example.com/baz219";
    const NEW_NAME: &str = "NewName";

    /// The time of the cookies of the tests, which is the time of the clock.
    fn fixed_now() -> Time {
        TestClock::default().now()
    }

    /// `CreateCookieSpecificsForTest` with its default `persistent` of false:
    /// the cookie is a session cookie, whose expiry time is 0.
    fn create_cookie_specifics(
        unique_key: &str,
        name: &str,
        creation_time: Time,
    ) -> CookieSpecifics {
        let creation_micros = to_micros_since_windows_epoch(creation_time);
        CookieSpecifics {
            unique_key: Some(unique_key.to_string()),
            name: Some(name.to_string()),
            value: Some(VALUE_FOR_TESTS.to_string()),
            domain: Some(DOMAIN_FOR_TESTS.to_string()),
            path: Some(PATH_FOR_TESTS.to_string()),
            creation_time_windows_epoch_micros: Some(creation_micros),
            expiry_time_windows_epoch_micros: Some(0),
            last_access_time_windows_epoch_micros: Some(creation_micros),
            last_update_time_windows_epoch_micros: Some(creation_micros),
            secure: Some(true),
            httponly: Some(false),
            site_restrictions: Some(CookieSpecifics_CookieSameSite::UNSPECIFIED),
            priority: Some(CookieSpecifics_CookiePriority::MEDIUM),
            source_scheme: Some(CookieSpecifics_CookieSourceScheme::SECURE),
            partition_key: Some(CookieSpecifics_SerializedCookiePartitionKey {
                top_level_site: Some(TOP_LEVEL_SITE_FOR_TESTING.to_string()),
                has_cross_site_ancestor: Some(true),
                unknown_fields: Vec::new(),
            }),
            source_port: Some(PORT_FOR_TESTS),
            source_type: Some(CookieSpecifics_CookieSourceType::HTTP),
            unknown_fields: Vec::new(),
        }
    }

    /// `CreatePredefinedCookieSpecificsForTest(i, time)`.
    fn predefined(index: usize, creation_time: Time) -> CookieSpecifics {
        let (unique_key, name) = match index {
            0 => (K0, NAME_0),
            1 => (K1, NAME_1),
            2 => (K2, NAME_2),
            3 => (K3, NAME_3),
            _ => panic!("no predefined cookie {index}"),
        };
        create_cookie_specifics(unique_key, name, creation_time)
    }

    /// The `NoIdna` of the conversion tests: no host is converted.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// The environment of the conversions, with the clock of the tests.
    fn test_env() -> CookieConversionEnv<Url<'static>> {
        CookieConversionEnv {
            deps: Url::default(),
            idna: Box::new(NoIdna),
            suffixes: Box::new(RuleList::new(
                &["com", "net", "org", "uk", "gov.uk", "de", "vu"],
                &[],
            )),
            features: FeatureList::default(),
            histograms: Histograms::default(),
            should_record_subsampled: Box::new(|| true),
            clock: Rc::new(TestClock::default()),
        }
    }

    /// The canonical cookie of `specifics`.
    fn to_cookie(specifics: &CookieSpecifics) -> CanonicalCookie {
        let env = test_env();
        from_sync_proto(&super::cookie_env(&env), specifics)
            .unwrap_or_else(|| panic!("the cookie does not convert"))
    }

    /// `EntityData` of a cookie, for a change from the server.
    fn entity_data(specifics: &CookieSpecifics) -> EntityData {
        *create_entity_data(specifics)
    }

    fn metadata_change_list() -> Box<dyn MetadataChangeList> {
        create_metadata_change_list()
    }

    /// The state of the fake store. Its callbacks wait in `deferred` until the
    /// test runs them, as the callbacks of a real store come later.
    #[derive(Default)]
    struct StoreState {
        records: BTreeMap<String, Vec<u8>>,
        deferred: VecDeque<Box<dyn FnOnce()>>,
    }

    /// Runs the deferred callbacks until none is left. The state is not
    /// borrowed while a callback runs, since a callback uses the bridge.
    fn flush(state: &Rc<RefCell<StoreState>>) {
        loop {
            let task = state.borrow_mut().deferred.pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }

    /// The fake store. The writes are applied when the batch stages them, and
    /// the commit callback is deferred.
    struct FakeStore {
        state: Rc<RefCell<StoreState>>,
    }

    struct FakeWriteBatch {
        state: Rc<RefCell<StoreState>>,
        metadata_change_list: Box<dyn MetadataChangeList>,
    }

    impl WriteBatch for FakeWriteBatch {
        fn write_data(&mut self, id: &str, value: Vec<u8>) {
            self.state
                .borrow_mut()
                .records
                .insert(id.to_string(), value);
        }

        fn delete_data(&mut self, id: &str) {
            self.state.borrow_mut().records.remove(id);
        }

        fn get_metadata_change_list(&mut self) -> &mut dyn MetadataChangeList {
            self.metadata_change_list.as_mut()
        }
    }

    impl UnderlyingDataTypeStore for FakeStore {
        fn create_write_batch(&mut self) -> Box<dyn WriteBatch> {
            Box::new(FakeWriteBatch {
                state: Rc::clone(&self.state),
                metadata_change_list: metadata_change_list(),
            })
        }

        fn commit_write_batch(
            &mut self,
            _write_batch: Box<dyn WriteBatch>,
            callback: CallbackWithResult,
        ) {
            self.state
                .borrow_mut()
                .deferred
                .push_back(Box::new(move || callback(None)));
        }

        fn delete_all_data_and_metadata(
            &mut self,
            _metadata_change_list: Box<dyn MetadataChangeList>,
            callback: CallbackWithResult,
        ) {
            let state = Rc::clone(&self.state);
            self.state
                .borrow_mut()
                .deferred
                .push_back(Box::new(move || {
                    state.borrow_mut().records.clear();
                    callback(None);
                }));
        }

        fn read_all_data_and_metadata(
            self: Box<Self>,
            callback: ReadAllDataAndMetadataCallback<Self>,
        ) {
            let deferred = Rc::clone(&self.state);
            let records_state = Rc::clone(&self.state);
            deferred.borrow_mut().deferred.push_back(Box::new(move || {
                let records: RecordList = records_state
                    .borrow()
                    .records
                    .iter()
                    .map(|(id, value)| Record {
                        id: id.clone(),
                        value: value.clone(),
                    })
                    .collect();
                callback(self, None, Some(records), None);
            }));
        }
    }

    /// The store factory of the tests. The store is given to the callback
    /// when the state is flushed.
    fn store_factory(
        state: Rc<RefCell<StoreState>>,
    ) -> Box<dyn FnOnce(DataType, StoreCallback<FakeStore>)> {
        Box::new(move |_data_type, callback| {
            let store = FakeStore {
                state: Rc::clone(&state),
            };
            state
                .borrow_mut()
                .deferred
                .push_back(Box::new(move || callback(None, Some(Box::new(store)))));
        })
    }

    /// What the processor was asked to do.
    #[derive(Default)]
    struct ProcessorLog {
        puts: Vec<String>,
        deletes: Vec<String>,
        errors: usize,
    }

    type Bridge = FloatingSsoSyncBridge<FakeProcessor, FakeStore, Url<'static>>;

    /// The change processor of the tests. It records the calls.
    struct FakeProcessor {
        log: Rc<RefCell<ProcessorLog>>,
    }

    impl DataTypeLocalChangeProcessor for FakeProcessor {
        type EntityData = EntityData;
        type Bridge = RefCell<Bridge>;
        type ControllerDelegate = dyn DataTypeControllerDelegate<ActivationResponse = ()>;

        fn put(
            &mut self,
            storage_key: &str,
            _entity_data: Box<EntityData>,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            self.log.borrow_mut().puts.push(storage_key.to_string());
        }

        fn delete(
            &mut self,
            storage_key: &str,
            _origin: &DeletionOrigin,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            self.log.borrow_mut().deletes.push(storage_key.to_string());
        }

        fn update_storage_key(
            &mut self,
            _entity_data: &EntityData,
            _storage_key: &str,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            panic!("the bridge does not update storage keys");
        }

        fn untrack_entity_for_storage_key(&mut self, _storage_key: &str) {}

        fn untrack_entity_for_client_tag_hash(&mut self, _client_tag_hash: &ClientTagHash) {}

        fn get_all_tracked_storage_keys(&self) -> Vec<String> {
            Vec::new()
        }

        fn is_entity_unsynced(&self, _storage_key: &str) -> bool {
            false
        }

        fn get_entity_creation_time(&self, _storage_key: &str) -> Time {
            Time::default()
        }

        fn get_entity_modification_time(&self, _storage_key: &str) -> Time {
            Time::default()
        }

        fn on_model_starting(&mut self, _bridge: Weak<RefCell<Bridge>>) {}

        fn model_ready_to_sync(&mut self, _batch: Box<MetadataBatch>) {}

        fn is_tracking_metadata(&self) -> bool {
            true
        }

        fn report_error(&mut self, _error: &ModelError) {
            self.log.borrow_mut().errors += 1;
        }

        fn get_error(&self) -> Option<ModelError> {
            None
        }

        fn tracked_gaia_id(&self) -> GaiaId {
            GaiaId::default()
        }

        fn tracked_cache_guid(&self) -> String {
            String::new()
        }

        fn get_possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> &EntitySpecifics {
            panic!("the bridge does not use the trimmed remote specifics");
        }

        fn unique_position_after(
            &self,
            _storage_key_before: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            panic!("the bridge does not use unique positions");
        }

        fn unique_position_before(
            &self,
            _storage_key_after: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            panic!("the bridge does not use unique positions");
        }

        fn unique_position_between(
            &self,
            _storage_key_before: &str,
            _storage_key_after: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            panic!("the bridge does not use unique positions");
        }

        fn unique_position_for_initial_entity(
            &self,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            panic!("the bridge does not use unique positions");
        }

        fn get_unique_position_for_storage_key(&self, _storage_key: &str) -> UniquePosition {
            panic!("the bridge does not use unique positions");
        }

        fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
            Rc::downgrade(this)
        }

        fn get_controller_delegate(
            &mut self,
        ) -> Weak<dyn DataTypeControllerDelegate<ActivationResponse = ()>> {
            panic!("the bridge does not use the controller delegate");
        }
    }

    /// The observer of the tests. It records the sizes of the lists it gets.
    #[derive(Default)]
    struct FakeObserver {
        added_or_updated: RefCell<Vec<usize>>,
        removed: RefCell<Vec<usize>>,
    }

    impl FloatingSsoSyncBridgeObserver for FakeObserver {
        fn on_cookies_added_or_updated_remotely(&self, cookies: &[CanonicalCookie]) {
            self.added_or_updated.borrow_mut().push(cookies.len());
        }

        fn on_cookies_removed_remotely(&self, cookies: &[CanonicalCookie]) {
            self.removed.borrow_mut().push(cookies.len());
        }
    }

    /// The fixture of `FloatingSsoSyncBridgeTest`. The store holds the four
    /// predefined cookies when the fixture is created.
    struct Fixture {
        log: Rc<RefCell<ProcessorLog>>,
        bridge: Rc<RefCell<Bridge>>,
        observer: Rc<FakeObserver>,
        /// Keeps the observer alive, since the bridge holds it weakly.
        _observer_handle: Rc<dyn FloatingSsoSyncBridgeObserver>,
    }

    impl Fixture {
        fn new() -> Self {
            let store = Rc::new(RefCell::new(StoreState::default()));
            let log = Rc::new(RefCell::new(ProcessorLog::default()));
            let bridge = Bridge::new(
                FakeProcessor {
                    log: Rc::clone(&log),
                },
                store_factory(Rc::clone(&store)),
                test_env(),
            );
            let now = fixed_now();
            for index in 0..4 {
                let cookie = to_cookie(&predefined(index, now));
                bridge.borrow_mut().add_or_update_cookie(&cookie);
            }
            flush(&store);
            assert!(bridge.borrow().is_initial_data_read_finished_for_test());
            let entries = bridge.borrow().cookie_specifics_in_store().clone();
            assert_eq!(entries.len(), 4);
            for index in 0..4 {
                let specifics = predefined(index, now);
                assert_eq!(entries.get(specifics.unique_key()), Some(&specifics));
            }
            // The initial adds were sent to Sync. The tests check only later
            // calls.
            *log.borrow_mut() = ProcessorLog::default();
            let observer = Rc::new(FakeObserver::default());
            let _observer_handle: Rc<dyn FloatingSsoSyncBridgeObserver> = observer.clone();
            bridge.borrow_mut().add_observer(&_observer_handle);
            Self {
                log,
                bridge,
                observer,
                _observer_handle,
            }
        }

        /// A copy of the cookies in the store. A copy is used because a borrow
        /// of the bridge cannot live across the changes of a test.
        fn entries(&self) -> BTreeMap<String, CookieSpecifics> {
            self.bridge.borrow().cookie_specifics_in_store().clone()
        }

        fn take_puts(&self) -> Vec<String> {
            std::mem::take(&mut self.log.borrow_mut().puts)
        }

        fn take_deletes(&self) -> Vec<String> {
            std::mem::take(&mut self.log.borrow_mut().deletes)
        }

        fn take_added_or_updated(&self) -> Vec<usize> {
            std::mem::take(&mut self.observer.added_or_updated.borrow_mut())
        }

        fn take_removed(&self) -> Vec<usize> {
            std::mem::take(&mut self.observer.removed.borrow_mut())
        }

        fn apply(&self, changes: Vec<Box<EntityChange>>) {
            self.bridge
                .borrow_mut()
                .apply_incremental_sync_changes(metadata_change_list(), changes);
        }
    }

    /// Sorted copy of `keys`, to compare the unordered calls of the tests.
    fn sorted(keys: &[&str]) -> Vec<String> {
        let mut result: Vec<String> = keys.iter().map(|key| key.to_string()).collect();
        result.sort();
        result
    }

    /// `kKeyForTests`: a simple key for the tests that use only keys.
    const KEY_FOR_TESTS: &str = "test_key_value";

    #[test]
    fn get_storage_key() {
        let fx = Fixture::new();
        let entity = entity_data(&CookieSpecifics {
            unique_key: Some(KEY_FOR_TESTS.to_string()),
            ..CookieSpecifics::default()
        });
        assert_eq!(KEY_FOR_TESTS, fx.bridge.borrow().get_storage_key(&entity));
    }

    #[test]
    fn get_client_tag() {
        let fx = Fixture::new();
        let entity = entity_data(&CookieSpecifics {
            unique_key: Some(KEY_FOR_TESTS.to_string()),
            ..CookieSpecifics::default()
        });
        assert_eq!(KEY_FOR_TESTS, fx.bridge.borrow().get_client_tag(&entity));
    }

    #[test]
    fn get_data_for_commit() {
        let fx = Fixture::new();
        let entries = fx.entries();
        let mut batch = fx
            .bridge
            .borrow_mut()
            .get_data_for_commit(vec![K1.to_string(), K3.to_string()]);
        for key in [K1, K3] {
            assert!(batch.has_next());
            let (storage_key, data) = batch.next();
            assert_eq!(key, storage_key);
            assert_eq!(key, data.name);
            assert_eq!(Some(data.specifics.cookie()), entries.get(key));
        }
        // The batch holds no other elements.
        assert!(!batch.has_next());
    }

    #[test]
    fn get_data_for_debugging() {
        let fx = Fixture::new();
        let entries = fx.entries();
        let mut batch = fx.bridge.borrow_mut().get_all_data_for_debugging();
        let mut batch_size = 0;
        while batch.has_next() {
            batch_size += 1;
            let (storage_key, data) = batch.next();
            assert_eq!(entries.get(&storage_key), Some(data.specifics.cookie()));
            assert_eq!(storage_key, data.name);
        }
        assert_eq!(batch_size, entries.len());
    }

    #[test]
    fn apply_empty_change() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();
        fx.apply(Vec::new());
        assert!(fx.take_added_or_updated().is_empty());
        assert!(fx.take_removed().is_empty());
        assert_eq!(fx.entries(), initial_entries);
    }

    #[test]
    fn incremental_delete_and_add() {
        let fx = Fixture::new();
        let initial_size = fx.entries().len();
        assert!(fx.entries().contains_key(K0));

        // Delete the first entity.
        fx.apply(vec![EntityChange::create_delete(K0, EntityData::new())]);
        assert_eq!(fx.take_removed(), vec![1]);
        assert!(fx.take_added_or_updated().is_empty());
        assert_eq!(fx.entries().len(), initial_size - 1);
        assert!(!fx.entries().contains_key(K0));

        // Add the entity back.
        let cookie_proto = predefined(0, fixed_now());
        fx.apply(vec![EntityChange::create_add(
            K0,
            entity_data(&cookie_proto),
        )]);
        assert!(fx.take_removed().is_empty());
        assert_eq!(fx.take_added_or_updated(), vec![1]);
        let entries = fx.entries();
        assert_eq!(entries.len(), initial_size);
        assert_eq!(entries.get(K0), Some(&cookie_proto));
    }

    #[test]
    fn incremental_update() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();
        assert!(initial_entries.contains_key(K0));

        // Update the first entity.
        let mut updated_specifics = predefined(0, fixed_now());
        updated_specifics.value = Some("UpdatedValue".to_string());
        // The update is not the proto that the store had.
        assert_ne!(initial_entries.get(K0), Some(&updated_specifics));
        fx.apply(vec![EntityChange::create_update(
            K0,
            entity_data(&updated_specifics),
        )]);
        assert_eq!(fx.take_added_or_updated(), vec![1]);
        assert!(fx.take_removed().is_empty());

        // The first entry was updated and the others remained the same.
        let current_entries = fx.entries();
        assert_eq!(current_entries.len(), initial_entries.len());
        for (key, specifics) in &current_entries {
            if key == K0 {
                assert_eq!(specifics, &updated_specifics);
            } else {
                assert_eq!(Some(specifics), initial_entries.get(key));
            }
        }
    }

    #[test]
    fn server_asks_to_delete_non_present_cookie() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();
        // Nothing is deleted when the cookie is not in the store.
        fx.apply(vec![EntityChange::create_delete(
            "key not present in the store",
            EntityData::new(),
        )]);
        assert!(fx.take_removed().is_empty());
        assert!(fx.take_added_or_updated().is_empty());
        assert_eq!(fx.entries(), initial_entries);
    }

    #[test]
    fn merge_full_sync_data() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();

        // The callback is called when the merge is done.
        let merge_done = Rc::new(Cell::new(false));
        let merge_done_for_callback = Rc::clone(&merge_done);
        fx.bridge
            .borrow_mut()
            .set_on_merge_full_sync_data_callback(Box::new(move || {
                merge_done_for_callback.set(true)
            }));

        // The local version of the second cookie wins in the conflict.
        fx.bridge.borrow_mut().add_to_locally_preferred_cookies(K1);
        let new_value = "NewRemoteValue";
        let now = fixed_now();

        // Remote cookie which updates a local cookie.
        let mut updated_cookie = predefined(0, now);
        assert_ne!(updated_cookie.value(), new_value);
        updated_cookie.value = Some(new_value.to_string());
        // Remote cookie which does not update a local cookie.
        let mut rejected_remote_cookie = predefined(1, now);
        rejected_remote_cookie.value = Some(new_value.to_string());
        // Remote cookie which is new for the client.
        let new_remote_cookie = create_cookie_specifics(NEW_UNIQUE_KEY, NEW_NAME, now);
        assert!(!initial_entries.contains_key(NEW_UNIQUE_KEY));

        let remote_entities = vec![
            EntityChange::create_add(K0, entity_data(&updated_cookie)),
            EntityChange::create_add(K1, entity_data(&rejected_remote_cookie)),
            EntityChange::create_add(NEW_UNIQUE_KEY, entity_data(&new_remote_cookie)),
        ];
        fx.bridge
            .borrow_mut()
            .merge_full_sync_data(metadata_change_list(), remote_entities);

        // The local cookies that the remote data does not override are sent.
        assert_eq!(sorted_owned(fx.take_puts()), sorted(&[K1, K2, K3]));
        assert_eq!(fx.take_added_or_updated(), vec![2]);
        assert!(fx.take_removed().is_empty());

        let current_entries = fx.entries();
        assert_eq!(current_entries.len(), initial_entries.len() + 1);
        for (key, specifics) in &current_entries {
            if key == NEW_UNIQUE_KEY {
                assert_eq!(specifics, &new_remote_cookie);
            } else if key == K0 {
                assert_eq!(specifics, &updated_cookie);
            } else {
                assert_eq!(Some(specifics), initial_entries.get(key));
            }
        }
        assert!(merge_done.get());
    }

    #[test]
    fn merge_full_sync_data_callback_set_late() {
        let fx = Fixture::new();
        let new_remote_cookie = create_cookie_specifics(NEW_UNIQUE_KEY, NEW_NAME, fixed_now());
        fx.bridge.borrow_mut().merge_full_sync_data(
            metadata_change_list(),
            vec![EntityChange::create_add(
                NEW_UNIQUE_KEY,
                entity_data(&new_remote_cookie),
            )],
        );

        // The callback is called even though it is set after the merge.
        let merge_done = Rc::new(Cell::new(false));
        let merge_done_for_callback = Rc::clone(&merge_done);
        fx.bridge
            .borrow_mut()
            .set_on_merge_full_sync_data_callback(Box::new(move || {
                merge_done_for_callback.set(true)
            }));
        assert!(merge_done.get());
    }

    #[test]
    fn add_or_update_cookie() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();
        assert!(initial_entries.contains_key(K0));
        let now = fixed_now();

        // Update the first entity.
        let mut updated_specifics = predefined(0, now);
        updated_specifics.value = Some("UpdatedValue".to_string());
        let updated_cookie = to_cookie(&updated_specifics);
        fx.bridge.borrow_mut().add_or_update_cookie(&updated_cookie);
        assert_eq!(fx.take_puts(), vec![K0.to_string()]);

        // An identical cookie is not sent again.
        fx.bridge.borrow_mut().add_or_update_cookie(&updated_cookie);
        assert!(fx.take_puts().is_empty());

        // The first entry was updated and the others remained the same.
        let current_entries = fx.entries();
        assert_eq!(current_entries.len(), initial_entries.len());
        for (key, specifics) in &current_entries {
            if key == K0 {
                assert_eq!(specifics.value(), "UpdatedValue");
            } else {
                assert_eq!(Some(specifics), initial_entries.get(key));
            }
        }

        // Add a new entry.
        let new_specifics = create_cookie_specifics(NEW_UNIQUE_KEY, NEW_NAME, now);
        fx.bridge
            .borrow_mut()
            .add_or_update_cookie(&to_cookie(&new_specifics));
        assert_eq!(fx.take_puts(), vec![NEW_UNIQUE_KEY.to_string()]);

        let current_entries = fx.entries();
        assert_eq!(current_entries.len(), initial_entries.len() + 1);
        assert!(current_entries.contains_key(NEW_UNIQUE_KEY));
        for (key, specifics) in &current_entries {
            if key == NEW_UNIQUE_KEY {
                assert_eq!(specifics.name(), NEW_NAME);
            } else {
                assert_eq!(
                    specifics.name(),
                    initial_entries.get(key).map_or("", |s| s.name())
                );
            }
        }
    }

    #[test]
    fn delete_cookie() {
        let fx = Fixture::new();
        let initial_entries = fx.entries();
        assert!(initial_entries.contains_key(K0));

        // Deleting the first entity is sent to Sync.
        let first_cookie = to_cookie(&initial_entries.get(K0).cloned().unwrap_or_default());
        fx.bridge.borrow_mut().delete_cookie(&first_cookie);
        assert_eq!(fx.take_deletes(), vec![K0.to_string()]);
        assert_eq!(fx.entries().len(), initial_entries.len() - 1);

        // A repeated delete is not sent again.
        fx.bridge.borrow_mut().delete_cookie(&first_cookie);
        assert!(fx.take_deletes().is_empty());

        let current_entries = fx.entries();
        assert!(!current_entries.contains_key(K0));
        assert!(current_entries.contains_key(K1));
        assert!(current_entries.contains_key(K2));
        assert!(current_entries.contains_key(K3));
    }

    #[test]
    fn events_while_store_is_loading() {
        let store = Rc::new(RefCell::new(StoreState::default()));
        // A cookie in the store, which is deleted while the store loads.
        let delete_specifics = predefined(0, fixed_now());
        store.borrow_mut().records.insert(
            delete_specifics.unique_key().to_string(),
            delete_specifics.encode(),
        );

        let log = Rc::new(RefCell::new(ProcessorLog::default()));
        let bridge = Bridge::new(
            FakeProcessor {
                log: Rc::clone(&log),
            },
            store_factory(Rc::clone(&store)),
            test_env(),
        );

        // Delete an existing item from the store.
        bridge
            .borrow_mut()
            .delete_cookie(&to_cookie(&delete_specifics));

        // Add a cookie before the store is loaded, to test the queue.
        let commits = Rc::new(Cell::new(0));
        let commits_for_callback = Rc::clone(&commits);
        bridge
            .borrow_mut()
            .set_on_store_commit_callback_for_test(Box::new(move || {
                commits_for_callback.set(commits_for_callback.get() + 1)
            }));
        let add_specifics = predefined(1, fixed_now());
        bridge
            .borrow_mut()
            .add_or_update_cookie(&to_cookie(&add_specifics));

        // Add another cookie and remove it from the queue before the store
        // loads.
        let new_specifics = create_cookie_specifics(NEW_UNIQUE_KEY, NEW_NAME, fixed_now());
        let new_cookie = to_cookie(&new_specifics);
        bridge.borrow_mut().add_or_update_cookie(&new_cookie);
        bridge.borrow_mut().delete_cookie(&new_cookie);

        // Finish loading the store, and the commits of the bridge.
        flush(&store);
        assert!(bridge.borrow().is_initial_data_read_finished_for_test());
        assert_eq!(commits.get(), 2);

        // Only the second cookie is in the store.
        let current_entries = bridge.borrow().cookie_specifics_in_store().clone();
        assert_eq!(current_entries.len(), 1);
        assert!(current_entries.contains_key(K1));
        assert!(!current_entries.contains_key(K0));
        assert!(!current_entries.contains_key(NEW_UNIQUE_KEY));
    }

    /// Sorted copy of owned `keys`.
    fn sorted_owned(mut keys: Vec<String>) -> Vec<String> {
        keys.sort();
        keys
    }
}
