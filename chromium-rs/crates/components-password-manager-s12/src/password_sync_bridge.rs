// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sync/password_sync_bridge.{h,cc}`.
//!
//! [`PasswordSyncBridge`] is the sync bridge of the PASSWORDS data type. It
//! merges the local passwords with the remote ones, applies remote changes to
//! the password store, and tells the change processor about local changes.
//!
//! ## Differences from the C++
//!
//! - The password store is shared with `Rc<RefCell<dyn PasswordStoreSync>>`
//!   instead of a raw pointer. The store owns the sync metadata store, so the
//!   metadata changes are collected in an [`InMemoryMetadataChangeList`] while
//!   the store is in use, and are written to the metadata store before the
//!   transaction is committed. A metadata write error is reported to the
//!   processor at that point, and the transaction is rolled back.
//! - The feature check reads the [`FeatureList`] of the bridge, which is set
//!   with [`PasswordSyncBridge::with_features`]. The default is the default
//!   feature state.
//! - The sequence checker is not ported. The bridge is used from one thread.
//! - `GetDataForCommit` and `GetAllDataForDebugging` return an empty batch
//!   where the C++ returns `nullptr`, after the same `ReportError`. The trait
//!   has no null batch.
//! - The enumeration histograms of the bridge are recorded in this module's
//!   thread-local sink, reachable with [`uma_histograms`]. The password metrics
//!   module does not expose its recorder.
//! - `GetStorageKey` panics, as `NOTREACHED()` does in the C++.
//!
//! The unit tests of `password_sync_bridge_unittest.cc` are in the module
//! `password_sync_bridge::tests`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordSpecifics, PasswordSpecificsData,
};
use chromium_proto::wire::Message;
use components_history_s2::model::entity_change::{ChangeType as EntityChangeType, EntityChange};
use components_history_s2::model::mutable_data_batch::MutableDataBatch;
use components_password_manager_s1::browser::features::password_features::CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC;
use components_password_manager_s4::browser::password_form::{FormPrimaryKey, Store};
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, PasswordStoreChange, PasswordStoreChangeList,
};
use components_password_manager_s5::password_manager_metrics_util::{
    log_apply_sync_changes_state, log_password_sync_state, ApplySyncChangesState, PasswordSyncState,
};
use components_password_manager_s6::password_store_sync::{
    AddCredentialError, DatabaseCleanupResult, FormRetrievalResult, PasswordStoreSync,
    PrimaryKeyToPasswordSpecificsDataMap, UpdateCredentialError,
};
use components_password_manager_s7::password_proto_utils::{
    get_client_tag, password_issues_map_from_proto, password_notes_from_proto,
    specifics_from_stored_credential_with_base, stored_credential_from_specifics,
    trim_password_specifics_data_for_caching_with_features,
};
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::deletion_origin::{DeletionOrigin, Location};
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};
use components_sync_s2::model::sync_metadata_store_change_list::SyncMetadataStoreChangeList;
use components_sync_s2::model::wipe_model_upon_sync_disabled_behavior::WipeModelUponSyncDisabledBehavior;
use components_sync_s2::protocol::data_type_state_helper::is_initial_sync_done;
use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;
use components_sync_s5::entity_data::EntityData;
use components_sync_s5::in_memory_metadata_change_list::InMemoryMetadataChangeList;

/// `PasswordManager.SyncMetadataReadError2`: why the sync metadata was read
/// or cleared in [`PasswordSyncBridge::init`]. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMetadataReadError {
    /// Success.
    None = 0,
    /// Database not available.
    DbNotAvailable = 1,
    /// Reading failure.
    ReadFailed = 2,
    /// Reading successful but cleaning initiated in order to force initial sync.
    ReadSuccessButCleared = 3,
    /// The entity specifics cache contains fields that the browser supports.
    NewlySupportedFieldDetectedInUnsupportedFieldsCache = 4,
    /// The browser was upgraded to a version that supports password notes.
    PasswordsRequireRedownloadForPotentialNotesOnTheServer = 5,
    // 6 is deprecated.
    /// Undecryptable passwords were detected, and the metadata was cleared.
    ReadSuccessButClearedDueToUndecryptablePasswords = 7,
}

/// The data batch that the bridge returns.
type BoxedDataBatch = Box<dyn DataBatch<Entity = EntityData>>;

thread_local! {
    static UMA_HISTOGRAMS: Histograms = Histograms::default();
}

/// The enumeration histograms that the bridge recorded on this thread.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.clone())
}

/// `base::UmaHistogramEnumeration`.
fn record_enumeration(name: &str, sample: i64) {
    UMA_HISTOGRAMS.with(|histograms| histograms.record(name, sample));
}

/// `FROM_HERE` of this file.
macro_rules! from_here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

/// `PasswordFromEntityChange`: the client-only encrypted data of an entity
/// change. The entity must have password specifics.
pub fn password_from_entity_change(entity_change: &EntityChange) -> PasswordSpecificsData {
    assert!(
        entity_change.data().specifics.has_password(),
        "EntityData does not have password specifics."
    );
    entity_change
        .data()
        .specifics
        .password()
        .client_only_encrypted_data()
        .clone()
}

/// `CreateEntityData(const StoredCredential&, ...)`: the entity for `cred`.
/// `base_password_data` carries over the unknown and unsupported fields.
pub fn create_entity_data(
    cred: &components_password_manager_s4::browser::password_store::stored_credential::StoredCredential,
    base_password_data: &PasswordSpecificsData,
) -> Box<EntityData> {
    let mut entity_data = EntityData::new();
    let password = specifics_from_stored_credential_with_base(cred, base_password_data);
    entity_data.specifics = entity_specifics_with_password(password);
    entity_data.name = cred.signon_realm.clone();
    Box::new(entity_data)
}

