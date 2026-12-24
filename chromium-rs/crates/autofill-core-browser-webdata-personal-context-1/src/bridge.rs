// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `PersonalContextEntityMetadataSyncBridge`: the in-memory suppression
//! and confirmation records, their persistence through the store, and the
//! merging of remote changes.
//!
//! The bridge does not implement the `DataTypeSyncBridge` trait, which belongs
//! to another slice. Its sync methods are plain methods with the same names and
//! behaviour. See the crate documentation for the differences.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::rc::{Rc, Weak};

use chromium_base::time::Time;

use crate::env::Environment;
use crate::proto::{AutofillEntitySuppressionSpecifics, EntitySuppressionKey};
use crate::sync::{
    ChangeAction, ChangeProcessor, DataRecord, DataTypeStore, Encryptor, EntityChange, EntityData,
    EntitySpecifics, LoadDropReason, MetadataBatch, MetadataChangeList, ModelError, WriteBatch,
};
use crate::util::{
    are_entity_confirmation_specifics_valid, are_entity_suppression_specifics_valid,
    create_entity_confirmation_hash_from_specifics,
    create_entity_data_from_entity_confirmation_hash, create_entity_data_from_specifics,
    create_entity_suppression_hash_from_specifics, create_specifics_from_entity_confirmation_hash,
    create_specifics_from_entity_suppression_hash, get_entity_suppression_hash,
    migrate_legacy_suppression_specifics_if_needed, time_from_windows_epoch_micros,
    trim_autofill_entity_suppression_specifics_data_for_caching, EntityConfirmationHash,
    EntitySuppressionEntry, EntitySuppressionHash,
};

/// The maximum number of suppression records. When exceeded, the oldest records
/// are deleted from local storage and Sync.
const MAX_SUPPRESSIONS: usize = 1000;

/// The maximum number of confirmation records. Same rule as
/// [`MAX_SUPPRESSIONS`].
const MAX_CONFIRMATIONS: usize = 1000;

/// `PersonalContextEntityMetadataSyncBridge::Observer`.
pub trait Observer {
    /// Called when suppressions have been loaded or changed.
    fn on_suppressions_changed(&self) {}
}

/// The stored metadata of one record.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EntryMetadata {
    guid: String,
    creation_time: Time,
    /// Set if the record carries the legacy `entity_suppression_key`, so that
    /// the key is written back for older clients that still read it. Legacy
    /// entries are covered by crbug.com/501036619.
    legacy_key: Option<EntitySuppressionKey>,
}

fn create_entry_metadata(specifics: &AutofillEntitySuppressionSpecifics) -> EntryMetadata {
    EntryMetadata {
        guid: specifics.guid().to_string(),
        creation_time: time_from_windows_epoch_micros(
            specifics.creation_time_windows_epoch_micros.unwrap_or(0),
        ),
        legacy_key: specifics.entity_suppression_key.clone(),
    }
}

/// The result of inserting an entry with `insert_or_resolve_conflict()`.
struct ConflictResult {
    /// True if the key was not in the map before.
    entry_added: bool,
    /// True if the new metadata was inserted, or replaced the existing entry.
    kept_new_entry: bool,
    /// The GUID that lost a conflict with another GUID for the same key.
    guid_to_evict: Option<String>,
}

/// Inserts `(key, new_metadata)` into `metadata_map`. If another GUID already
/// has the key, the smaller GUID wins, so that all clients keep the same record.
fn insert_or_resolve_conflict<K: Ord + Copy>(
    key: K,
    new_metadata: EntryMetadata,
    metadata_map: &mut BTreeMap<K, EntryMetadata>,
) -> ConflictResult {
    match metadata_map.entry(key) {
        Entry::Vacant(vacant) => {
            // New entry, not yet tracked in `metadata_map`.
            vacant.insert(new_metadata);
            ConflictResult {
                entry_added: true,
                kept_new_entry: true,
                guid_to_evict: None,
            }
        }
        Entry::Occupied(mut occupied) => {
            let existing = occupied.get_mut();
            if existing.guid == new_metadata.guid {
                // The same record, for example a local entry that Sync also
                // returned in the initial merge. Refresh its metadata in place.
                *existing = new_metadata;
                return ConflictResult {
                    entry_added: false,
                    kept_new_entry: true,
                    guid_to_evict: None,
                };
            }
            // Two distinct records map to the same key. The smaller GUID wins.
            if new_metadata.guid < existing.guid {
                let replaced = std::mem::replace(existing, new_metadata);
                return ConflictResult {
                    entry_added: false,
                    kept_new_entry: true,
                    guid_to_evict: Some(replaced.guid),
                };
            }
            ConflictResult {
                entry_added: false,
                kept_new_entry: false,
                guid_to_evict: Some(new_metadata.guid),
            }
        }
    }
}