/// `CreateEntityData(const sync_pb::PasswordSpecificsData&, ...)`.
pub fn create_entity_data_from_specifics(
    password_data: &PasswordSpecificsData,
    base_password_data: &PasswordSpecificsData,
) -> Box<EntityData> {
    create_entity_data(
        &stored_credential_from_specifics(password_data),
        base_password_data,
    )
}

/// Wraps password specifics into entity specifics.
fn entity_specifics_with_password(password: PasswordSpecifics) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Password(password)),
        ..Default::default()
    }
}

/// `ParsePrimaryKey`: the primary key of a storage key. The storage key is the
/// decimal number of the key. The C++ keeps the value that `base::StringToInt`
/// wrote when the parse fails, so this does too.
pub fn parse_primary_key(storage_key: &str) -> FormPrimaryKey {
    FormPrimaryKey::new(string_to_int_keeping_partial(storage_key))
}

/// `base::StringToInt` into an `int`, with the value that the C++ keeps when the
/// parse fails: the digits read before the first invalid character, or the
/// bound of `int` when the value overflows. Leading ASCII whitespace is skipped
/// and makes the parse invalid, but the value is still read. A sign is read
/// after the whitespace.
fn string_to_int_keeping_partial(text: &str) -> i32 {
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        if matches!(*first, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
            rest = tail;
        } else {
            break;
        }
    }
    let mut negative = false;
    if let [sign, tail @ ..] = rest {
        if *sign == b'-' || *sign == b'+' {
            negative = *sign == b'-';
            rest = tail;
        }
    }
    let mut value: i32 = 0;
    for &byte in rest {
        if !byte.is_ascii_digit() {
            break;
        }
        let digit = i32::from(byte - b'0');
        if negative {
            if value < i32::MIN / 10 || (value == i32::MIN / 10 && digit > -(i32::MIN % 10)) {
                return i32::MIN;
            }
            value = value * 10 - digit;
        } else {
            if value > i32::MAX / 10 || (value == i32::MAX / 10 && digit > i32::MAX % 10) {
                return i32::MAX;
            }
            value = value * 10 + digit;
        }
    }
    value
}

/// `AreLocalAndRemotePasswordsEqualExcludingIssues`.
pub fn are_local_and_remote_passwords_equal_excluding_issues(
    remote: &PasswordSpecificsData,
    local: &PasswordSpecificsData,
) -> bool {
    local.scheme() == remote.scheme()
        && local.signon_realm() == remote.signon_realm()
        && local.origin() == remote.origin()
        && local.action() == remote.action()
        && local.username_element() == remote.username_element()
        && local.password_element() == remote.password_element()
        && local.username_value() == remote.username_value()
        && local.password_value() == remote.password_value()
        && local.date_last_used() == remote.date_last_used()
        && local.date_password_modified_windows_epoch_micros()
            == remote.date_password_modified_windows_epoch_micros()
        && local.date_created() == remote.date_created()
        && local.blacklisted() == remote.blacklisted()
        && local.r#type() == remote.r#type()
        && local.times_used() == remote.times_used()
        && local.display_name() == remote.display_name()
        && local.avatar_url() == remote.avatar_url()
        && local.federation_url() == remote.federation_url()
        && password_notes_from_proto(local.notes()) == password_notes_from_proto(remote.notes())
}

/// `AreLocalAndRemotePasswordsEqual`.
pub fn are_local_and_remote_passwords_equal(
    remote: &PasswordSpecificsData,
    local: &PasswordSpecificsData,
) -> bool {
    are_local_and_remote_passwords_equal_excluding_issues(remote, local)
        && password_issues_map_from_proto(remote) == password_issues_map_from_proto(local)
}

/// `IsCredentialPhished`.
pub fn is_credential_phished(specifics: &PasswordSpecificsData) -> bool {
    specifics.password_issues().has_phished_password_issue()
}

/// `GetClientTag` of the bridge: the client tag of the password specifics.
pub fn client_tag_of_entity(entity_data: &EntityData) -> String {
    assert!(
        entity_data.specifics.has_password(),
        "EntityData does not have password specifics."
    );
    get_client_tag(
        entity_data
            .specifics
            .password()
            .client_only_encrypted_data(),
    )
}

/// `PasswordSyncBridge`.
pub struct PasswordSyncBridge<P> {
    change_processor: P,
    wipe_model_upon_sync_disabled_behavior: WipeModelUponSyncDisabledBehavior,
    /// The password store, which must be set by [`PasswordSyncBridge::init`].
    password_store_sync: Option<Rc<RefCell<dyn PasswordStoreSync>>>,
    sync_enabled_or_disabled_cb: Option<Box<dyn FnMut()>>,
    /// True while processing remote sync changes. The store change
    /// notifications are ignored then.
    is_processing_remote_sync_changes: bool,
    features: FeatureList,
}

impl<P> PasswordSyncBridge<P>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData>,
{
    /// The C++ constructor.
    pub fn new(
        change_processor: P,
        wipe_model_upon_sync_disabled_behavior: WipeModelUponSyncDisabledBehavior,
    ) -> Self {
        Self::with_features(
            change_processor,
            wipe_model_upon_sync_disabled_behavior,
            FeatureList::default(),
        )
    }

    /// Like [`PasswordSyncBridge::new`], with the feature states of the bridge.
    pub fn with_features(
        change_processor: P,
        wipe_model_upon_sync_disabled_behavior: WipeModelUponSyncDisabledBehavior,
        features: FeatureList,
    ) -> Self {
        Self {
            change_processor,
            wipe_model_upon_sync_disabled_behavior,
            password_store_sync: None,
            sync_enabled_or_disabled_cb: None,
            is_processing_remote_sync_changes: false,
            features,
        }
    }