/// Deletes `guid` from the store and from Sync.
fn delete_entry_from_store_and_sync<C: ChangeProcessor>(
    processor: &mut C,
    guid: &str,
    batch: &mut WriteBatch,
) {
    batch.delete_data(guid);
    // This is a no-op for local-only keys during a full merge and before the
    // initial sync, since the processor does not track them.
    processor.delete(guid, &mut batch.metadata_change_list);
}

/// The encrypted form of `specifics`, or `None` if encryption is not available.
fn encrypt_specifics<E: Encryptor>(
    encryptor: Option<&E>,
    specifics: &AutofillEntitySuppressionSpecifics,
) -> Option<Vec<u8>> {
    encryptor?.encrypt_string(&specifics.serialize())
}

/// Writes `specifics` to the store and tells Sync about it.
fn write_entry_to_store_and_sync<C: ChangeProcessor, E: Encryptor>(
    processor: &mut C,
    encryptor: Option<&E>,
    specifics: &AutofillEntitySuppressionSpecifics,
    batch: &mut WriteBatch,
) {
    let Some(encrypted) = encrypt_specifics(encryptor, specifics) else {
        // Records are only stored with encryption. Report the error, so that
        // Sync does not wait for this data type.
        processor.report_error(ModelError::AutofillEntitySuppressionEncryptionUnavailable);
        return;
    };
    batch.write_data(specifics.guid(), encrypted);
    processor.put(
        specifics.guid(),
        create_entity_data_from_specifics(specifics),
        &mut batch.metadata_change_list,
    );
}

/// Deletes the oldest entries of `metadata_map` from the store and from Sync, until
/// at most `max_entries` remain. For equal creation times, the entry with the
/// smaller GUID is kept, so that all clients delete the same entries. Returns
/// whether any entry was deleted.
fn delete_oldest_entries_above_limit<K: Ord + Copy, C: ChangeProcessor>(
    processor: &mut C,
    metadata_map: &mut BTreeMap<K, EntryMetadata>,
    max_entries: usize,
    batch: &mut WriteBatch,
) -> bool {
    if metadata_map.len() <= max_entries {
        return false;
    }
    let delete_count = metadata_map.len() - max_entries;

    // Oldest first. For equal creation times, larger GUIDs come first, so that
    // the smaller ones are kept.
    let guids_to_delete: BTreeSet<String> = {
        let mut ordered: Vec<&EntryMetadata> = metadata_map.values().collect();
        ordered.sort_by(|a, b| {
            a.creation_time
                .cmp(&b.creation_time)
                .then_with(|| b.guid.cmp(&a.guid))
        });
        ordered
            .iter()
            .take(delete_count)
            .map(|metadata| metadata.guid.clone())
            .collect()
    };

    metadata_map.retain(|_, metadata| {
        if !guids_to_delete.contains(&metadata.guid) {
            return true;
        }
        delete_entry_from_store_and_sync(processor, &metadata.guid, batch);
        false
    });
    true
}

/// Applies a remote entry: inserts `key` into `metadata_map`, deletes an evicted
/// duplicate from the store and from Sync, and writes the encrypted specifics if
/// the new entry was kept. Returns `true` if `key` was not in `metadata_map`.
fn apply_remote_entry<K: Ord + Copy, C: ChangeProcessor, E: Encryptor>(
    processor: &mut C,
    encryptor: Option<&E>,
    storage_key: &str,
    specifics: &AutofillEntitySuppressionSpecifics,
    key: K,
    metadata_map: &mut BTreeMap<K, EntryMetadata>,
    batch: &mut WriteBatch,
) -> bool {
    // The storage key is the GUID of the record. A mismatch is ignored, because
    // the C++ check that stops the process is not an option here.
    if storage_key != specifics.guid() {
        return false;
    }
    let result = insert_or_resolve_conflict(key, create_entry_metadata(specifics), metadata_map);
    if let Some(guid) = &result.guid_to_evict {
        delete_entry_from_store_and_sync(processor, guid, batch);
    }
    if result.kept_new_entry {
        match encrypt_specifics(encryptor, specifics) {
            Some(encrypted) => batch.write_data(storage_key, encrypted),
            None => {
                processor.report_error(ModelError::AutofillEntitySuppressionEncryptionUnavailable)
            }
        }
    }
    result.entry_added
}

/// The counts of entries removed by `delete_oldest_entries_above_limits()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct EvictedEntriesResult {
    deleted_suppressions: bool,
    deleted_confirmations: bool,
}