    /// `Init`: completes the initialization. It calls `ModelReadyToSync` on the
    /// processor, or `ReportError` if the metadata store is not available.
    pub fn init(
        &mut self,
        password_store_sync: Rc<RefCell<dyn PasswordStoreSync>>,
        sync_enabled_or_disabled_cb: Box<dyn FnMut()>,
    ) {
        self.password_store_sync = Some(Rc::clone(&password_store_sync));
        self.sync_enabled_or_disabled_cb = Some(sync_enabled_or_disabled_cb);

        let store = password_store_sync;
        // The metadata store is absent if the login database failed to start.
        let mut sync_metadata_read_error = SyncMetadataReadError::None;
        let mut batch: Option<Box<MetadataBatch>> = None;
        if !metadata_store_available(&store) {
            self.change_processor.report_error(&ModelError::new(
                from_here!(),
                ModelErrorType::PasswordDbInitFailed,
            ));
            sync_metadata_read_error = SyncMetadataReadError::DbNotAvailable;
        } else {
            let read = get_all_sync_metadata(&store);
            match read {
                None => {
                    // The metadata cannot be read, or initial sync was forced. Drop it.
                    delete_all_sync_metadata(&store);
                    batch = Some(Box::new(MetadataBatch::default()));
                    sync_metadata_read_error = SyncMetadataReadError::ReadFailed;
                }
                Some(read_batch) => {
                    if were_undecryptable_passwords_deleted(&store) {
                        // Some locally undecryptable credentials were deleted, so
                        // the sync metadata is dropped to force initial sync.
                        delete_all_sync_metadata(&store);
                        batch = Some(Box::new(MetadataBatch::default()));
                        sync_metadata_read_error = SyncMetadataReadError::ReadSuccessButCleared;
                        store.borrow_mut().clear_were_undecryptable_logins_deleted();
                    } else if sync_metadata_cache_contains_supported_fields_with_features(
                        read_batch.get_all_metadata(),
                        &self.features,
                    ) {
                        // The browser was updated, so the cached fields propagate
                        // through the initial sync flow.
                        delete_all_sync_metadata(&store);
                        batch = Some(Box::new(MetadataBatch::default()));
                        sync_metadata_read_error = SyncMetadataReadError::NewlySupportedFieldDetectedInUnsupportedFieldsCache;
                    } else if is_initial_sync_done(
                        read_batch.get_data_type_state().initial_sync_state(),
                    ) && !read_batch
                        .get_data_type_state()
                        .notes_enabled_before_initial_sync_for_passwords()
                    {
                        // The browser was upgraded to a version with password notes.
                        delete_all_sync_metadata(&store);
                        batch = Some(Box::new(MetadataBatch::default()));
                        sync_metadata_read_error = SyncMetadataReadError::PasswordsRequireRedownloadForPotentialNotesOnTheServer;
                    } else if does_password_store_contain_undecryptable_passwords(&store)
                        && self.should_recover_passwords_during_merge()
                    {
                        // Some locally undecryptable credentials were detected.
                        delete_all_sync_metadata(&store);
                        batch = Some(Box::new(MetadataBatch::default()));
                        sync_metadata_read_error =
                            SyncMetadataReadError::ReadSuccessButClearedDueToUndecryptablePasswords;
                    } else {
                        batch = Some(read_batch);
                    }
                }
            }
        }
        record_enumeration(
            "PasswordManager.SyncMetadataReadError2",
            sync_metadata_read_error as i64,
        );

        if let Some(batch) = batch {
            self.change_processor.model_ready_to_sync(batch);
        }
    }

    /// `ActOnPasswordStoreChanges`: tells the processor about the changes of the
    /// password store. The caller calls it in the transaction of the change.
    ///
    /// # Panics
    ///
    /// Panics if `init` was not called, or if a change has no primary key, as
    /// the C++ `CHECK` and `value()` calls do.
    pub fn act_on_password_store_changes(
        &mut self,
        location: Location,
        local_changes: &PasswordStoreChangeList,
    ) {
        let store = self.store_or_panic();
        if !self.change_processor.is_tracking_metadata() {
            // The processor is not ready yet, so nothing is synced.
            return;
        }
        // Changes that the remote processing makes are not reported back.
        if self.is_processing_remote_sync_changes {
            return;
        }

        let mut pending = InMemoryMetadataChangeList::new();
        for change in local_changes {
            let Some(primary_key) = change.credential().primary_key else {
                // The C++ code reads `primary_key.value()` here, which fails
                // for an empty optional, so the process ends as well.
                panic!("a password store change must have a primary key");
            };
            let storage_key = primary_key.value().to_string();
            match change.change_type() {
                ChangeType::Add | ChangeType::Update => {
                    let base = self.trimmed_password_specifics_data(&storage_key).clone();
                    let entity = create_entity_data(change.credential(), &base);
                    self.change_processor
                        .put(&storage_key, entity, &mut pending);
                }
                ChangeType::Remove => {
                    self.change_processor.delete(
                        &storage_key,
                        &DeletionOrigin::from_location(location),
                        &mut pending,
                    );
                }
            }
        }
        self.persist_metadata(&store, &mut pending);
    }

    /// `MergeFullSyncData`.
    fn merge_full_sync_data_impl(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.is_processing_remote_sync_changes = true;
        let result = self.merge_full_sync_data_body(metadata_change_list, entity_data);
        self.is_processing_remote_sync_changes = false;
        result
    }