/// The state that the bridge keeps. It is kept apart from the observers and the
/// loading flags, so that the helpers can borrow its fields one at a time.
struct Core<S, C, E, V> {
    env: V,
    change_processor: C,
    store: Option<S>,
    encryptor: Option<E>,
    /// In-memory mapping from `EntitySuppressionHash` to its metadata.
    suppression_metadata_by_entry: BTreeMap<EntitySuppressionHash, EntryMetadata>,
    /// In-memory mapping from `EntityConfirmationHash` to its metadata.
    confirmation_metadata_by_entry: BTreeMap<EntityConfirmationHash, EntryMetadata>,
}

impl<S, C, E, V> Core<S, C, E, V>
where
    S: DataTypeStore,
    C: ChangeProcessor,
    E: Encryptor,
    V: Environment,
{
    /// The cached, trimmed specifics of `guid`. The default if there are none.
    fn possibly_trimmed_specifics(&self, guid: &str) -> AutofillEntitySuppressionSpecifics {
        self.change_processor
            .possibly_trimmed_remote_specifics(guid)
            .autofill_entity_suppression
            .unwrap_or_default()
    }

    fn create_suppression_entity_data(
        &self,
        hash: EntitySuppressionHash,
        metadata: &EntryMetadata,
    ) -> EntityData {
        let mut specifics = create_specifics_from_entity_suppression_hash(
            &metadata.guid,
            hash,
            metadata.creation_time,
            &self.possibly_trimmed_specifics(&metadata.guid),
        );
        if let Some(key) = &metadata.legacy_key {
            specifics.entity_suppression_key = Some(key.clone());
        }
        create_entity_data_from_specifics(&specifics)
    }

    fn create_confirmation_entity_data(
        &self,
        hash: EntityConfirmationHash,
        metadata: &EntryMetadata,
    ) -> EntityData {
        create_entity_data_from_entity_confirmation_hash(
            &metadata.guid,
            hash,
            metadata.creation_time,
            &self.possibly_trimmed_specifics(&metadata.guid),
        )
    }

    /// Stages the deletion of the entries that exceed the limits.
    fn delete_oldest_entries_above_limits(
        &mut self,
        batch: &mut WriteBatch,
    ) -> EvictedEntriesResult {
        EvictedEntriesResult {
            deleted_suppressions: delete_oldest_entries_above_limit(
                &mut self.change_processor,
                &mut self.suppression_metadata_by_entry,
                MAX_SUPPRESSIONS,
                batch,
            ),
            deleted_confirmations: delete_oldest_entries_above_limit(
                &mut self.change_processor,
                &mut self.confirmation_metadata_by_entry,
                MAX_CONFIRMATIONS,
                batch,
            ),
        }
    }

    /// Applies one remote suppression or confirmation. Returns `true` if a new
    /// suppression was added. Confirmations never count.
    fn apply_remote_specifics(
        &mut self,
        storage_key: &str,
        specifics: &AutofillEntitySuppressionSpecifics,
        batch: &mut WriteBatch,
    ) -> bool {
        if let Some(hash) = create_entity_suppression_hash_from_specifics(&self.env, specifics) {
            return apply_remote_entry(
                &mut self.change_processor,
                self.encryptor.as_ref(),
                storage_key,
                specifics,
                hash,
                &mut self.suppression_metadata_by_entry,
                batch,
            );
        }
        if let Some(hash) = create_entity_confirmation_hash_from_specifics(specifics) {
            apply_remote_entry(
                &mut self.change_processor,
                self.encryptor.as_ref(),
                storage_key,
                specifics,
                hash,
                &mut self.confirmation_metadata_by_entry,
                batch,
            );
        }
        false
    }

    /// Puts the local entries that Sync did not return in the merge.
    fn upload_local_only_entries(
        &mut self,
        synced_remote_guids: &HashSet<String>,
        batch: &mut WriteBatch,
    ) {
        for (hash, metadata) in &self.suppression_metadata_by_entry {
            if synced_remote_guids.contains(&metadata.guid) {
                continue;
            }
            let data = self.create_suppression_entity_data(*hash, metadata);
            self.change_processor
                .put(&metadata.guid, data, &mut batch.metadata_change_list);
        }
        for (hash, metadata) in &self.confirmation_metadata_by_entry {
            if synced_remote_guids.contains(&metadata.guid) {
                continue;
            }
            let data = self.create_confirmation_entity_data(*hash, metadata);
            self.change_processor
                .put(&metadata.guid, data, &mut batch.metadata_change_list);
        }
    }

    /// All records as `(storage key, data)`, suppressions first.
    fn get_all_data(&self) -> Vec<(String, EntityData)> {
        let mut data = Vec::with_capacity(
            self.suppression_metadata_by_entry.len() + self.confirmation_metadata_by_entry.len(),
        );
        for (hash, metadata) in &self.suppression_metadata_by_entry {
            data.push((
                metadata.guid.clone(),
                self.create_suppression_entity_data(*hash, metadata),
            ));
        }
        for (hash, metadata) in &self.confirmation_metadata_by_entry {
            data.push((
                metadata.guid.clone(),
                self.create_confirmation_entity_data(*hash, metadata),
            ));
        }
        data
    }

    /// Commits `batch` to the store. Errors go to the change processor.
    fn commit(&mut self, batch: WriteBatch) {
        let Some(store) = self.store.as_mut() else {
            return;
        };
        if let Some(error) = store.commit_write_batch(batch) {
            self.change_processor.report_error(error);
        }
    }

    /// Decrypts and parses one stored record.
    fn decrypt_record(
        &self,
        value: &[u8],
    ) -> Result<AutofillEntitySuppressionSpecifics, LoadDropReason> {
        let encryptor = self
            .encryptor
            .as_ref()
            .ok_or(LoadDropReason::DecryptionFailed)?;
        let plaintext = encryptor
            .decrypt_string(value)
            .ok_or(LoadDropReason::DecryptionFailed)?;
        AutofillEntitySuppressionSpecifics::parse(&plaintext).ok_or(LoadDropReason::ParseFailed)
    }

    /// Runs the cleanup after loading: evicts duplicates, enforces the limits and
    /// writes the migrated records.
    fn apply_post_load_cleanup(
        &mut self,
        guids_to_evict: &[String],
        records_to_migrate: &[AutofillEntitySuppressionSpecifics],
    ) {
        if self.suppression_metadata_by_entry.is_empty()
            && self.confirmation_metadata_by_entry.is_empty()
        {
            // Nothing was loaded, or the sync was disabled while loading.
            return;
        }

        let mut batch = WriteBatch::default();
        let mut batch_modified = false;

        for guid in guids_to_evict {
            delete_entry_from_store_and_sync(&mut self.change_processor, guid, &mut batch);
            batch_modified = true;
        }

        // Builds without the limit might have stored more entries.
        let evicted = self.delete_oldest_entries_above_limits(&mut batch);
        batch_modified |= evicted.deleted_suppressions || evicted.deleted_confirmations;

        if !records_to_migrate.is_empty() {
            // Migrate only records that survived both the duplicate resolution
            // and the limit.
            let surviving_guids: BTreeSet<String> = self
                .suppression_metadata_by_entry
                .values()
                .map(|metadata| metadata.guid.clone())
                .collect();
            for migrated in records_to_migrate {
                if !surviving_guids.contains(migrated.guid()) {
                    continue;
                }
                write_entry_to_store_and_sync(
                    &mut self.change_processor,
                    self.encryptor.as_ref(),
                    migrated,
                    &mut batch,
                );
                batch_modified = true;
            }
        }

        if batch_modified {
            self.commit(batch);
        }
    }
}

/// The bridge for the `AUTOFILL_ENTITY_SUPPRESSION` data type.
///
/// Create it with [`Self::new`], then deliver the two asynchronous results
/// with [`Self::on_store_created`] and [`Self::on_encryptor_ready`]. Loading
/// starts when both have been delivered, as in the C++ barrier. Suppressions
/// are only changed once the bridge is loaded.
pub struct PersonalContextEntityMetadataSyncBridge<S, C, E, V> {
    core: Core<S, C, E, V>,
    /// The number of services that have not been delivered yet. Loading starts
    /// when it reaches zero, as with `base::BarrierClosure`.
    pending_services: u8,
    is_loaded: bool,
    observers: Vec<Weak<dyn Observer>>,
}

impl<S, C, E, V> PersonalContextEntityMetadataSyncBridge<S, C, E, V>
where
    S: DataTypeStore,
    C: ChangeProcessor,
    E: Encryptor,
    V: Environment,
{
    /// Creates a bridge that is not loaded yet.
    pub fn new(change_processor: C, env: V) -> Self {
        Self {
            core: Core {
                env,
                change_processor,
                store: None,
                encryptor: None,
                suppression_metadata_by_entry: BTreeMap::new(),
                confirmation_metadata_by_entry: BTreeMap::new(),
            },
            pending_services: 2,
            is_loaded: false,
            observers: Vec::new(),
        }
    }

    /// Delivers the store. An error is reported to the change processor.
    pub fn on_store_created(&mut self, store: Result<S, ModelError>) {
        match store {
            Ok(store) => self.core.store = Some(store),
            Err(error) => self.core.change_processor.report_error(error),
        }
        self.barrier_step();
    }

    /// Delivers the encryptor. If encryption is not available, the error is
    /// reported and the bridge does not load.
    pub fn on_encryptor_ready(&mut self, encryptor: E) {
        if encryptor.is_encryption_available() {
            self.core.encryptor = Some(encryptor);
        } else {
            // Suppressions cannot be stored without encryption. Report an error
            // so that Sync does not wait for this data type to load.
            self.core
                .change_processor
                .report_error(ModelError::AutofillEntitySuppressionEncryptionUnavailable);
        }
        self.barrier_step();
    }

    fn barrier_step(&mut self) {
        self.pending_services = self.pending_services.saturating_sub(1);
        if self.pending_services == 0 {
            self.on_required_services_ready();
        }
    }

    fn on_required_services_ready(&mut self) {
        if self.core.store.is_none() || self.core.encryptor.is_none() {
            return;
        }
        let result = match self.core.store.as_mut() {
            Some(store) => store.read_all_data_and_metadata(),
            None => return,
        };
        self.on_read_all_data_and_metadata(result);
    }

    /// `AddObserver()`. The bridge keeps only a weak reference, as the C++
    /// observer list does for its checked observers.
    pub fn add_observer(&mut self, observer: &Rc<dyn Observer>) {
        self.observers.push(Rc::downgrade(observer));
    }

    /// `RemoveObserver()`. Removes the first registration of `observer`.
    pub fn remove_observer(&mut self, observer: &Rc<dyn Observer>) {
        let target = Rc::downgrade(observer);
        if let Some(position) = self.observers.iter().position(|weak| weak.ptr_eq(&target)) {
            self.observers.remove(position);
        }
    }

    fn notify_suppressions_changed(&mut self) {
        self.observers.retain(|weak| weak.strong_count() > 0);
        for weak in &self.observers {
            if let Some(observer) = weak.upgrade() {
                observer.on_suppressions_changed();
            }
        }
    }

    /// `Suppress()`. Adds a suppression for `entry`, with a new GUID. If this
    /// exceeds the limit, the oldest suppressions are deleted. Returns `false`
    /// if the bridge is not loaded or Sync is not tracking metadata, or if
    /// `entry` was already suppressed. Returns `true` if the suppressions
    /// changed.
    pub fn suppress(&mut self, entry: &EntitySuppressionEntry) -> bool {
        if !self.is_loaded || !self.core.change_processor.is_tracking_metadata() {
            return false;
        }
        if self.is_suppressed(entry) {
            return false;
        }

        let hash = get_entity_suppression_hash(&self.core.env, entry);
        let guid = self.core.env.new_guid();
        let creation_time = self.core.env.now();
        let specifics = create_specifics_from_entity_suppression_hash(
            &guid,
            hash,
            creation_time,
            &self.core.possibly_trimmed_specifics(&guid),
        );

        self.core.suppression_metadata_by_entry.insert(
            hash,
            EntryMetadata {
                guid,
                creation_time,
                legacy_key: None,
            },
        );

        let mut batch = WriteBatch::default();
        write_entry_to_store_and_sync(
            &mut self.core.change_processor,
            self.core.encryptor.as_ref(),
            &specifics,
            &mut batch,
        );
        delete_oldest_entries_above_limit(
            &mut self.core.change_processor,
            &mut self.core.suppression_metadata_by_entry,
            MAX_SUPPRESSIONS,
            &mut batch,
        );
        self.core.commit(batch);

        self.notify_suppressions_changed();
        true
    }

    /// `Unsuppress()`. Deletes the suppression of `entry`. Returns `false` if the
    /// bridge is not loaded, Sync is not tracking metadata, or there is no such
    /// suppression. Returns `true` if the suppressions changed.
    pub fn unsuppress(&mut self, entry: &EntitySuppressionEntry) -> bool {
        if !self.is_loaded || !self.core.change_processor.is_tracking_metadata() {
            return false;
        }
        let hash = get_entity_suppression_hash(&self.core.env, entry);
        let Some(metadata) = self.core.suppression_metadata_by_entry.remove(&hash) else {
            return false;
        };

        let mut batch = WriteBatch::default();
        delete_entry_from_store_and_sync(
            &mut self.core.change_processor,
            &metadata.guid,
            &mut batch,
        );
        self.core.commit(batch);

        self.notify_suppressions_changed();
        true
    }

    /// `Confirm()`. Adds a confirmation for `hash`, with a new GUID. If this
    /// exceeds the limit, the oldest confirmations are deleted. Returns `false`
    /// if the bridge is not loaded, Sync is not tracking metadata, or `hash` was
    /// already confirmed. Returns `true` if the confirmations changed.
    pub fn confirm(&mut self, hash: EntityConfirmationHash) -> bool {
        if !self.is_loaded || !self.core.change_processor.is_tracking_metadata() {
            return false;
        }
        if self.is_confirmed(hash) {
            return false;
        }

        let guid = self.core.env.new_guid();
        let creation_time = self.core.env.now();
        let specifics = create_specifics_from_entity_confirmation_hash(
            &guid,
            hash,
            creation_time,
            &self.core.possibly_trimmed_specifics(&guid),
        );

        self.core.confirmation_metadata_by_entry.insert(
            hash,
            EntryMetadata {
                guid,
                creation_time,
                legacy_key: None,
            },
        );

        let mut batch = WriteBatch::default();
        write_entry_to_store_and_sync(
            &mut self.core.change_processor,
            self.core.encryptor.as_ref(),
            &specifics,
            &mut batch,
        );
        delete_oldest_entries_above_limit(
            &mut self.core.change_processor,
            &mut self.core.confirmation_metadata_by_entry,
            MAX_CONFIRMATIONS,
            &mut batch,
        );
        self.core.commit(batch);
        true
    }

    /// `ClearEntries()`. Deletes the suppressions and confirmations created in
    /// the inclusive range `[delete_begin, delete_end]`. A null bound is open. Returns
    /// `false` if the bridge is not loaded or no entry matched. Returns `true` if
    /// any entry was removed.
    pub fn clear_entries(&mut self, delete_begin: Time, delete_end: Time) -> bool {
        if !self.is_loaded {
            return false;
        }
        let begin = if delete_begin.is_null() {
            time_from_windows_epoch_micros(i64::MIN)
        } else {
            delete_begin
        };
        let end = if delete_end.is_null() {
            Time::MAX
        } else {
            delete_end
        };
        let in_range = |created: Time| created >= begin && created <= end;

        let mut batch = WriteBatch::default();
        let processor = &mut self.core.change_processor;
        let mut removed_suppressions = 0usize;
        self.core
            .suppression_metadata_by_entry
            .retain(|_, metadata| {
                if !in_range(metadata.creation_time) {
                    return true;
                }
                delete_entry_from_store_and_sync(processor, &metadata.guid, &mut batch);
                removed_suppressions += 1;
                false
            });
        let mut removed_confirmations = 0usize;
        self.core
            .confirmation_metadata_by_entry
            .retain(|_, metadata| {
                if !in_range(metadata.creation_time) {
                    return true;
                }
                delete_entry_from_store_and_sync(processor, &metadata.guid, &mut batch);
                removed_confirmations += 1;
                false
            });

        if removed_suppressions == 0 && removed_confirmations == 0 {
            return false;
        }
        self.core.commit(batch);

        if removed_suppressions > 0 {
            self.notify_suppressions_changed();
        }
        true
    }

    /// `GetSuppressions()`: the hashes of all suppressions, sorted.
    pub fn get_suppressions(&self) -> BTreeSet<EntitySuppressionHash> {
        self.core
            .suppression_metadata_by_entry
            .keys()
            .copied()
            .collect()
    }

    /// `IsSuppressed()`: whether `entry` is suppressed.
    pub fn is_suppressed(&self, entry: &EntitySuppressionEntry) -> bool {
        let hash = get_entity_suppression_hash(&self.core.env, entry);
        self.core.suppression_metadata_by_entry.contains_key(&hash)
    }

    /// `GetConfirmations()`: the hashes of all confirmations, sorted.
    pub fn get_confirmations(&self) -> BTreeSet<EntityConfirmationHash> {
        self.core
            .confirmation_metadata_by_entry
            .keys()
            .copied()
            .collect()
    }

    /// `IsConfirmed()`: whether `hash` is confirmed.
    pub fn is_confirmed(&self, hash: EntityConfirmationHash) -> bool {
        self.core.confirmation_metadata_by_entry.contains_key(&hash)
    }

    /// `CountEntriesCreatedBetween()`. Counts the suppressions and confirmations
    /// created in `[begin, end]`. A null bound is open.
    pub fn count_entries_created_between(&self, begin: Time, end: Time) -> usize {
        let begin = if begin.is_null() {
            time_from_windows_epoch_micros(i64::MIN)
        } else {
            begin
        };
        let end = if end.is_null() { Time::MAX } else { end };
        let in_range = |metadata: &&EntryMetadata| {
            metadata.creation_time >= begin && metadata.creation_time <= end
        };
        self.core
            .suppression_metadata_by_entry
            .values()
            .filter(in_range)
            .count()
            + self
                .core
                .confirmation_metadata_by_entry
                .values()
                .filter(in_range)
                .count()
    }

    /// `IsLoaded()`.
    pub fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    /// `CreateMetadataChangeList()`.
    pub fn create_metadata_change_list(&self) -> MetadataChangeList {
        MetadataChangeList::default()
    }

    fn on_read_all_data_and_metadata(
        &mut self,
        result: Result<(Vec<DataRecord>, MetadataBatch), ModelError>,
    ) {
        let (records, metadata_batch) = match result {
            Ok(read) => read,
            Err(error) => {
                self.core.change_processor.report_error(error);
                return;
            }
        };

        let mut guids_to_evict = Vec::new();
        let mut records_to_migrate = Vec::new();
        let mut dropped_record_count = 0usize;
        for record in &records {
            let specifics = match self.core.decrypt_record(&record.value) {
                Ok(specifics) => specifics,
                Err(reason) => {
                    self.core.env.record_load_drop_reason(reason);
                    dropped_record_count += 1;
                    continue;
                }
            };
            // All data should be valid, but local disk data can be corrupted, so
            // a mismatch is handled instead of trusted.
            if record.id != specifics.guid() {
                self.core
                    .env
                    .record_load_drop_reason(LoadDropReason::InvalidEntry);
                dropped_record_count += 1;
                continue;
            }
            if let Some(hash) =
                create_entity_suppression_hash_from_specifics(&self.core.env, &specifics)
            {
                let result = insert_or_resolve_conflict(
                    hash,
                    create_entry_metadata(&specifics),
                    &mut self.core.suppression_metadata_by_entry,
                );
                if let Some(guid) = result.guid_to_evict {
                    guids_to_evict.push(guid);
                }
                if result.kept_new_entry {
                    if let Some(migrated) =
                        migrate_legacy_suppression_specifics_if_needed(&self.core.env, &specifics)
                    {
                        records_to_migrate.push(migrated);
                    }
                }
                continue;
            }
            if let Some(hash) = create_entity_confirmation_hash_from_specifics(&specifics) {
                let result = insert_or_resolve_conflict(
                    hash,
                    create_entry_metadata(&specifics),
                    &mut self.core.confirmation_metadata_by_entry,
                );
                if let Some(guid) = result.guid_to_evict {
                    guids_to_evict.push(guid);
                }
                continue;
            }
            self.core
                .env
                .record_load_drop_reason(LoadDropReason::InvalidEntry);
            dropped_record_count += 1;
        }
        self.core
            .env
            .record_dropped_record_count(dropped_record_count);

        self.is_loaded = true;
        self.core
            .change_processor
            .model_ready_to_sync(metadata_batch);

        // Cleanup can only happen after `model_ready_to_sync()`.
        self.core
            .apply_post_load_cleanup(&guids_to_evict, &records_to_migrate);
        self.notify_suppressions_changed();
    }

    /// `MergeFullSyncData()`. Merges the remote entries of the initial sync, then
    /// uploads the local entries that Sync did not return. Returns `None`; errors
    /// are reported to the change processor.
    pub fn merge_full_sync_data(
        &mut self,
        metadata_change_list: MetadataChangeList,
        entity_data: &[EntityChange],
    ) -> Option<ModelError> {
        if !self.is_loaded {
            return None;
        }
        let mut batch = WriteBatch::new(metadata_change_list);
        let mut synced_remote_guids: HashSet<String> = HashSet::with_capacity(entity_data.len());
        let mut added_remote_suppressions = false;
        let default_specifics = AutofillEntitySuppressionSpecifics::default();

        for change in entity_data {
            let specifics = change
                .data
                .specifics
                .autofill_entity_suppression
                .as_ref()
                .unwrap_or(&default_specifics);
            synced_remote_guids.insert(change.storage_key.clone());
            if self
                .core
                .apply_remote_specifics(&change.storage_key, specifics, &mut batch)
            {
                added_remote_suppressions = true;
            }
        }

        // Clients without the limit might have synced more entries. This happens
        // before the upload, so deleted local entries are not uploaded.
        let deleted_suppressions = self
            .core
            .delete_oldest_entries_above_limits(&mut batch)
            .deleted_suppressions;

        self.core
            .upload_local_only_entries(&synced_remote_guids, &mut batch);
        self.core.commit(batch);

        if added_remote_suppressions || deleted_suppressions {
            self.notify_suppressions_changed();
        }
        None
    }

    /// `ApplyIncrementalSyncChanges()`. Applies remote adds and deletes. Remote
    /// updates are ignored, because suppressions and confirmations are immutable.
    /// Returns `None`; errors are reported to the change processor.
    pub fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: MetadataChangeList,
        entity_changes: &[EntityChange],
    ) -> Option<ModelError> {
        if !self.is_loaded {
            return None;
        }
        let mut batch = WriteBatch::new(metadata_change_list);
        let mut suppressions_changed = false;
        let default_specifics = AutofillEntitySuppressionSpecifics::default();

        for change in entity_changes {
            match change.action {
                ChangeAction::Add => {
                    let specifics = change
                        .data
                        .specifics
                        .autofill_entity_suppression
                        .as_ref()
                        .unwrap_or(&default_specifics);
                    if self
                        .core
                        .apply_remote_specifics(&change.storage_key, specifics, &mut batch)
                    {
                        suppressions_changed = true;
                    }
                }
                // Entity suppressions and confirmations are logically immutable.
                // Remote updates, such as legacy format migrations from other
                // clients, are ignored to avoid ping-pong. Each client migrates its
                // own unmigrated records on startup.
                ChangeAction::Update => {}
                ChangeAction::Delete => {
                    batch.delete_data(&change.storage_key);
                    let before = self.core.suppression_metadata_by_entry.len();
                    self.core
                        .suppression_metadata_by_entry
                        .retain(|_, metadata| metadata.guid != change.storage_key);
                    if self.core.suppression_metadata_by_entry.len() != before {
                        suppressions_changed = true;
                    }
                    self.core
                        .confirmation_metadata_by_entry
                        .retain(|_, metadata| metadata.guid != change.storage_key);
                }
            }
        }

        // Clients without the limit might have added more entries.
        if self
            .core
            .delete_oldest_entries_above_limits(&mut batch)
            .deleted_suppressions
        {
            suppressions_changed = true;
        }

        self.core.commit(batch);
        if suppressions_changed {
            self.notify_suppressions_changed();
        }
        None
    }

    /// `ApplyDisableSyncChanges()`. Deletes all stored data and the in-memory
    /// records. Does nothing if the bridge is not loaded.
    pub fn apply_disable_sync_changes(&mut self, delete_metadata_change_list: MetadataChangeList) {
        if !self.is_loaded {
            return;
        }
        if let Some(store) = self.core.store.as_mut() {
            if let Some(error) = store.delete_all_data_and_metadata(delete_metadata_change_list) {
                self.core.change_processor.report_error(error);
            }
        }

        let had_suppressions = !self.core.suppression_metadata_by_entry.is_empty();
        self.core.suppression_metadata_by_entry.clear();
        self.core.confirmation_metadata_by_entry.clear();

        if had_suppressions {
            self.notify_suppressions_changed();
        }
    }

    /// `GetDataForCommit()`: the records whose storage keys are in `storage_keys`.
    /// Returns an empty batch if the bridge is not loaded.
    pub fn get_data_for_commit(&self, storage_keys: &[String]) -> Vec<(String, EntityData)> {
        if !self.is_loaded {
            return Vec::new();
        }
        let keys: HashSet<&str> = storage_keys.iter().map(String::as_str).collect();
        self.core
            .get_all_data()
            .into_iter()
            .filter(|(key, _)| keys.contains(key.as_str()))
            .collect()
    }

    /// `GetAllDataForDebugging()`. Returns all records. Empty if the bridge is
    /// not loaded.
    pub fn get_all_data_for_debugging(&self) -> Vec<(String, EntityData)> {
        if !self.is_loaded {
            return Vec::new();
        }
        self.core.get_all_data()
    }

    /// `GetClientTag()`. The client tag is the storage key.
    pub fn get_client_tag(&self, entity_data: &EntityData) -> String {
        self.get_storage_key(entity_data)
    }

    /// `GetStorageKey()`: the GUID of the entity.
    pub fn get_storage_key(&self, entity_data: &EntityData) -> String {
        entity_data
            .specifics
            .autofill_entity_suppression
            .as_ref()
            .map(|specifics| specifics.guid().to_string())
            .unwrap_or_default()
    }

    /// `IsEntityDataValid()`.
    pub fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        let Some(specifics) = &entity_data.specifics.autofill_entity_suppression else {
            return false;
        };
        are_entity_suppression_specifics_valid(&self.core.env, specifics)
            || are_entity_confirmation_specifics_valid(specifics)
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics()`. Returns the default if
    /// nothing is left after trimming, so that no residual bytes are cached.
    pub fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        let default_specifics = AutofillEntitySuppressionSpecifics::default();
        let source = entity_specifics
            .autofill_entity_suppression
            .as_ref()
            .unwrap_or(&default_specifics);
        let trimmed = trim_autofill_entity_suppression_specifics_data_for_caching(source);
        if trimmed.encoded_len() == 0 {
            return EntitySpecifics::default();
        }
        EntitySpecifics {
            autofill_entity_suppression: Some(trimmed),
        }
    }
}

#[cfg(test)]
#[path = "bridge_tests.rs"]
mod tests;