    fn merge_full_sync_data_body(
        &mut self,
        mut metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        // This merges the local and remote passwords by their client tags:
        // 1. A local-only password is Put() in the processor.
        // 2. A remote-only password is added to the local store.
        // 3. A password in both is merged by the most recent creation.
        let store = self.store_or_panic();

        let mut key_to_local_specifics_map = PrimaryKeyToPasswordSpecificsDataMap::new();
        if let Some(error) =
            self.read_credentials_or_cleanup(&store, &mut key_to_local_specifics_map)
        {
            // The metadata change list must have all changes applied or dropped.
            metadata_change_list.drop_all_changes();
            return Some(error);
        }

        // The client tags of the remote passwords. Entities with the same tag
        // replace each other, as in the C++ map.
        let mut client_tag_to_remote_index: BTreeMap<String, usize> = BTreeMap::new();
        for (index, entity_change) in entity_data.iter().enumerate() {
            client_tag_to_remote_index.insert(client_tag_of_entity(entity_change.data()), index);
        }

        // The changes to the password store are collected to notify observers.
        let mut password_store_changes = PasswordStoreChangeList::new();
        let transaction = {
            let mut transaction = store.borrow_mut().create_transaction();
            let _ = transaction.begin();
            transaction
        };
        let mut transaction = transaction;

        // Persist the metadata changes in the transaction. They are buffered
        // here and written before the commit.
        let mut pending = InMemoryMetadataChangeList::new();
        metadata_change_list.transfer_changes_to(&mut pending);
        drop(metadata_change_list);
        // The C++ writes the transferred changes at once, and stops if that fails.
        if let Some(error) = self.persist_metadata(&store, &mut pending) {
            log_password_sync_state(PasswordSyncState::NotSyncingFailedMetadataPersistence);
            return Some(error);
        }
        if let Some(error) = self.change_processor.get_error() {
            log_password_sync_state(PasswordSyncState::NotSyncingFailedMetadataPersistence);
            return Some(error);
        }

        // Local passwords missing from the remote model are Put() in the processor.
        // Local passwords in both models are merged.
        let mut client_tags_of_local_passwords: BTreeSet<String> = BTreeSet::new();
        for (primary_key, local_password_specifics) in &key_to_local_specifics_map {
            let storage_key = primary_key.value().to_string();
            let base = self.trimmed_password_specifics_data(&storage_key).clone();
            let local_form_entity_data =
                create_entity_data_from_specifics(local_password_specifics, &base);

            let client_tag_of_local_password = client_tag_of_entity(&local_form_entity_data);
            let local_client_tag_is_unique =
                client_tags_of_local_passwords.insert(client_tag_of_local_password.clone());
            if !local_client_tag_is_unique {
                // Two local passwords with one client tag are a corrupt state
                // that cannot be synced.
                continue;
            }

            let Some(&remote_index) = client_tag_to_remote_index.get(&client_tag_of_local_password)
            else {
                // The local password does not exist in the remote model.
                self.change_processor
                    .put(&storage_key, local_form_entity_data, &mut pending);
                continue;
            };

            // The local password exists in the remote model too, so a merge is needed.
            let remote_entity_change = &entity_data[remote_index];
            let remote_password_specifics = remote_entity_change
                .data()
                .specifics
                .password()
                .client_only_encrypted_data()
                .clone();

            // The processor is informed about the storage key in any case.
            self.change_processor.update_storage_key(
                remote_entity_change.data(),
                &storage_key,
                &mut pending,
            );

            if are_local_and_remote_passwords_equal(
                &remote_password_specifics,
                local_password_specifics,
            ) {
                // The passwords are identical.
                continue;
            }

            // The passwords or their insecure credentials differ.
            if remote_password_specifics.date_created() < local_password_specifics.date_created()
                || (are_local_and_remote_passwords_equal_excluding_issues(
                    &remote_password_specifics,
                    local_password_specifics,
                ) && is_credential_phished(local_password_specifics))
            {
                // The local version is more recent, or it is phished. Phished
                // entries are only found locally, so they are kept.
                self.change_processor
                    .put(&storage_key, local_form_entity_data, &mut pending);
            } else {
                // The remote password is more recent, so the local model is updated.
                let mut update_credential_error = UpdateCredentialError::None;
                let password_specifics = password_from_entity_change(remote_entity_change);
                let changes = store.borrow_mut().update_credential_sync(
                    &password_specifics,
                    Some(&mut update_credential_error),
                );
                record_enumeration(
                    "PasswordManager.MergeSyncData.UpdateLoginSyncError",
                    update_credential_error as i64,
                );
                if changes.is_empty() {
                    log_password_sync_state(PasswordSyncState::NotSyncingFailedUpdate);
                    return Some(ModelError::new(
                        from_here!(),
                        ModelErrorType::PasswordMergeUpdateFailed,
                    ));
                }
                debug_assert!(changes.len() <= 1);
                debug_assert_eq!(changes[0].credential().primary_key, Some(*primary_key));
                password_store_changes.push(changes[0].clone());
            }
        }

        // The remote passwords missing from the local model are added.
        for entity_change in &entity_data {
            let client_tag_of_remote_password = client_tag_of_entity(entity_change.data());
            if client_tags_of_local_passwords.contains(&client_tag_of_remote_password) {
                // Both models were processed above.
                continue;
            }

            let mut add_credential_error = AddCredentialError::None;
            let password_specifics = password_from_entity_change(entity_change);
            let changes = store
                .borrow_mut()
                .add_credential_sync(&password_specifics, Some(&mut add_credential_error));
            record_enumeration(
                "PasswordManager.MergeSyncData.AddLoginSyncError",
                add_credential_error as i64,
            );

            // Normally one change is returned. Zero means a database error. Two
            // means a local password with the same client tag was not read before.
            debug_assert!(changes.len() <= 2);
            if changes.is_empty() {
                debug_assert_ne!(add_credential_error, AddCredentialError::None);
                log_password_sync_state(PasswordSyncState::NotSyncingFailedAdd);
                if add_credential_error == AddCredentialError::ConstraintViolation {
                    // The remote update is invalid. Ignore it and move on.
                    self.change_processor
                        .untrack_entity_for_client_tag_hash(&entity_change.data().client_tag_hash);
                    continue;
                }
                // Any other error stops syncing.
                return Some(ModelError::new(
                    from_here!(),
                    ModelErrorType::PasswordMergeAddFailed,
                ));
            }

            if changes.len() == 1 {
                debug_assert_eq!(changes[0].change_type(), ChangeType::Add);
            } else {
                debug_assert_eq!(changes[0].change_type(), ChangeType::Remove);
                debug_assert_eq!(changes[1].change_type(), ChangeType::Add);
            }
            let Some(last_key) = changes.last().and_then(|c| c.credential().primary_key) else {
                panic!("an added credential must have a primary key");
            };
            self.change_processor.update_storage_key(
                entity_change.data(),
                &last_key.value().to_string(),
                &mut pending,
            );

            password_store_changes.extend(changes);
        }

        if let Some(error) = self.change_processor.get_error() {
            log_password_sync_state(PasswordSyncState::NotSyncingFailedMetadataPersistence);
            return Some(error);
        }
        if let Some(error) = self.persist_metadata(&store, &mut pending) {
            log_password_sync_state(PasswordSyncState::NotSyncingFailedMetadataPersistence);
            return Some(error);
        }
        let _ = transaction.commit();
        drop(transaction);

        if !password_store_changes.is_empty() {
            // Observers are not interested in metadata-only changes, so nothing
            // is notified when the list is empty.
            store
                .borrow_mut()
                .notify_credentials_changed(&password_store_changes);
        }

        log_password_sync_state(PasswordSyncState::SyncingOk);

        if let Some(callback) = self.sync_enabled_or_disabled_cb.as_mut() {
            callback();
        }
        None
    }

    /// `ApplyIncrementalSyncChanges`.
    pub fn apply_incremental_sync_changes_impl(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.is_processing_remote_sync_changes = true;
        let result = self.apply_incremental_body(metadata_change_list, entity_changes);
        self.is_processing_remote_sync_changes = false;
        result
    }

    fn apply_incremental_body(
        &mut self,
        mut metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        let store = self.store_or_panic();

        // The changes are applied to the store to notify observers.
        let mut password_store_changes = PasswordStoreChangeList::new();
        let mut transaction = {
            let mut transaction = store.borrow_mut().create_transaction();
            let _ = transaction.begin();
            transaction
        };

        // Persist the metadata changes in the transaction, buffered until the commit.
        let mut pending = InMemoryMetadataChangeList::new();
        metadata_change_list.transfer_changes_to(&mut pending);
        drop(metadata_change_list);
        // The C++ writes the transferred changes at once, and stops if that fails.
        if let Some(error) = self.persist_metadata(&store, &mut pending) {
            log_apply_sync_changes_state(ApplySyncChangesState::ApplyMetadataChangesFailed);
            return Some(error);
        }
        if let Some(error) = self.change_processor.get_error() {
            log_apply_sync_changes_state(ApplySyncChangesState::ApplyMetadataChangesFailed);
            return Some(error);
        }

        for entity_change in &entity_changes {
            let changes: PasswordStoreChangeList;
            match entity_change.change_type() {
                EntityChangeType::Add => {
                    let mut add_credential_error = AddCredentialError::None;
                    let password_specifics = password_from_entity_change(entity_change);
                    changes = store
                        .borrow_mut()
                        .add_credential_sync(&password_specifics, Some(&mut add_credential_error));
                    record_enumeration(
                        "PasswordManager.ApplySyncChanges.AddLoginSyncError",
                        add_credential_error as i64,
                    );
                    // The last change is the addition in the DB.
                    if changes.is_empty() {
                        debug_assert_ne!(add_credential_error, AddCredentialError::None);
                        log_apply_sync_changes_state(ApplySyncChangesState::ApplyAddFailed);
                        if add_credential_error == AddCredentialError::ConstraintViolation {
                            self.change_processor.untrack_entity_for_client_tag_hash(
                                &entity_change.data().client_tag_hash,
                            );
                            continue;
                        }
                        return Some(ModelError::new(
                            from_here!(),
                            ModelErrorType::PasswordIncrementalAddFailed,
                        ));
                    }
                    debug_assert!(changes.len() <= 2);
                    if changes.len() == 1 {
                        debug_assert_eq!(changes[0].change_type(), ChangeType::Add);
                    } else {
                        debug_assert_eq!(changes[0].change_type(), ChangeType::Remove);
                        debug_assert_eq!(changes[1].change_type(), ChangeType::Add);
                    }
                    let Some(last_key) = changes.last().and_then(|c| c.credential().primary_key)
                    else {
                        panic!("an added credential must have a primary key");
                    };
                    self.change_processor.update_storage_key(
                        entity_change.data(),
                        &last_key.value().to_string(),
                        &mut pending,
                    );
                }
                EntityChangeType::Update => {
                    // A change without a storage key is ignored.
                    if entity_change.storage_key().is_empty() {
                        continue;
                    }
                    let mut update_credential_error = UpdateCredentialError::None;
                    let password_specifics = password_from_entity_change(entity_change);
                    changes = store.borrow_mut().update_credential_sync(
                        &password_specifics,
                        Some(&mut update_credential_error),
                    );
                    let primary_key = parse_primary_key(entity_change.storage_key());
                    record_enumeration(
                        "PasswordManager.ApplySyncChanges.UpdateLoginSyncError",
                        update_credential_error as i64,
                    );
                    // Nothing to update: the entity is ignored.
                    if update_credential_error == UpdateCredentialError::NoUpdatedRecords {
                        self.change_processor.untrack_entity_for_client_tag_hash(
                            &entity_change.data().client_tag_hash,
                        );
                        continue;
                    }
                    if changes.is_empty() {
                        log_apply_sync_changes_state(ApplySyncChangesState::ApplyUpdateFailed);
                        return Some(ModelError::new(
                            from_here!(),
                            ModelErrorType::PasswordIncrementalUpdateFailed,
                        ));
                    }
                    debug_assert_eq!(changes.len(), 1);
                    debug_assert_eq!(changes[0].credential().primary_key, Some(primary_key));
                }
                EntityChangeType::Delete => {
                    // A change without a storage key is ignored.
                    if entity_change.storage_key().is_empty() {
                        continue;
                    }
                    let primary_key = parse_primary_key(entity_change.storage_key());
                    changes = store
                        .borrow_mut()
                        .remove_credential_by_primary_key_sync(primary_key);
                    if changes.is_empty() {
                        log_apply_sync_changes_state(ApplySyncChangesState::ApplyDeleteFailed);
                        // The C++ relaxes the check here, so the change is skipped.
                        continue;
                    }
                    debug_assert_eq!(changes.len(), 1);
                    debug_assert_eq!(changes[0].credential().primary_key, Some(primary_key));
                }
            }
            password_store_changes.extend(changes);
        }

        if let Some(error) = self.change_processor.get_error() {
            log_apply_sync_changes_state(ApplySyncChangesState::ApplyMetadataChangesFailed);
            return Some(error);
        }

        if let Some(error) = self.persist_metadata(&store, &mut pending) {
            log_apply_sync_changes_state(ApplySyncChangesState::ApplyMetadataChangesFailed);
            return Some(error);
        }
        let _ = transaction.commit();
        drop(transaction);

        if !password_store_changes.is_empty() {
            // Metadata-only changes are not reported to observers.
            store
                .borrow_mut()
                .notify_credentials_changed(&password_store_changes);
        }
        log_apply_sync_changes_state(ApplySyncChangesState::ApplyOk);
        None
    }

    /// `GetDataForCommit`. Returns the data of the storage keys that are in the store.
    /// The C++ returns `nullptr` after a `ReportError`; here it is an empty batch.
    pub fn get_data_for_commit_impl(&mut self, storage_keys: Vec<String>) -> BoxedDataBatch {
        let store = self.store_or_panic();
        // Simplicity is preferred here, since the method runs rarely.
        let mut key_to_specifics_map = PrimaryKeyToPasswordSpecificsDataMap::new();
        let result = store
            .borrow_mut()
            .read_all_credentials(&mut key_to_specifics_map);
        if result != FormRetrievalResult::Success {
            self.change_processor.report_error(&ModelError::new(
                from_here!(),
                ModelErrorType::PasswordCommitReadFailed,
            ));
            return Box::new(MutableDataBatch::new());
        }

        let mut batch = MutableDataBatch::new();
        for storage_key in &storage_keys {
            let primary_key = parse_primary_key(storage_key);
            if let Some(specifics) = key_to_specifics_map.get(&primary_key) {
                let base = self.trimmed_password_specifics_data(storage_key).clone();
                batch.put(
                    storage_key,
                    create_entity_data_from_specifics(specifics, &base),
                );
            }
        }
        Box::new(batch)
    }

    /// `GetAllDataForDebugging`. The C++ returns `nullptr` after a `ReportError`;
    /// here it is an empty batch.
    pub fn get_all_data_for_debugging_impl(&mut self) -> BoxedDataBatch {
        let store = self.store_or_panic();
        let mut key_to_specifics_map = PrimaryKeyToPasswordSpecificsDataMap::new();
        let result = store
            .borrow_mut()
            .read_all_credentials(&mut key_to_specifics_map);
        if result != FormRetrievalResult::Success {
            self.change_processor.report_error(&ModelError::new(
                from_here!(),
                ModelErrorType::PasswordDebugReadFailed,
            ));
            return Box::new(MutableDataBatch::new());
        }

        let mut batch = MutableDataBatch::new();
        for (primary_key, specifics) in &key_to_specifics_map {
            let storage_key = primary_key.value().to_string();
            let base = self.trimmed_password_specifics_data(&storage_key).clone();
            batch.put(
                &storage_key,
                create_entity_data_from_specifics(specifics, &base),
            );
        }
        Box::new(batch)
    }

    /// `ApplyDisableSyncChanges`.
    pub fn apply_disable_sync_changes_impl(
        &mut self,
        mut delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        let store = self.store_or_panic();

        // The sync metadata is deleted below, so these changes are dropped.
        delete_metadata_change_list.drop_all_changes();
        drop(delete_metadata_change_list);

        match self.wipe_model_upon_sync_disabled_behavior {
            WipeModelUponSyncDisabledBehavior::Never => {
                assert!(
                    !store.borrow().is_account_store(),
                    "the profile store must not be wiped on disabling sync"
                );
                // The model data stays. Only the metadata is wiped.
                delete_all_sync_metadata(&store);
                if let Some(callback) = self.sync_enabled_or_disabled_cb.as_mut() {
                    callback();
                }
                return;
            }
            WipeModelUponSyncDisabledBehavior::Always => {
                assert!(
                    store.borrow().is_account_store(),
                    "only the account store is wiped on disabling sync"
                );
            }
        }

        // The data is deleted too: the credentials are collected first, then the
        // metadata and data are deleted, and observers are notified.
        self.is_processing_remote_sync_changes = true;
        let mut password_store_changes = PasswordStoreChangeList::new();
        let mut credentials = PrimaryKeyToPasswordSpecificsDataMap::new();
        let result = store.borrow_mut().read_all_credentials(&mut credentials);
        if result == FormRetrievalResult::Success {
            for (primary_key, specifics) in &credentials {
                let mut cred = stored_credential_from_specifics(specifics);
                cred.primary_key = Some(*primary_key);
                cred.in_store = Store::ACCOUNT_STORE;
                password_store_changes.push(PasswordStoreChange::new(ChangeType::Remove, cred));
            }
        }
        delete_all_sync_metadata(&store);
        let _ = store.borrow_mut().delete_and_recreate_database_file();
        store
            .borrow_mut()
            .notify_credentials_changed(&password_store_changes);

        if let Some(callback) = self.sync_enabled_or_disabled_cb.as_mut() {
            callback();
        }
        self.is_processing_remote_sync_changes = false;
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics`.
    pub fn trim_all_supported_fields_impl(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        trim_all_supported_fields_with_features(entity_specifics, &self.features)
    }

    /// `GetPossiblyTrimmedPasswordSpecificsData`.
    fn trimmed_password_specifics_data(&self, storage_key: &str) -> &PasswordSpecificsData {
        self.change_processor
            .get_possibly_trimmed_remote_specifics(storage_key)
            .password()
            .client_only_encrypted_data()
    }

    /// `ReadCredentialsOrCleanup`.
    fn read_credentials_or_cleanup(
        &self,
        store: &Rc<RefCell<dyn PasswordStoreSync>>,
        key_to_local_specifics_map: &mut PrimaryKeyToPasswordSpecificsDataMap,
    ) -> Option<ModelError> {
        let mut read_result = store
            .borrow_mut()
            .read_all_credentials(key_to_local_specifics_map);

        if read_result == FormRetrievalResult::DbError {
            log_password_sync_state(PasswordSyncState::NotSyncingFailedRead);
            return Some(ModelError::new(
                from_here!(),
                ModelErrorType::PasswordMergeReadFromDbFailed,
            ));
        }
        if read_result == FormRetrievalResult::EncryptionServiceFailure
            || read_result == FormRetrievalResult::EncryptionServiceFailureWithPartialData
        {
            if !self.should_recover_passwords_during_merge() {
                log_password_sync_state(PasswordSyncState::NotSyncingFailedDecryption);
                return Some(ModelError::new(
                    from_here!(),
                    ModelErrorType::PasswordMergeDecryptionFailed,
                ));
            }
            if let Some(error) = self.cleanup_password_store(store) {
                return Some(error);
            }
            // The cleanup succeeded, so the read is repeated.
            read_result = store
                .borrow_mut()
                .read_all_credentials(key_to_local_specifics_map);
            if read_result != FormRetrievalResult::Success {
                log_password_sync_state(PasswordSyncState::NotSyncingFailedRead);
                return Some(ModelError::new(
                    from_here!(),
                    ModelErrorType::PasswordMergeReadAfterCleanupFailed,
                ));
            }
        }
        debug_assert_eq!(read_result, FormRetrievalResult::Success);
        None
    }

    /// `CleanupPasswordStore`.
    fn cleanup_password_store(
        &self,
        store: &Rc<RefCell<dyn PasswordStoreSync>>,
    ) -> Option<ModelError> {
        let cleanup_result = store.borrow_mut().delete_undecryptable_credentials();
        match cleanup_result {
            DatabaseCleanupResult::Success => None,
            DatabaseCleanupResult::EncryptionUnavailable => {
                log_password_sync_state(PasswordSyncState::NotSyncingFailedDecryption);
                Some(ModelError::new(
                    from_here!(),
                    ModelErrorType::PasswordCleanupDecryptionFailed,
                ))
            }
            DatabaseCleanupResult::ItemFailure | DatabaseCleanupResult::DatabaseUnavailable => {
                log_password_sync_state(PasswordSyncState::NotSyncingFailedCleanup);
                Some(ModelError::new(
                    from_here!(),
                    ModelErrorType::PasswordCleanupDbFailed,
                ))
            }
        }
    }

    /// `ShouldRecoverPasswordsDuringMerge`.
    fn should_recover_passwords_during_merge(&self) -> bool {
        self.features
            .is_enabled(&CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC)
    }

    fn store_or_panic(&self) -> Rc<RefCell<dyn PasswordStoreSync>> {
        match &self.password_store_sync {
            Some(store) => Rc::clone(store),
            None => panic!("PasswordSyncBridge::init must be called first"),
        }
    }

    /// Writes the collected metadata changes to the metadata store. Returns the
    /// store's error, which is also reported to the processor.
    fn persist_metadata(
        &mut self,
        store: &Rc<RefCell<dyn PasswordStoreSync>>,
        pending: &mut InMemoryMetadataChangeList,
    ) -> Option<ModelError> {
        let error_cell: Rc<RefCell<Option<ModelError>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&error_cell);
        {
            let mut borrowed = store.borrow_mut();
            let metadata_store = borrowed.get_metadata_store();
            let mut list = SyncMetadataStoreChangeList::new(
                metadata_store,
                DataType::Passwords,
                Box::new(move |error: &ModelError| {
                    *sink.borrow_mut() = Some(error.clone());
                }),
            );
            pending.transfer_changes_to(&mut list);
        }
        let error = error_cell.borrow().clone();
        if let Some(error) = &error {
            self.change_processor.report_error(error);
        }
        error
    }
}

/// `StoreIsAvailable`: the store has a metadata store.
fn metadata_store_available(store: &Rc<RefCell<dyn PasswordStoreSync>>) -> bool {
    let mut borrowed = store.borrow_mut();
    let available = borrowed.get_metadata_store().is_some();
    available
}

fn get_all_sync_metadata(store: &Rc<RefCell<dyn PasswordStoreSync>>) -> Option<Box<MetadataBatch>> {
    let mut borrowed = store.borrow_mut();
    let batch = match borrowed.get_metadata_store() {
        Some(metadata_store) => metadata_store.get_all_sync_metadata(DataType::Passwords),
        None => None,
    };
    batch
}

fn delete_all_sync_metadata(store: &Rc<RefCell<dyn PasswordStoreSync>>) {
    let mut borrowed = store.borrow_mut();
    if let Some(metadata_store) = borrowed.get_metadata_store() {
        metadata_store.delete_all_sync_metadata(DataType::Passwords);
    }
}

/// `WereUndecryptablePasswordsDeleted`.
fn were_undecryptable_passwords_deleted(store: &Rc<RefCell<dyn PasswordStoreSync>>) -> bool {
    let known = store.borrow().were_undecryptable_logins_deleted();
    if let Some(deleted) = known {
        return deleted;
    }

    // Nothing was deleted before the init, so the passwords are read, and the
    // undecryptable ones are deleted if there are any.
    let mut key_to_specifics_map = PrimaryKeyToPasswordSpecificsDataMap::new();
    let read_result = store
        .borrow_mut()
        .read_all_credentials(&mut key_to_specifics_map);
    if read_result != FormRetrievalResult::Success {
        return false;
    }
    let deleted = store.borrow().were_undecryptable_logins_deleted();
    deleted.unwrap_or(false)
}

/// `DoesPasswordStoreContainUndecryptablePasswords`.
fn does_password_store_contain_undecryptable_passwords(
    store: &Rc<RefCell<dyn PasswordStoreSync>>,
) -> bool {
    let mut key_to_specifics_map = PrimaryKeyToPasswordSpecificsDataMap::new();
    let read_result = store
        .borrow_mut()
        .read_all_credentials(&mut key_to_specifics_map);
    read_result == FormRetrievalResult::EncryptionServiceFailure
        || read_result == FormRetrievalResult::EncryptionServiceFailureWithPartialData
}

/// The serialized size of a message, which is 0 for an empty message.
fn encoded_len<M: Message>(message: &M) -> usize {
    let mut bytes = Vec::new();
    message.encode_to(&mut bytes);
    bytes.len()
}

/// Checks whether any password entity in `metadata_map` persists specifics
/// fields in the cache that the current browser version supports.
pub fn sync_metadata_cache_contains_supported_fields(
    metadata_map: &components_sync_s2::model::metadata_batch::EntityMetadataMap,
) -> bool {
    sync_metadata_cache_contains_supported_fields_with_features(
        metadata_map,
        &FeatureList::default(),
    )
}

/// `SyncMetadataCacheContainsSupportedFields` with the feature states of the
/// bridge.
pub fn sync_metadata_cache_contains_supported_fields_with_features(
    metadata_map: &components_sync_s2::model::metadata_batch::EntityMetadataMap,
    features: &FeatureList,
) -> bool {
    for metadata_entry in metadata_map.values() {
        // The cached specifics are serialized and parsed back, so that the
        // fields that are known now are parsed.
        let mut serialized = Vec::new();
        metadata_entry
            .possibly_trimmed_base_specifics()
            .encode_to(&mut serialized);
        let parsed_specifics = EntitySpecifics::decode_partial(&serialized).unwrap_or_default();

        // Entities without password specifics are skipped.
        if !parsed_specifics.has_password() {
            continue;
        }

        // Supported fields that are cached would be cleared by the trimming.
        let trimmed = trim_all_supported_fields_with_features(&parsed_specifics, features);
        if encoded_len(&parsed_specifics) != encoded_len(&trimmed) {
            return true;
        }
    }
    false
}

/// `TrimAllSupportedFieldsFromRemoteSpecifics`.
pub fn trim_all_supported_fields(entity_specifics: &EntitySpecifics) -> EntitySpecifics {
    trim_all_supported_fields_with_features(entity_specifics, &FeatureList::default())
}

/// `TrimAllSupportedFields` with the feature states of the bridge.
pub fn trim_all_supported_fields_with_features(
    entity_specifics: &EntitySpecifics,
    features: &FeatureList,
) -> EntitySpecifics {
    let trimmed = trim_password_specifics_data_for_caching_with_features(
        entity_specifics.password().client_only_encrypted_data(),
        features,
    );
    if encoded_len(&trimmed) == 0 {
        return EntitySpecifics::default();
    }
    entity_specifics_with_password(PasswordSpecifics {
        client_only_encrypted_data: Some(trimmed),
        ..PasswordSpecifics::default()
    })
}

impl<P> DataTypeSyncBridge for PasswordSyncBridge<P>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData>,
{
    type EntityChange = Box<EntityChange>;
    type CommitError = ();
    type FailedCommitResponse = ();
    type ChangeProcessor = P;

    fn merge_full_sync_data(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.merge_full_sync_data_impl(metadata_change_list, entity_data)
    }

    fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Box<EntityChange>>,
    ) -> Option<ModelError> {
        self.apply_incremental_sync_changes_impl(metadata_change_list, entity_changes)
    }

    fn get_data_for_commit(&mut self, storage_keys: Vec<String>) -> BoxedDataBatch {
        self.get_data_for_commit_impl(storage_keys)
    }

    fn get_all_data_for_debugging(&mut self) -> BoxedDataBatch {
        self.get_all_data_for_debugging_impl()
    }

    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        client_tag_of_entity(entity_data)
    }

    /// `GetStorageKey`: `NOTREACHED()` in the C++.
    ///
    /// # Panics
    ///
    /// Always. The bridge does not support `GetStorageKey`.
    fn get_storage_key(&self, _entity_data: &EntityData) -> String {
        panic!("PasswordSyncBridge does not support GetStorageKey.");
    }

    fn supports_get_storage_key(&self) -> bool {
        false
    }

    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        assert!(entity_data.specifics.has_password());
        // The client tag is never empty.
        assert!(!client_tag_of_entity(entity_data).is_empty());
        true
    }

    fn apply_disable_sync_changes(
        &mut self,
        delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        self.apply_disable_sync_changes_impl(delete_metadata_change_list);
    }

    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        self.trim_all_supported_fields_impl(entity_specifics)
    }

    fn change_processor(&self) -> &P {
        &self.change_processor
    }

    fn change_processor_mut(&mut self) -> &mut P {
        &mut self.change_processor
    }
}

#[cfg(test)]
mod tests;
