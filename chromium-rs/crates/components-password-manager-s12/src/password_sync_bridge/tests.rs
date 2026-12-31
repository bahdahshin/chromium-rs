// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sync/password_sync_bridge_unittest.cc`.
//!
//! The C++ test uses gmock mocks for the password store, its metadata store
//! and the change processor. Here each of them is a fake that records its
//! calls in one shared event log, so that the order of the calls can be
//! checked as `InSequence` checks it. The fake database is the
//! `FakeDatabase` of the C++ test.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, List, Value};
use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordIssues, PasswordIssues_PasswordIssue, PasswordSpecifics, PasswordSpecificsData,
};
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_password_manager_s1::browser::features::password_features::{
    ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS, CLEAR_UNDECRYPTABLE_PASSWORDS,
    CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC,
};
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{
    FormPrimaryKey, InsecureType, InsecurityMetadata, IsMuted, PasswordNote,
    TriggerBackendNotification,
};
use components_password_manager_s4::browser::password_store::password_form_converters::clone_stored_credential;
use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, InsecureCredentialsChanged, PasswordStoreChange, PasswordStoreChangeList,
};
use components_password_manager_s4::browser::password_store::stored_credential::{
    are_stored_credential_unique_keys_equal, StoredCredential,
};
use components_password_manager_s6::password_store_sync::{
    AddCredentialError, DatabaseCleanupResult, FormRetrievalResult, PasswordStoreSync,
    PasswordStoreSyncMetadataStore, PrimaryKeyToPasswordSpecificsDataMap, UpdateCredentialError,
};
use components_password_manager_s7::password_proto_utils::{
    specifics_data_from_stored_credential, specifics_from_stored_credential_with_base,
    stored_credential_from_specifics,
};
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::deletion_origin::{DeletionOrigin, Location};
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s2::model::sync_metadata_store::SyncMetadataStore;
use components_sync_s2::protocol::data_type_state_helper::is_initial_sync_done;
use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;
use components_sync_s5::entity_data::{EntityData, TimeDebugString};
use components_sync_s5::in_memory_metadata_change_list::InMemoryMetadataChangeList;
use components_sync_s5::proto_value_conversions::UniquePositionDebugString;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};
use crypto_s1::reference::{digest, Alg};
use google_apis_gaia_s1::gaia_id::GaiaId;
use sql_s1::statement_id::StatementId;
use sql_s2::database::{DatabaseHost, StatementRef};
use sql_s2::transaction::Transaction;
use url_parse_s1::gurl;

use super::*;

const SIGNON_REALM_1: &str = "abc";
const SIGNON_REALM_2: &str = "def";
const SIGNON_REALM_3: &str = "xyz";
/// `kIssuesCreationTime`, in seconds since the Unix epoch.
const ISSUES_CREATION_TIME: i64 = 10;

/// `FROM_HERE` of the test file.
macro_rules! here {
    () => {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

/// One call of a fake, in the order of the calls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    CreateTransaction,
    ReadAllCredentials,
    DeleteUndecryptableCredentials,
    WereUndecryptableLoginsDeleted,
    AddCredentialSync {
        signon_realm: String,
    },
    UpdateCredentialSync {
        signon_realm: String,
    },
    RemoveCredentialByPrimaryKeySync {
        primary_key: i32,
    },
    NotifyCredentialsChanged {
        primary_keys: Vec<i32>,
    },
    Put {
        storage_key: String,
        signon_realm: String,
    },
    Delete {
        storage_key: String,
    },
    UpdateStorageKey {
        storage_key: String,
        signon_realm: String,
    },
    UntrackEntityForStorageKey {
        storage_key: String,
    },
    UntrackEntityForClientTagHash {
        hash: Vec<u8>,
    },
    ModelReadyToSync {
        initial_sync_done: bool,
        entities: usize,
    },
    ReportError,
    GetAllSyncMetadata,
    DeleteAllSyncMetadata,
    UpdateEntityMetadata {
        storage_key: String,
    },
    ClearEntityMetadata {
        storage_key: String,
    },
    UpdateDataTypeState,
    ClearDataTypeState,
}

pub(super) type Events = Rc<RefCell<Vec<Event>>>;

/// Checks that `expected` appears in `events` in this order. Other calls may
/// come in between, as they can with a NiceMock.
fn assert_subsequence(events: &[Event], expected: &[Event]) {
    let mut remaining = expected.iter();
    let mut next = remaining.next();
    for event in events {
        if Some(event) == next {
            next = remaining.next();
        }
    }
    assert!(
        next.is_none(),
        "expected {expected:?} in order, got {events:?}"
    );
}

fn count_events(events: &[Event], predicate: impl Fn(&Event) -> bool) -> usize {
    events.iter().filter(|event| predicate(event)).count()
}

/// The `Transaction` host. Begin and commit succeed, as the tests need.
struct FakeHost;

impl DatabaseHost for FakeHost {
    fn is_open(&self) -> bool {
        true
    }
    fn get_cached_statement(&self, _: StatementId, _: &str) -> StatementRef {
        unreachable!("not used by transactions")
    }
    fn get_unique_statement(&self, _: &str) -> StatementRef {
        unreachable!("not used by transactions")
    }
    fn execute(&self, _: &str) -> bool {
        unreachable!("not used by transactions")
    }
    fn does_table_exist(&self, _: &str) -> bool {
        unreachable!("not used by transactions")
    }
    fn raze(&self) -> bool {
        unreachable!("not used by transactions")
    }
    fn begin_transaction(&self) -> bool {
        true
    }
    fn commit_transaction(&self) -> bool {
        true
    }
    fn rollback_transaction(&self) {}
    fn on_sqlite_error(
        &self,
        _: sql_s1::sqlite_result_code_values::SqliteErrorCode,
        _: Option<&str>,
    ) {
    }
    fn release_cache_memory_if_needed(&self, _: bool) {}
    fn histogram_tag(&self) -> &str {
        ""
    }
    fn record_timing_histogram(&self, _: &str, _: TimeDelta) {}
    fn uma_histogram_counts_10000(&self, _: &str, _: i32) {}
}

/// SHA-1 for the client tag hash of the tests. The hash is buffered and the
/// reference digest of `crypto-s1` is computed at `finish`.
struct BufferedSha1 {
    data: Vec<u8>,
}

impl HashState for BufferedSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::Sha1, &self.data)
    }
    fn digest_size(&self) -> usize {
        Alg::Sha1.digest_len()
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(BufferedSha1 {
            data: self.data.clone(),
        })
    }
}

/// `ObsoletePrimitives` for the client tag hash. Only SHA-1 is used here.
struct ReferenceObsolete;

impl ObsoletePrimitives for ReferenceObsolete {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(BufferedSha1 { data: Vec::new() })
    }
    fn md5_start(&self) -> Box<dyn HashState> {
        unreachable!("MD5 is not used by these tests")
    }
    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        unreachable!("HMAC is not used by these tests")
    }
}

/// The sync metadata store of the fake password store. `get_all` gives the
/// result of `GetAllSyncMetadata`, which is an empty batch by default.
struct FakeMetadataStore {
    events: Events,
    get_all: Box<dyn Fn() -> Option<Box<MetadataBatch>>>,
    /// The result of `UpdateEntityMetadata` and `ClearEntityMetadata`.
    entity_write_ok: bool,
    /// The result of `UpdateDataTypeState` and `ClearDataTypeState`.
    data_type_state_write_ok: bool,
}

impl SyncMetadataStore for FakeMetadataStore {
    fn update_entity_metadata(
        &mut self,
        _data_type: DataType,
        storage_key: &str,
        _metadata: &EntityMetadata,
    ) -> bool {
        self.events.borrow_mut().push(Event::UpdateEntityMetadata {
            storage_key: storage_key.to_string(),
        });
        self.entity_write_ok
    }

    fn clear_entity_metadata(&mut self, _data_type: DataType, storage_key: &str) -> bool {
        self.events.borrow_mut().push(Event::ClearEntityMetadata {
            storage_key: storage_key.to_string(),
        });
        self.entity_write_ok
    }

    fn update_data_type_state(&mut self, _data_type: DataType, _state: &DataTypeState) -> bool {
        self.events.borrow_mut().push(Event::UpdateDataTypeState);
        self.data_type_state_write_ok
    }

    fn clear_data_type_state(&mut self, _data_type: DataType) -> bool {
        self.events.borrow_mut().push(Event::ClearDataTypeState);
        self.data_type_state_write_ok
    }
}

impl PasswordStoreSyncMetadataStore for FakeMetadataStore {
    fn get_all_sync_metadata(&mut self, _data_type: DataType) -> Option<Box<MetadataBatch>> {
        self.events.borrow_mut().push(Event::GetAllSyncMetadata);
        (self.get_all)()
    }

    fn delete_all_sync_metadata(&mut self, _data_type: DataType) {
        self.events.borrow_mut().push(Event::DeleteAllSyncMetadata);
    }
}

/// The fake password store. It is the C++ `FakeDatabase` with the mock
/// overrides on top: the reads and writes go to the map `db`.
pub(super) struct FakeStore {
    events: Events,
    host: Rc<dyn DatabaseHost>,
    db: BTreeMap<FormPrimaryKey, StoredCredential>,
    /// The next primary key, which starts at 1 as in the C++ fake.
    next_primary_key: i32,
    /// The error that `AddCredentialSync` reports.
    add_error: AddCredentialError,
    /// The result of `ReadAllCredentials`, if a test overrides it.
    read_result: Option<FormRetrievalResult>,
    /// The results of the next calls of `ReadAllCredentials`, in order. They
    /// take precedence over `read_result`.
    read_results_once: VecDeque<FormRetrievalResult>,
    /// The result of `DeleteUndecryptableCredentials`.
    delete_undecryptable_result: DatabaseCleanupResult,
    /// The results of the next calls of `WereUndecryptableLoginsDeleted`.
    were_undecryptable_once: RefCell<VecDeque<Option<bool>>>,
    metadata: FakeMetadataStore,
    has_metadata_store: bool,
    is_account_store: bool,
    /// The copies of the credentials that `AddCredentialSync` stored.
    pub(super) added: Vec<StoredCredential>,
    /// The copies of the credentials that `UpdateCredentialSync` wrote.
    pub(super) updated: Vec<StoredCredential>,
}

impl FakeStore {
    fn new(events: Events, metadata_get_all: Box<dyn Fn() -> Option<Box<MetadataBatch>>>) -> Self {
        Self {
            host: Rc::new(FakeHost),
            db: BTreeMap::new(),
            next_primary_key: 1,
            add_error: AddCredentialError::None,
            read_result: None,
            read_results_once: VecDeque::new(),
            delete_undecryptable_result: DatabaseCleanupResult::Success,
            were_undecryptable_once: RefCell::new(VecDeque::new()),
            metadata: FakeMetadataStore {
                events: Rc::clone(&events),
                get_all: metadata_get_all,
                entity_write_ok: true,
                data_type_state_write_ok: true,
            },
            has_metadata_store: true,
            is_account_store: false,
            added: Vec::new(),
            updated: Vec::new(),
            events,
        }
    }

    /// `AddLoginWithPrimaryKey`: stores `cred` under its primary key, which
    /// must not be stored yet.
    pub(super) fn add_login_with_primary_key(&mut self, cred: StoredCredential) {
        let key = cred.primary_key.expect("the credential has a primary key");
        assert!(!self.db.contains_key(&key), "the key is not stored yet");
        self.db.insert(key, cred);
    }

    /// `SetAddLoginError`.
    pub(super) fn set_add_login_error(&mut self, error: AddCredentialError) {
        self.add_error = error;
    }

    /// `ON_CALL(..., ReadAllCredentials).WillByDefault(Return(result))`.
    pub(super) fn set_read_all_credentials_result(&mut self, result: FormRetrievalResult) {
        self.read_result = Some(result);
    }

    /// `ON_CALL(..., UpdateEntityMetadata)` and `UpdateDataTypeState`.
    pub(super) fn set_metadata_write_results(&mut self, entity_ok: bool, data_type_state_ok: bool) {
        self.metadata.entity_write_ok = entity_ok;
        self.metadata.data_type_state_write_ok = data_type_state_ok;
    }

    /// `WillOnce(Return(result))` of `ReadAllCredentials`, for the next call.
    pub(super) fn push_read_all_credentials_result(&mut self, result: FormRetrievalResult) {
        self.read_results_once.push_back(result);
    }

    /// `WillOnce(Return(result))` of `WereUndecryptableLoginsDeleted`.
    pub(super) fn push_were_undecryptable_logins_deleted(&mut self, result: Option<bool>) {
        self.were_undecryptable_once.borrow_mut().push_back(result);
    }

    /// `ON_CALL(..., DeleteUndecryptableCredentials)`.
    pub(super) fn set_delete_undecryptable_result(&mut self, result: DatabaseCleanupResult) {
        self.delete_undecryptable_result = result;
    }

    /// `ON_CALL(..., GetAllSyncMetadata)`: the batch that the metadata store
    /// returns, or `None` for a failed read.
    pub(super) fn set_get_all_sync_metadata(
        &mut self,
        get_all: Box<dyn Fn() -> Option<Box<MetadataBatch>>>,
    ) {
        self.metadata.get_all = get_all;
    }

    /// `ON_CALL(..., IsAccountStore)`.
    pub(super) fn set_is_account_store(&mut self, is_account_store: bool) {
        self.is_account_store = is_account_store;
    }

    /// The primary key of the stored credential with the same unique key as
    /// `cred`, or -1 if none is stored.
    fn primary_key_of(&self, cred: &StoredCredential) -> FormPrimaryKey {
        for (key, other) in &self.db {
            if are_stored_credential_unique_keys_equal(other, cred) {
                return *key;
            }
        }
        FormPrimaryKey::new(-1)
    }

    fn event(&self, event: Event) {
        self.events.borrow_mut().push(event);
    }
}

impl PasswordStoreSync for FakeStore {
    fn read_all_credentials(
        &mut self,
        key_to_specifics_map: &mut PrimaryKeyToPasswordSpecificsDataMap,
    ) -> FormRetrievalResult {
        self.event(Event::ReadAllCredentials);
        key_to_specifics_map.clear();
        for (key, cred) in &self.db {
            key_to_specifics_map
                .insert(*key, Box::new(specifics_data_from_stored_credential(cred)));
        }
        if let Some(result) = self.read_results_once.pop_front() {
            return result;
        }
        self.read_result.unwrap_or(FormRetrievalResult::Success)
    }

    fn delete_undecryptable_credentials(&mut self) -> DatabaseCleanupResult {
        self.event(Event::DeleteUndecryptableCredentials);
        self.delete_undecryptable_result
    }

    fn add_credential_sync(
        &mut self,
        specifics: &PasswordSpecificsData,
        error: Option<&mut AddCredentialError>,
    ) -> PasswordStoreChangeList {
        if let Some(error) = error {
            *error = self.add_error;
        }
        self.event(Event::AddCredentialSync {
            signon_realm: specifics.signon_realm().to_string(),
        });
        if self.add_error != AddCredentialError::None {
            return PasswordStoreChangeList::new();
        }
        let mut cred = stored_credential_from_specifics(specifics);
        let key = FormPrimaryKey::new(self.next_primary_key);
        self.next_primary_key += 1;
        cred.primary_key = Some(key);
        let copy = clone_stored_credential(&cred);
        self.added.push(clone_stored_credential(&cred));
        self.db.insert(key, cred);
        vec![PasswordStoreChange::new(ChangeType::Add, copy)]
    }

    fn update_credential_sync(
        &mut self,
        specifics: &PasswordSpecificsData,
        error: Option<&mut UpdateCredentialError>,
    ) -> PasswordStoreChangeList {
        if let Some(error) = error {
            *error = UpdateCredentialError::None;
        }
        self.event(Event::UpdateCredentialSync {
            signon_realm: specifics.signon_realm().to_string(),
        });
        let mut cred = stored_credential_from_specifics(specifics);
        let key = self.primary_key_of(&cred);
        cred.primary_key = Some(key);
        let previous = self
            .db
            .get(&key)
            .expect("the credential to update is stored");
        let password_changed = previous.password_value != cred.password_value;
        // Insecure credentials don't change if neither the form nor the
        // database contain any password issues.
        let insecure_changed = password_changed
            || !(cred.password_issues.is_empty() && previous.password_issues.is_empty());
        let copy = clone_stored_credential(&cred);
        self.updated.push(clone_stored_credential(&cred));
        self.db.insert(key, cred);
        vec![PasswordStoreChange::with_password_changed(
            ChangeType::Update,
            copy,
            password_changed,
            InsecureCredentialsChanged(insecure_changed),
        )]
    }

    fn remove_credential_by_primary_key_sync(
        &mut self,
        primary_key: FormPrimaryKey,
    ) -> PasswordStoreChangeList {
        self.event(Event::RemoveCredentialByPrimaryKeySync {
            primary_key: primary_key.value(),
        });
        let stored = self
            .db
            .remove(&primary_key)
            .expect("the credential to remove is stored");
        vec![PasswordStoreChange::new(
            ChangeType::Remove,
            clone_stored_credential(&stored),
        )]
    }

    fn notify_credentials_changed(&mut self, changes: &PasswordStoreChangeList) {
        let mut primary_keys: Vec<i32> = changes
            .iter()
            .map(|change| {
                change
                    .credential()
                    .primary_key
                    .expect("the change has a primary key")
                    .value()
            })
            .collect();
        primary_keys.sort_unstable();
        self.event(Event::NotifyCredentialsChanged { primary_keys });
    }

    fn create_transaction(&mut self) -> Box<Transaction> {
        self.event(Event::CreateTransaction);
        Box::new(Transaction::new(&self.host))
    }

    fn get_metadata_store(&mut self) -> Option<&mut dyn PasswordStoreSyncMetadataStore> {
        if self.has_metadata_store {
            Some(&mut self.metadata)
        } else {
            None
        }
    }

    fn is_account_store(&self) -> bool {
        self.is_account_store
    }

    fn delete_and_recreate_database_file(&mut self) -> bool {
        false
    }

    fn were_undecryptable_logins_deleted(&self) -> Option<bool> {
        self.event(Event::WereUndecryptableLoginsDeleted);
        self.were_undecryptable_once
            .borrow_mut()
            .pop_front()
            .unwrap_or(None)
    }

    fn clear_were_undecryptable_logins_deleted(&mut self) {}
}

/// The controller delegate of the fake processor. The bridge does not ask for
/// it, so its methods are never called.
pub(super) struct StubControllerDelegate;

impl DataTypeControllerDelegate for StubControllerDelegate {
    type ActivationResponse = ();

    fn on_sync_starting(
        &mut self,
        _request: &DataTypeActivationRequest,
        _callback: Box<dyn FnOnce(Box<()>)>,
    ) {
        unreachable!("not used by this test")
    }
    fn on_sync_stopping(&mut self, _metadata_fate: SyncStopMetadataFate) {
        unreachable!("not used by this test")
    }
    fn get_unsynced_data_count(&mut self, _callback: Box<dyn FnOnce(usize)>) {
        unreachable!("not used by this test")
    }
    fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {
        unreachable!("not used by this test")
    }
    fn get_type_entities_count_for_debugging(
        &self,
        _callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
    ) {
        unreachable!("not used by this test")
    }
    fn record_memory_usage_and_counts_histograms(&mut self) {
        unreachable!("not used by this test")
    }
    fn clear_metadata_if_stopped(&mut self) {
        unreachable!("not used by this test")
    }
    fn report_bridge_error_for_test(&mut self) {
        unreachable!("not used by this test")
    }
}

/// The change processor of the tests. The bridge owns one copy, and the test
/// reads the calls through the shared event log.
pub(super) struct FakeProcessor {
    events: Events,
    tracking: Rc<Cell<bool>>,
    error: Rc<RefCell<Option<ModelError>>>,
    remote_specifics: EntitySpecifics,
    /// The storage key and the insecure credential types of each `Put`.
    puts: Puts,
}

/// The `Put` calls, with the insecure types of each entity.
pub(super) type Puts = Rc<RefCell<Vec<(String, Vec<InsecureType>)>>>;

impl DataTypeLocalChangeProcessor for FakeProcessor {
    type EntityData = EntityData;
    type Bridge = ();
    type ControllerDelegate = StubControllerDelegate;

    fn put(
        &mut self,
        storage_key: &str,
        entity_data: Box<EntityData>,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        self.puts
            .borrow_mut()
            .push((storage_key.to_string(), insecure_types_of(&entity_data)));
        self.events.borrow_mut().push(Event::Put {
            storage_key: storage_key.to_string(),
            signon_realm: signon_realm_of(&entity_data),
        });
    }

    fn delete(
        &mut self,
        storage_key: &str,
        _origin: &DeletionOrigin,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        self.events.borrow_mut().push(Event::Delete {
            storage_key: storage_key.to_string(),
        });
    }

    fn update_storage_key(
        &mut self,
        entity_data: &EntityData,
        storage_key: &str,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        self.events.borrow_mut().push(Event::UpdateStorageKey {
            storage_key: storage_key.to_string(),
            signon_realm: signon_realm_of_data(entity_data),
        });
    }

    fn untrack_entity_for_storage_key(&mut self, storage_key: &str) {
        self.events
            .borrow_mut()
            .push(Event::UntrackEntityForStorageKey {
                storage_key: storage_key.to_string(),
            });
    }

    fn untrack_entity_for_client_tag_hash(&mut self, client_tag_hash: &ClientTagHash) {
        self.events
            .borrow_mut()
            .push(Event::UntrackEntityForClientTagHash {
                hash: client_tag_hash.value().to_vec(),
            });
    }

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

    fn on_model_starting(&mut self, _bridge: Weak<()>) {}

    fn model_ready_to_sync(&mut self, batch: Box<MetadataBatch>) {
        let initial_sync_done =
            is_initial_sync_done(batch.get_data_type_state().initial_sync_state());
        self.events.borrow_mut().push(Event::ModelReadyToSync {
            initial_sync_done,
            entities: batch.get_all_metadata().len(),
        });
    }

    fn is_tracking_metadata(&self) -> bool {
        self.tracking.get()
    }

    fn tracked_gaia_id(&self) -> GaiaId {
        GaiaId::default()
    }

    fn tracked_cache_guid(&self) -> String {
        String::new()
    }

    fn report_error(&mut self, error: &ModelError) {
        self.events.borrow_mut().push(Event::ReportError);
        *self.error.borrow_mut() = Some(error.clone());
    }

    fn get_error(&self) -> Option<ModelError> {
        self.error.borrow().clone()
    }

    fn get_controller_delegate(&mut self) -> Weak<StubControllerDelegate> {
        Weak::new()
    }

    fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(this)
    }

    fn get_possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> &EntitySpecifics {
        &self.remote_specifics
    }

    fn unique_position_after(
        &self,
        _storage_key_before: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        UniquePosition::default()
    }

    fn unique_position_before(
        &self,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        UniquePosition::default()
    }

    fn unique_position_between(
        &self,
        _storage_key_before: &str,
        _storage_key_after: &str,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        UniquePosition::default()
    }

    fn unique_position_for_initial_entity(
        &self,
        _target_client_tag_hash: &ClientTagHash,
    ) -> UniquePosition {
        UniquePosition::default()
    }

    fn get_unique_position_for_storage_key(&self, _storage_key: &str) -> UniquePosition {
        UniquePosition::default()
    }
}

/// The signon realm of the password specifics of `data`.
fn signon_realm_of_data(data: &EntityData) -> String {
    data.specifics
        .password()
        .client_only_encrypted_data()
        .signon_realm()
        .to_string()
}

fn signon_realm_of(data: &EntityData) -> String {
    signon_realm_of_data(data)
}

/// The insecure credential types that the password issues of `data` have.
fn insecure_types_of(data: &EntityData) -> Vec<InsecureType> {
    let issues = data
        .specifics
        .password()
        .client_only_encrypted_data()
        .password_issues();
    let mut types = Vec::new();
    if issues.has_leaked_password_issue() {
        types.push(InsecureType::Leaked);
    }
    if issues.has_phished_password_issue() {
        types.push(InsecureType::Phished);
    }
    if issues.has_weak_password_issue() {
        types.push(InsecureType::Weak);
    }
    if issues.has_reused_password_issue() {
        types.push(InsecureType::Reused);
    }
    types
}

/// `CreatePasswordIssues`: one issue of each type, detected at
/// `ISSUES_CREATION_TIME`, not muted.
fn create_password_issues(issue_types: &[InsecureType]) -> PasswordIssues {
    let mut remote_issues = PasswordIssues::default();
    for issue_type in issue_types {
        let remote_issue = PasswordIssues_PasswordIssue {
            date_first_detection_windows_epoch_micros: Some(
                Time::from_time_t(ISSUES_CREATION_TIME)
                    .since_origin()
                    .in_micros() as u64,
            ),
            is_muted: Some(false),
            ..Default::default()
        };
        match issue_type {
            InsecureType::Leaked => remote_issues.leaked_password_issue = Some(remote_issue),
            InsecureType::Phished => remote_issues.phished_password_issue = Some(remote_issue),
            InsecureType::Weak => remote_issues.weak_password_issue = Some(remote_issue),
            InsecureType::Reused => remote_issues.reused_password_issue = Some(remote_issue),
        }
    }
    remote_issues
}

/// `CreateSpecifics`.
fn create_specifics(
    origin: &str,
    username_element: &str,
    username_value: &str,
    password_element: &str,
    signon_realm: &str,
    issue_types: &[InsecureType],
) -> PasswordSpecifics {
    let mut data = PasswordSpecificsData {
        origin: Some(origin.to_string()),
        username_element: Some(username_element.to_string()),
        username_value: Some(username_value.to_string()),
        password_element: Some(password_element.to_string()),
        signon_realm: Some(signon_realm.to_string()),
        ..Default::default()
    };
    if !issue_types.is_empty() {
        data.password_issues = Some(create_password_issues(issue_types));
    }
    PasswordSpecifics {
        client_only_encrypted_data: Some(data),
        ..Default::default()
    }
}

/// `CreateSpecificsWithSignonRealmAndIssues`.
fn create_specifics_with_signon_realm_and_issues(
    issue_types: &[InsecureType],
) -> PasswordSpecifics {
    create_specifics(
        "http://www.origin.com/",
        "username_element",
        "username_value",
        "password_element",
        SIGNON_REALM_1,
        issue_types,
    )
}

fn create_specifics_with_signon_realm(signon_realm: &str) -> PasswordSpecifics {
    create_specifics(
        "http://www.origin.com/",
        "username_element",
        "username_value",
        "password_element",
        signon_realm,
        &[],
    )
}

/// `MakeStoredCredentialWithIssues`.
fn make_stored_credential_with_issues(
    signon_realm: &str,
    primary_key: i32,
    issue_types: &[InsecureType],
) -> StoredCredential {
    let mut cred = StoredCredential {
        primary_key: Some(FormPrimaryKey::new(primary_key)),
        url: gurl("http://www.origin.com"),
        username_element: utf16("username_element"),
        username_value: utf16("username_value"),
        password_element: utf16("password_element"),
        signon_realm: signon_realm.to_string(),
        ..Default::default()
    };
    for issue_type in issue_types {
        cred.password_issues.insert(
            *issue_type,
            InsecurityMetadata::new(
                Time::from_time_t(ISSUES_CREATION_TIME),
                IsMuted(false),
                TriggerBackendNotification(false),
            ),
        );
    }
    cred
}

/// `MakeStoredCredential`.
fn make_stored_credential(signon_realm: &str, primary_key: i32) -> StoredCredential {
    make_stored_credential_with_issues(signon_realm, primary_key, &[])
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The parts that a bridge is made of, borrowed from a fixture.
struct Bridged<'a> {
    events: &'a Events,
    store: &'a Rc<RefCell<FakeStore>>,
    tracking: &'a Rc<Cell<bool>>,
    processor_error: &'a Rc<RefCell<Option<ModelError>>>,
    sync_enabled_or_disabled_calls: &'a Rc<Cell<u32>>,
    puts: &'a Puts,
    wipe: WipeModelUponSyncDisabledBehavior,
    features: FeatureList,
}

/// The bridge fixture of the C++ `PasswordSyncBridgeTest`.
pub(super) struct Fixture {
    pub(super) events: Events,
    pub(super) store: Rc<RefCell<FakeStore>>,
    pub(super) tracking: Rc<Cell<bool>>,
    pub(super) processor_error: Rc<RefCell<Option<ModelError>>>,
    pub(super) sync_enabled_or_disabled_calls: Rc<Cell<u32>>,
    pub(super) puts: Puts,
    pub(super) bridge: PasswordSyncBridge<FakeProcessor>,
}

impl Fixture {
    /// `bridge()->MergeFullSyncData` with an empty metadata change list.
    fn bridge_merge(&mut self, entity_changes: Vec<Box<EntityChange>>) -> Option<ModelError> {
        self.bridge
            .merge_full_sync_data(self.bridge.create_metadata_change_list(), entity_changes)
    }

    /// The fixture with the default metadata store, which returns an empty
    /// batch, and with the given wipe behaviour.
    fn with_wipe_behavior(wipe: WipeModelUponSyncDisabledBehavior) -> Self {
        Self::with_features(wipe, FeatureList::default())
    }

    /// Like [`Fixture::with_wipe_behavior`], with the feature states of the
    /// bridge.
    fn with_features(wipe: WipeModelUponSyncDisabledBehavior, features: FeatureList) -> Self {
        let events: Events = Rc::new(RefCell::new(Vec::new()));
        let store = Rc::new(RefCell::new(FakeStore::new(
            Rc::clone(&events),
            Box::new(|| Some(Box::default())),
        )));
        let tracking = Rc::new(Cell::new(false));
        let processor_error = Rc::new(RefCell::new(None));
        let sync_enabled_or_disabled_calls = Rc::new(Cell::new(0));
        let puts: Puts = Rc::new(RefCell::new(Vec::new()));
        // The C++ fixture sets IsAccountStore from its own wipe behaviour.
        store
            .borrow_mut()
            .set_is_account_store(wipe == WipeModelUponSyncDisabledBehavior::Always);
        let bridge = Self::make_bridge(&Bridged {
            events: &events,
            store: &store,
            tracking: &tracking,
            processor_error: &processor_error,
            sync_enabled_or_disabled_calls: &sync_enabled_or_disabled_calls,
            puts: &puts,
            wipe,
            features,
        });
        Fixture {
            events,
            store,
            tracking,
            processor_error,
            sync_enabled_or_disabled_calls,
            puts,
            bridge,
        }
    }

    /// Creates a bridge with its processor, and calls `Init` on it with the
    /// store.
    fn make_bridge(parts: &Bridged<'_>) -> PasswordSyncBridge<FakeProcessor> {
        let processor = FakeProcessor {
            events: Rc::clone(parts.events),
            tracking: Rc::clone(parts.tracking),
            error: Rc::clone(parts.processor_error),
            remote_specifics: EntitySpecifics::default(),
            puts: Rc::clone(parts.puts),
        };
        let mut bridge =
            PasswordSyncBridge::with_features(processor, parts.wipe, parts.features.clone());
        let calls = Rc::clone(parts.sync_enabled_or_disabled_calls);
        let store_dyn: Rc<RefCell<dyn PasswordStoreSync>> = parts.store.clone();
        bridge.init(store_dyn, Box::new(move || calls.set(calls.get() + 1)));
        bridge
    }

    /// A second bridge on the fixture's store and processor, initialized as
    /// the C++ tests do with `std::make_unique<PasswordSyncBridge>` and `Init`.
    fn new_bridge(
        &self,
        wipe: WipeModelUponSyncDisabledBehavior,
        features: FeatureList,
    ) -> PasswordSyncBridge<FakeProcessor> {
        Self::make_bridge(&Bridged {
            events: &self.events,
            store: &self.store,
            tracking: &self.tracking,
            processor_error: &self.processor_error,
            sync_enabled_or_disabled_calls: &self.sync_enabled_or_disabled_calls,
            puts: &self.puts,
            wipe,
            features,
        })
    }

    /// `ShouldComputeClientTagHash` and the helpers of the C++ fixture.
    fn specifics_to_entity(&self, specifics: &PasswordSpecifics) -> EntityData {
        let mut data = EntityData::new();
        data.specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::Password(
            specifics.clone(),
        ));
        let tag = self.bridge.get_client_tag(&data);
        data.client_tag_hash =
            ClientTagHash::from_unhashed(&ReferenceObsolete, DataType::Passwords, tag.as_bytes());
        data
    }

    /// `GetDataFromBridge`: the password specifics of `storage_key`, if the
    /// bridge has one.
    fn get_data_from_bridge(&mut self, storage_key: &str) -> Option<PasswordSpecifics> {
        let mut batch = self
            .bridge
            .get_data_for_commit(vec![storage_key.to_string()]);
        if !batch.has_next() {
            return None;
        }
        let (other_storage_key, entity_data) = batch.next();
        assert_eq!(other_storage_key, storage_key);
        assert!(!batch.has_next());
        Some(entity_data.specifics.password().clone())
    }

    fn events(&self) -> Vec<Event> {
        self.events.borrow().clone()
    }

    /// Forgets the calls made so far, so that a test checks only its own.
    fn clear_events(&self) {
        self.events.borrow_mut().clear();
    }
}

/// The new samples of the histogram `name` since `before` samples were there.
fn samples_since(name: &str, before: usize) -> Vec<i64> {
    uma_histograms().samples(name)[before..].to_vec()
}

fn sample_count(name: &str) -> usize {
    uma_histograms().samples(name).len()
}

const SYNC_METADATA_READ_ERROR: &str = "PasswordManager.SyncMetadataReadError2";

/// `base::Time::Now()` of the tests: a fixed instant.
fn test_now() -> Time {
    Time::from_time_t(1_700_000_000)
}

/// `Time::ToDeltaSinceWindowsEpoch().InMicroseconds()`.
fn windows_epoch_micros(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `set_date_created` of the client-only encrypted data.
fn set_date_created(specifics: &mut PasswordSpecifics, micros: i64) {
    specifics
        .client_only_encrypted_data
        .get_or_insert_with(Default::default)
        .date_created = Some(micros);
}

/// The entity changes of `ApplyIncrementalSyncChanges` and `MergeFullSyncData`
/// with one add, update or delete.
fn add_entity(fixture: &Fixture, specifics: &PasswordSpecifics) -> Box<EntityChange> {
    EntityChange::create_add("", fixture.specifics_to_entity(specifics))
}

fn count_puts(events: &[Event]) -> usize {
    count_events(events, |event| matches!(event, Event::Put { .. }))
}

/// The `MakeStoredCredential` of a credential that is not in the store yet, as
/// a `PasswordStoreChange`.
fn change(change_type: ChangeType, cred: StoredCredential) -> PasswordStoreChange {
    PasswordStoreChange::new(change_type, cred)
}

/// `ShouldComputeClientTagHash`.
#[test]
fn should_compute_client_tag_hash() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let specifics = create_specifics(
        "http://www.origin.com",
        "username_element",
        "username_value",
        "password_element",
        "signon_realm",
        &[],
    );
    let mut data = EntityData::new();
    data.specifics.specifics_variant =
        Some(EntitySpecifics_SpecificsVariantOneof::Password(specifics));
    assert_eq!(
        fixture.bridge.get_client_tag(&data),
        "http%3A//www.origin.com/|username_element|username_value|password_element|signon_realm"
    );
}

/// `ShouldForwardLocalChangesToTheProcessor`.
#[test]
fn should_forward_local_changes_to_the_processor() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);

    let changes = vec![
        change(ChangeType::Add, make_stored_credential(SIGNON_REALM_1, 1)),
        change(
            ChangeType::Update,
            make_stored_credential(SIGNON_REALM_2, 2),
        ),
        change(
            ChangeType::Remove,
            make_stored_credential(SIGNON_REALM_3, 3),
        ),
    ];
    fixture
        .bridge
        .act_on_password_store_changes(here!(), &changes);

    assert_subsequence(
        &fixture.events(),
        &[
            Event::Put {
                storage_key: "1".to_string(),
                signon_realm: SIGNON_REALM_1.to_string(),
            },
            Event::Put {
                storage_key: "2".to_string(),
                signon_realm: SIGNON_REALM_2.to_string(),
            },
            Event::Delete {
                storage_key: "3".to_string(),
            },
        ],
    );
}

/// `ShouldNotForwardLocalChangesToTheProcessorIfSyncDisabled`.
#[test]
fn should_not_forward_local_changes_to_the_processor_if_sync_disabled() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(false);

    let changes = vec![
        change(ChangeType::Add, make_stored_credential(SIGNON_REALM_1, 1)),
        change(
            ChangeType::Update,
            make_stored_credential(SIGNON_REALM_2, 2),
        ),
        change(
            ChangeType::Remove,
            make_stored_credential(SIGNON_REALM_3, 3),
        ),
    ];
    fixture
        .bridge
        .act_on_password_store_changes(here!(), &changes);

    assert_eq!(
        count_events(&fixture.events(), |event| matches!(
            event,
            Event::Put { .. } | Event::Delete { .. }
        )),
        0
    );
}

/// A change without a primary key ends the process, as the C++ `value()` call
/// on its empty optional does.
#[test]
#[should_panic(expected = "must have a primary key")]
fn act_on_change_without_primary_key_panics() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);

    let mut cred = make_stored_credential(SIGNON_REALM_1, 1);
    cred.primary_key = None;
    let changes = vec![change(ChangeType::Add, cred)];
    fixture
        .bridge
        .act_on_password_store_changes(here!(), &changes);
}

/// `ShouldApplyEmptySyncChangesWithoutError`.
#[test]
fn should_apply_empty_sync_changes_without_error() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let error = fixture
        .bridge
        .apply_incremental_sync_changes(fixture.bridge.create_metadata_change_list(), Vec::new());
    assert!(error.is_none());
}

/// `ShouldApplyMetadataWithEmptySyncChanges`.
#[test]
fn should_apply_metadata_with_empty_sync_changes() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let storage_key = "1";
    let metadata = EntityMetadata {
        server_id: Some("TestServerId".to_string()),
        ..Default::default()
    };
    let mut metadata_change_list = InMemoryMetadataChangeList::new();
    metadata_change_list.update_metadata(storage_key, &metadata);

    let error = fixture
        .bridge
        .apply_incremental_sync_changes(Box::new(metadata_change_list), Vec::new());
    assert!(error.is_none());

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[Event::UpdateEntityMetadata {
            storage_key: storage_key.to_string(),
        }],
    );
    assert_eq!(
        count_events(&events, |event| matches!(
            event,
            Event::NotifyCredentialsChanged { .. }
        )),
        0
    );
}

/// `ShouldApplyRemoteCreation`.
#[test]
fn should_apply_remote_creation() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    fixture.clear_events();

    let specifics = create_specifics_with_signon_realm(SIGNON_REALM_1);
    // Since this remote creation is the first entry in the database, it gets
    // the primary key 1.
    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![add_entity(&fixture, &specifics)],
    );
    assert!(error.is_none());

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[
            Event::CreateTransaction,
            Event::AddCredentialSync {
                signon_realm: SIGNON_REALM_1.to_string(),
            },
            Event::UpdateStorageKey {
                storage_key: "1".to_string(),
                signon_realm: SIGNON_REALM_1.to_string(),
            },
            Event::NotifyCredentialsChanged {
                primary_keys: vec![1],
            },
        ],
    );
    // The processor is not told about remote changes.
    assert_eq!(count_puts(&events), 0);
}

/// `ShouldIgnoreAndUntrackRemoteCreationWithInvalidData`.
#[test]
fn should_ignore_and_untrack_remote_creation_with_invalid_data() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    fixture
        .store
        .borrow_mut()
        .set_add_login_error(AddCredentialError::ConstraintViolation);
    fixture.clear_events();

    let specifics = create_specifics_with_signon_realm(SIGNON_REALM_1);
    let expected_hash = fixture.specifics_to_entity(&specifics).client_tag_hash;
    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![add_entity(&fixture, &specifics)],
    );
    assert!(error.is_none());
    assert_subsequence(
        &fixture.events(),
        &[Event::UntrackEntityForClientTagHash {
            hash: expected_hash.value().to_vec(),
        }],
    );
}

/// `ShouldApplyRemoteUpdate`.
#[test]
fn should_apply_remote_update() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    // Add the credential to the database.
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential(SIGNON_REALM_1, 1000));
    fixture.clear_events();

    let specifics = create_specifics_with_signon_realm(SIGNON_REALM_1);
    let entity = EntityChange::create_update("1000", fixture.specifics_to_entity(&specifics));
    let error = fixture
        .bridge
        .apply_incremental_sync_changes(fixture.bridge.create_metadata_change_list(), vec![entity]);
    assert!(error.is_none());

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[
            Event::CreateTransaction,
            Event::UpdateCredentialSync {
                signon_realm: SIGNON_REALM_1.to_string(),
            },
            Event::NotifyCredentialsChanged {
                primary_keys: vec![1000],
            },
        ],
    );
    // The processor is not told about remote changes.
    assert_eq!(count_puts(&events), 0);
    assert_eq!(
        count_events(&events, |event| matches!(
            event,
            Event::UpdateStorageKey { .. }
        )),
        0
    );
    // The updated credential has no password issues.
    let store = fixture.store.borrow();
    assert_eq!(store.updated.len(), 1);
    assert!(store.updated[0].password_issues.is_empty());
}

/// `ShouldApplyRemoteDeletion`.
#[test]
fn should_apply_remote_deletion() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential(SIGNON_REALM_1, 1000));
    fixture.clear_events();

    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![EntityChange::create_delete("1000", EntityData::new())],
    );
    assert!(error.is_none());

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[
            Event::CreateTransaction,
            Event::RemoveCredentialByPrimaryKeySync { primary_key: 1000 },
            Event::NotifyCredentialsChanged {
                primary_keys: vec![1000],
            },
        ],
    );
    // The processor is not told about remote changes.
    assert_eq!(
        count_events(&events, |event| matches!(event, Event::Delete { .. })),
        0
    );
}

/// `ShouldGetDataForStorageKey`.
#[test]
fn should_get_data_for_storage_key() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential(SIGNON_REALM_1, 1000));
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential(SIGNON_REALM_2, 1001));

    let first = fixture
        .get_data_from_bridge("1000")
        .expect("1000 is stored");
    assert_eq!(
        first.client_only_encrypted_data().signon_realm(),
        SIGNON_REALM_1
    );
    let second = fixture
        .get_data_from_bridge("1001")
        .expect("1001 is stored");
    assert_eq!(
        second.client_only_encrypted_data().signon_realm(),
        SIGNON_REALM_2
    );
}

/// `ShouldNotGetDataForNonExistingStorageKey`.
#[test]
fn should_not_get_data_for_non_existing_storage_key() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    assert!(fixture.get_data_from_bridge("1").is_none());
}

/// `ShouldMergeSyncRemoteAndLocalPasswords`.
#[test]
fn should_merge_sync_remote_and_local_passwords() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    // Form 1 and Form 2 are stored locally. Form 2 and Form 3 arrive as remote
    // creations. Form 3 gets the primary key 1, as the database assigns it.
    let form1 = make_stored_credential(SIGNON_REALM_1, 1000);
    let mut form2 = make_stored_credential(SIGNON_REALM_2, 1001);
    let mut specifics2 = create_specifics_with_signon_realm(SIGNON_REALM_2);
    let specifics3 = create_specifics_with_signon_realm(SIGNON_REALM_3);

    let now = test_now();
    let yesterday = now - TimeDelta::from_days(1);
    form2.date_created = yesterday;
    set_date_created(&mut specifics2, windows_epoch_micros(now));

    {
        let mut store = fixture.store.borrow_mut();
        store.add_login_with_primary_key(form1);
        store.add_login_with_primary_key(form2);
    }
    fixture.clear_events();

    // The local Form 1 goes to the processor. The remote Form 2 is newer than
    // the local one, so it updates the store. Form 3 is added to the store.
    let entity_changes = vec![
        add_entity(&fixture, &specifics2),
        add_entity(&fixture, &specifics3),
    ];
    let error = fixture
        .bridge
        .merge_full_sync_data(fixture.bridge.create_metadata_change_list(), entity_changes);
    assert!(error.is_none());

    let events = fixture.events();
    // Every write comes after the transaction begins. The reads before it are
    // not ordered by the C++ test.
    let transaction = events
        .iter()
        .position(|event| *event == Event::CreateTransaction)
        .expect("the merge creates a transaction");
    let writes_before_transaction = events[..transaction].iter().any(|event| {
        matches!(
            event,
            Event::Put { .. }
                | Event::UpdateStorageKey { .. }
                | Event::UpdateCredentialSync { .. }
                | Event::AddCredentialSync { .. }
        )
    });
    assert!(!writes_before_transaction);
    assert_subsequence(
        &events,
        &[Event::Put {
            storage_key: "1000".to_string(),
            signon_realm: SIGNON_REALM_1.to_string(),
        }],
    );
    assert_subsequence(
        &events,
        &[Event::UpdateStorageKey {
            storage_key: "1001".to_string(),
            signon_realm: SIGNON_REALM_2.to_string(),
        }],
    );
    assert_subsequence(
        &events,
        &[Event::UpdateCredentialSync {
            signon_realm: SIGNON_REALM_2.to_string(),
        }],
    );
    assert_subsequence(
        &events,
        &[
            Event::AddCredentialSync {
                signon_realm: SIGNON_REALM_3.to_string(),
            },
            Event::UpdateStorageKey {
                storage_key: "1".to_string(),
                signon_realm: SIGNON_REALM_3.to_string(),
            },
        ],
    );
    // The notification comes last, with the changed primary keys.
    assert_eq!(
        events.last(),
        Some(&Event::NotifyCredentialsChanged {
            primary_keys: vec![1, 1001],
        })
    );
    // The processor is not informed about Form 2 or Form 3.
    assert_eq!(
        count_events(&events, |event| matches!(
            event,
            Event::Put { storage_key, .. } if storage_key == "1001" || storage_key == "1"
        )),
        0
    );
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsChoosingTheMoreRecent`.
#[test]
fn should_merge_sync_remote_and_local_passwords_choosing_the_more_recent() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);

    let now = test_now();
    let yesterday = now - TimeDelta::from_days(1);

    // The local Form 1 is newer than the remote one.
    let mut form1 = make_stored_credential(SIGNON_REALM_1, 1000);
    form1.date_created = now;
    let mut specifics1 = create_specifics_with_signon_realm(SIGNON_REALM_1);
    set_date_created(&mut specifics1, windows_epoch_micros(yesterday));

    // The remote Form 2 is newer than the local one.
    let mut form2 = make_stored_credential(SIGNON_REALM_2, 1001);
    form2.date_created = yesterday;
    let mut specifics2 = create_specifics_with_signon_realm(SIGNON_REALM_2);
    set_date_created(&mut specifics2, windows_epoch_micros(now));

    {
        let mut store = fixture.store.borrow_mut();
        store.add_login_with_primary_key(form1);
        store.add_login_with_primary_key(form2);
    }
    fixture.clear_events();

    let entity_changes = vec![
        add_entity(&fixture, &specifics1),
        add_entity(&fixture, &specifics2),
    ];
    let error = fixture
        .bridge
        .merge_full_sync_data(fixture.bridge.create_metadata_change_list(), entity_changes);
    assert!(error.is_none());

    let events = fixture.events();
    // The processor learns the storage keys of both passwords.
    assert_subsequence(
        &events,
        &[Event::UpdateStorageKey {
            storage_key: "1000".to_string(),
            signon_realm: SIGNON_REALM_1.to_string(),
        }],
    );
    assert_subsequence(
        &events,
        &[Event::UpdateStorageKey {
            storage_key: "1001".to_string(),
            signon_realm: SIGNON_REALM_2.to_string(),
        }],
    );
    // The newer local Form 1 is put in the processor.
    assert_subsequence(
        &events,
        &[Event::Put {
            storage_key: "1000".to_string(),
            signon_realm: SIGNON_REALM_1.to_string(),
        }],
    );
    // The newer remote Form 2 updates the store.
    assert_subsequence(
        &events,
        &[Event::UpdateCredentialSync {
            signon_realm: SIGNON_REALM_2.to_string(),
        }],
    );
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsWithoutErrorWhenMetadataReadFails`.
/// A failed read of the sync metadata deletes it, and sync starts without an
/// error.
#[test]
fn should_merge_sync_remote_and_local_passwords_without_error_when_metadata_read_fails() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // Simulate a failed GetAllSyncMetadata() by returning no batch.
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| None));
    fixture.clear_events();

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[
            Event::DeleteAllSyncMetadata,
            Event::ModelReadyToSync {
                initial_sync_done: false,
                entities: 0,
            },
        ],
    );
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsWithErrorWhenStoreReadFails`.
#[test]
fn should_merge_sync_remote_and_local_passwords_with_error_when_store_read_fails() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_read_all_credentials_result(FormRetrievalResult::DbError);
    let error = fixture
        .bridge
        .merge_full_sync_data(fixture.bridge.create_metadata_change_list(), Vec::new());
    assert!(error.is_some());
}

/// `ShouldNotDeleteSyncMetadataWhenDoesNotExist`.
#[test]
fn should_not_delete_sync_metadata_when_does_not_exist() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Always,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(&events, &[Event::GetAllSyncMetadata]);
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
    // kNone is 0.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![0]);
}

/// The issue types of `issues`, in the order of `InsecureType`.
fn issue_types_of_proto(issues: &PasswordIssues) -> Vec<InsecureType> {
    let mut types = Vec::new();
    if issues.has_leaked_password_issue() {
        types.push(InsecureType::Leaked);
    }
    if issues.has_phished_password_issue() {
        types.push(InsecureType::Phished);
    }
    if issues.has_weak_password_issue() {
        types.push(InsecureType::Weak);
    }
    if issues.has_reused_password_issue() {
        types.push(InsecureType::Reused);
    }
    types
}

/// `PasswordIssuesHasExpectedInsecureTypes`: every expected type is set.
fn put_has_issues(puts: &Puts, storage_key: &str, expected: &[InsecureType]) -> bool {
    puts.borrow().iter().any(|(key, types)| {
        key == storage_key
            && expected
                .iter()
                .all(|expected_type| types.contains(expected_type))
    })
}

/// The `Put` calls of `storage_key` that carry all `expected` issue types.
fn assert_put_has_issues(puts: &Puts, storage_key: &str, expected: &[InsecureType]) {
    assert!(
        put_has_issues(puts, storage_key, expected),
        "no Put of {storage_key} with {expected:?} in {:?}",
        puts.borrow()
    );
}

/// A metadata batch with the initial sync done and one entity per storage key.
fn metadata_batch_with_initial_sync_done(storage_keys: &[&str]) -> Box<MetadataBatch> {
    let mut batch = MetadataBatch::default();
    let state = DataTypeState {
        initial_sync_state: Some(
            chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState::INITIAL_SYNC_DONE,
        ),
        notes_enabled_before_initial_sync_for_passwords: Some(true),
        ..Default::default()
    };
    batch.set_data_type_state(&state);
    for storage_key in storage_keys {
        batch.add_metadata(storage_key, Box::new(EntityMetadata::default()));
    }
    Box::new(batch)
}

/// `ShouldNotifyOnSyncEnable` of the account store.
#[test]
fn account_store_should_notify_on_sync_enable() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Always);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    let error = fixture.bridge_merge(vec![add_entity(
        &fixture,
        &create_specifics_with_signon_realm(SIGNON_REALM_1),
    )]);
    assert!(error.is_none());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before + 1);
}

/// `ShouldNotNotifyOnSyncChange` of the account store.
#[test]
fn account_store_should_not_notify_on_sync_change() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Always);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![add_entity(
            &fixture,
            &create_specifics_with_signon_realm(SIGNON_REALM_1),
        )],
    );
    assert!(error.is_none());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before);
}

/// `ShouldNotifyOnSyncDisableIfAccountStore`.
#[test]
fn account_store_should_notify_on_sync_disable_if_account_store() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Always);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    fixture
        .bridge
        .apply_disable_sync_changes(fixture.bridge.create_metadata_change_list());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before + 1);
}

/// `ShouldNotNotifyOnSyncChange` of the profile store.
#[test]
fn should_not_notify_on_sync_change() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![add_entity(
            &fixture,
            &create_specifics_with_signon_realm(SIGNON_REALM_1),
        )],
    );
    assert!(error.is_none());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before);
}

/// `ShouldNotifyOnSyncEnable` of the profile store.
#[test]
fn should_notify_on_sync_enable() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    let error = fixture.bridge_merge(vec![add_entity(
        &fixture,
        &create_specifics_with_signon_realm(SIGNON_REALM_1),
    )]);
    assert!(error.is_none());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before + 1);
}

/// `ShouldNotifyOnSyncDisableIfProfileStore`.
#[test]
fn should_notify_on_sync_disable_if_profile_store() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let before = fixture.sync_enabled_or_disabled_calls.get();

    fixture
        .bridge
        .apply_disable_sync_changes(fixture.bridge.create_metadata_change_list());
    assert_eq!(fixture.sync_enabled_or_disabled_calls.get(), before + 1);
}

/// `ShouldDeleteSyncMetadataWhenApplyDisableSyncChanges`.
#[test]
fn should_delete_sync_metadata_when_apply_disable_sync_changes() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.clear_events();
    fixture
        .bridge
        .apply_disable_sync_changes(fixture.bridge.create_metadata_change_list());
    assert_subsequence(&fixture.events(), &[Event::DeleteAllSyncMetadata]);
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsWithErrorWhenStoreAddFails`.
#[test]
fn should_merge_sync_remote_and_local_passwords_with_error_when_store_add_fails() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_add_login_error(AddCredentialError::DbError);
    let error = fixture.bridge_merge(vec![add_entity(
        &fixture,
        &create_specifics_with_signon_realm(SIGNON_REALM_1),
    )]);
    assert!(error.is_some());
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsWithErrorWhenStoreUpdateDataTypeStateFails`.
#[test]
fn should_merge_sync_remote_and_local_passwords_with_error_when_store_update_data_type_state_fails()
{
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_metadata_write_results(true, false);

    let mut metadata_changes = fixture.bridge.create_metadata_change_list();
    let state = DataTypeState {
        initial_sync_state: Some(
            chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState::INITIAL_SYNC_DONE,
        ),
        ..Default::default()
    };
    metadata_changes.update_data_type_state(&state);

    let error = fixture
        .bridge
        .merge_full_sync_data(metadata_changes, Vec::new());
    assert!(error.is_some());
}

/// `ShouldMergeSyncRemoteAndLocalPasswordsWithErrorWhenStoreUpdateEntityMetadataFails`.
#[test]
fn should_merge_sync_remote_and_local_passwords_with_error_when_store_update_entity_metadata_fails()
{
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_metadata_write_results(false, true);

    let mut metadata_changes = fixture.bridge.create_metadata_change_list();
    let metadata = EntityMetadata {
        server_id: Some("TestServerId".to_string()),
        ..Default::default()
    };
    metadata_changes.update_metadata("1", &metadata);

    let error = fixture
        .bridge
        .merge_full_sync_data(metadata_changes, Vec::new());
    assert!(error.is_some());
}

/// `ShouldApplyIncrementalSyncChangesWithErrorWhenStoreUpdateDataTypeStateFails`.
#[test]
fn should_apply_incremental_sync_changes_with_error_when_store_update_data_type_state_fails() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_metadata_write_results(true, false);

    let mut metadata_changes = fixture.bridge.create_metadata_change_list();
    let state = DataTypeState {
        initial_sync_state: Some(
            chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState::INITIAL_SYNC_DONE,
        ),
        ..Default::default()
    };
    metadata_changes.update_data_type_state(&state);

    let error = fixture
        .bridge
        .apply_incremental_sync_changes(metadata_changes, Vec::new());
    assert!(error.is_some());
}

/// `ShouldApplyIncrementalSyncChangesWithErrorWhenStoreUpdateEntityMetadataFails`.
#[test]
fn should_apply_incremental_sync_changes_with_error_when_store_update_entity_metadata_fails() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_metadata_write_results(false, true);

    let mut metadata_changes = fixture.bridge.create_metadata_change_list();
    let metadata = EntityMetadata {
        server_id: Some("TestServerId".to_string()),
        ..Default::default()
    };
    metadata_changes.update_metadata("1", &metadata);

    let error = fixture
        .bridge
        .apply_incremental_sync_changes(metadata_changes, Vec::new());
    assert!(error.is_some());
}

/// `ShouldMergeAndIgnoreAndUntrackRemotePasswordWithInvalidData`.
#[test]
fn should_merge_and_ignore_and_untrack_remote_password_with_invalid_data() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_add_login_error(AddCredentialError::ConstraintViolation);
    fixture.clear_events();

    let specifics = create_specifics_with_signon_realm(SIGNON_REALM_1);
    let expected_hash = fixture.specifics_to_entity(&specifics).client_tag_hash;
    let error = fixture.bridge_merge(vec![add_entity(&fixture, &specifics)]);
    assert!(error.is_none());
    assert_subsequence(
        &fixture.events(),
        &[Event::UntrackEntityForClientTagHash {
            hash: expected_hash.value().to_vec(),
        }],
    );
}

/// `ShouldPutSecurityIssuesOnLoginChange`.
#[test]
fn should_put_security_issues_on_login_change() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    // The first entry of the database gets the primary key 1.
    let issue_types = [InsecureType::Leaked, InsecureType::Reused];
    let form = make_stored_credential_with_issues(SIGNON_REALM_1, 1, &issue_types);
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(clone_stored_credential(&form));

    let changes = vec![change(ChangeType::Update, form)];
    fixture
        .bridge
        .act_on_password_store_changes(here!(), &changes);

    assert_put_has_issues(&fixture.puts, "1", &issue_types);
}

/// `ShouldAddLocalSecurityIssuesDuringInitialMerge`.
#[test]
fn should_add_local_security_issues_during_initial_merge() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let issue_types = [InsecureType::Leaked, InsecureType::Reused];
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential_with_issues(
            SIGNON_REALM_1,
            1000,
            &issue_types,
        ));

    let error = fixture.bridge_merge(Vec::new());
    assert!(error.is_none());
    assert_put_has_issues(&fixture.puts, "1000", &issue_types);
}

/// `GetDataWithIssuesForStorageKey`.
#[test]
fn get_data_with_issues_for_storage_key() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let issue_types = [InsecureType::Leaked, InsecureType::Reused];
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential_with_issues(
            SIGNON_REALM_1,
            1000,
            &issue_types,
        ));

    let specifics = fixture
        .get_data_from_bridge("1000")
        .expect("1000 is stored");
    let stored_types =
        issue_types_of_proto(specifics.client_only_encrypted_data().password_issues());
    for expected in issue_types {
        assert!(stored_types.contains(&expected));
    }
}

/// `ShouldAddRemoteInsecureCredentilasUponRemoteCreation`.
#[test]
fn should_add_remote_insecure_credentials_upon_remote_creation() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    let issue_types = [InsecureType::Leaked, InsecureType::Weak];
    let form = make_stored_credential_with_issues(SIGNON_REALM_1, 1, &issue_types);
    let specifics = create_specifics_with_signon_realm_and_issues(&issue_types);

    let error = fixture.bridge.apply_incremental_sync_changes(
        fixture.bridge.create_metadata_change_list(),
        vec![add_entity(&fixture, &specifics)],
    );
    assert!(error.is_none());
    let store = fixture.store.borrow();
    assert_eq!(store.added.len(), 1);
    assert_eq!(store.added[0].password_issues, form.password_issues);
}

/// `ShouldAddRemoteInsecureCredentialsDuringInitialMerge`.
#[test]
fn should_add_remote_insecure_credentials_during_initial_merge() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let issue_types = [InsecureType::Leaked, InsecureType::Reused];
    let form = make_stored_credential_with_issues(SIGNON_REALM_1, 1, &issue_types);
    let specifics = create_specifics_with_signon_realm_and_issues(&issue_types);

    let error = fixture.bridge_merge(vec![add_entity(&fixture, &specifics)]);
    assert!(error.is_none());
    let store = fixture.store.borrow();
    assert_eq!(store.added.len(), 1);
    assert_eq!(store.added[0].password_issues, form.password_issues);
}

/// `ShouldUpdateInsecureCredentialsDuringRemoteUpdate`.
#[test]
fn should_update_insecure_credentials_during_remote_update() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture.tracking.set(true);
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential(SIGNON_REALM_1, 1000));
    let issue_types = [InsecureType::Leaked, InsecureType::Reused];
    // The update has the same form, with the password issues added.
    let expected = make_stored_credential_with_issues(SIGNON_REALM_1, 1000, &issue_types);
    let specifics = create_specifics_with_signon_realm_and_issues(&issue_types);

    let entity = EntityChange::create_update("1000", fixture.specifics_to_entity(&specifics));
    let error = fixture
        .bridge
        .apply_incremental_sync_changes(fixture.bridge.create_metadata_change_list(), vec![entity]);
    assert!(error.is_none());
    let store = fixture.store.borrow();
    assert_eq!(store.updated.len(), 1);
    assert_eq!(store.updated[0].password_issues, expected.password_issues);
}

/// `ShouldUploadLocalWhenEqualPasswordsAndLocalPhishedDuringMerge`.
#[test]
fn should_upload_local_when_equal_passwords_and_local_phished_during_merge() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // The passwords are equal, but the local one is marked as phished.
    fixture
        .store
        .borrow_mut()
        .add_login_with_primary_key(make_stored_credential_with_issues(
            SIGNON_REALM_1,
            1000,
            &[InsecureType::Phished],
        ));
    let remote =
        create_specifics_with_signon_realm_and_issues(&[InsecureType::Reused, InsecureType::Weak]);

    let error = fixture.bridge_merge(vec![EntityChange::create_add(
        "1000",
        fixture.specifics_to_entity(&remote),
    )]);
    assert!(error.is_none());
    assert_put_has_issues(&fixture.puts, "1000", &[InsecureType::Phished]);
}

/// `EqualPasswordsAndEqualInsecureCredentialsDuringMerge`.
#[test]
fn equal_passwords_and_equal_insecure_credentials_during_merge() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let issue_types = [InsecureType::Reused, InsecureType::Weak];
    let now = test_now();
    let mut form = make_stored_credential_with_issues(SIGNON_REALM_1, 1000, &issue_types);
    form.date_created = now;
    fixture.store.borrow_mut().add_login_with_primary_key(form);
    fixture.clear_events();

    let mut specifics = create_specifics_with_signon_realm_and_issues(&issue_types);
    set_date_created(&mut specifics, windows_epoch_micros(now));

    let error = fixture.bridge_merge(vec![EntityChange::create_add(
        "1000",
        fixture.specifics_to_entity(&specifics),
    )]);
    assert!(error.is_none());
    let events = fixture.events();
    assert_eq!(
        count_events(&events, |event| matches!(
            event,
            Event::UpdateCredentialSync { .. }
        )),
        0
    );
    assert_eq!(count_puts(&events), 0);
}

/// `ShouldIgnoreDuplicateClientTagsInLocalStorage`.
#[test]
fn should_ignore_duplicate_client_tags_in_local_storage() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let form1 = make_stored_credential(SIGNON_REALM_1, 1000);
    let form2 = make_stored_credential(SIGNON_REALM_1, 1001);
    // The two local passwords share the client tag.
    assert_eq!(
        fixture
            .specifics_to_entity(&specifics_from_stored_credential_with_base(
                &form1,
                &PasswordSpecificsData::default(),
            ))
            .client_tag_hash,
        fixture
            .specifics_to_entity(&specifics_from_stored_credential_with_base(
                &form2,
                &PasswordSpecificsData::default(),
            ))
            .client_tag_hash
    );
    {
        let mut store = fixture.store.borrow_mut();
        store.add_login_with_primary_key(clone_stored_credential(&form1));
        store.add_login_with_primary_key(clone_stored_credential(&form2));
    }
    fixture.clear_events();

    let error = fixture.bridge_merge(vec![add_entity(
        &fixture,
        &create_specifics_with_signon_realm(SIGNON_REALM_1),
    )]);
    assert!(error.is_none());
    // UpdateStorageKey is called for exactly one of the two passwords.
    let events = fixture.events();
    assert_eq!(
        count_events(&events, |event| matches!(
            event,
            Event::UpdateStorageKey { .. }
        )),
        1
    );
    assert_eq!(count_puts(&events), 0);
}

/// `ShouldCallModelReadyUponConstructionWithMetadata`.
#[test]
fn should_call_model_ready_upon_construction_with_metadata() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            Some(metadata_batch_with_initial_sync_done(&["storage_key"]))
        }));
    fixture.clear_events();

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );
    assert_subsequence(
        &fixture.events(),
        &[Event::ModelReadyToSync {
            initial_sync_done: true,
            entities: 1,
        }],
    );
}

/// A metadata batch whose entities carry `specifics` as the cached remote
/// specifics, as `EntityMetadata::possibly_trimmed_base_specifics`.
fn metadata_batch_with_cached_specifics(data: PasswordSpecificsData) -> Box<MetadataBatch> {
    let mut batch = MetadataBatch::default();
    let specifics = EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Password(
            PasswordSpecifics {
                client_only_encrypted_data: Some(data),
                ..Default::default()
            },
        )),
        ..Default::default()
    };
    let metadata = EntityMetadata {
        possibly_trimmed_base_specifics: Some(specifics),
        ..Default::default()
    };
    batch.add_metadata("storage_key", Box::new(metadata));
    Box::new(batch)
}

/// A batch with only a data type state, and `entities` empty entries.
fn metadata_batch_with_state(state: DataTypeState, entities: usize) -> Box<MetadataBatch> {
    let mut batch = MetadataBatch::default();
    batch.set_data_type_state(&state);
    for index in 0..entities {
        batch.add_metadata(
            &format!("some_storage_key_{index}"),
            Box::new(EntityMetadata::default()),
        );
    }
    Box::new(batch)
}

/// The data type state of a sync that finished its initial sync, with the
/// notes flag set (the password notes are already downloaded).
fn initial_sync_done_state(notes_enabled: bool) -> DataTypeState {
    DataTypeState {
        initial_sync_state: Some(
            chromium_proto::components::sync::protocol::data_type_state::DataTypeState_InitialSyncState::INITIAL_SYNC_DONE,
        ),
        notes_enabled_before_initial_sync_for_passwords: notes_enabled.then_some(true),
        ..Default::default()
    }
}

/// The result of the `Event::ModelReadyToSync` of a batch with `entities`
/// entities. Initial sync is done when `done` is set.
fn model_ready(done: bool, entities: usize) -> Event {
    Event::ModelReadyToSync {
        initial_sync_done: done,
        entities,
    }
}

/// `ShouldRemoveSyncMetadataWhenSpecificsCacheContainsSupportedFields`.
#[test]
fn should_remove_sync_metadata_when_specifics_cache_contains_supported_fields() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let data = PasswordSpecificsData {
        username_value: Some("username".to_string()),
        ..Default::default()
    };
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(move || {
            Some(metadata_batch_with_cached_specifics(data.clone()))
        }));
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[Event::DeleteAllSyncMetadata, model_ready(false, 0)],
    );
    // kNewlySupportedFieldDetectedInUnsupportedFieldsCache is 4.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![4]);
}

/// `ShouldNotRemoveSyncMetadataWhenSpecificsCacheContainsUnsupportedFieldsOnly`.
#[test]
fn should_not_remove_sync_metadata_when_specifics_cache_contains_unsupported_fields_only() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let data = PasswordSpecificsData {
        unknown_fields: b"unknown".to_vec(),
        ..Default::default()
    };
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(move || {
            Some(metadata_batch_with_cached_specifics(data.clone()))
        }));
    fixture.clear_events();

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(&events, &[model_ready(false, 1)]);
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
}

/// `ShouldRemoveSyncMetadataToRedownloadPasswordNotes`.
#[test]
fn should_remove_sync_metadata_to_redownload_password_notes() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // The initial sync is done, but the notes flag is not set.
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            Some(metadata_batch_with_state(initial_sync_done_state(false), 0))
        }));
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[Event::DeleteAllSyncMetadata, model_ready(false, 0)],
    );
    // kPasswordsRequireRedownloadForPotentialNotesOnTheServer is 5.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![5]);
}

/// `ShouldNotRemoveSyncMetadataToRedownloadPasswordNotesWhenHasBeenAlreadyRedownloaded`.
#[test]
fn should_not_remove_sync_metadata_to_redownload_password_notes_when_already_redownloaded() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            Some(metadata_batch_with_state(initial_sync_done_state(true), 0))
        }));
    fixture.clear_events();

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(&events, &[model_ready(true, 0)]);
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
}

/// `ShouldNotRemoveSyncMetadataWhenSpecificsCacheIsEmpty`.
#[test]
fn should_not_remove_sync_metadata_when_specifics_cache_is_empty() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // An entity with an empty possibly trimmed base specifics.
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            let mut batch = MetadataBatch::default();
            batch.add_metadata("storage_key", Box::new(EntityMetadata::default()));
            Some(Box::new(batch))
        }));
    fixture.clear_events();

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(&events, &[model_ready(false, 1)]);
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
}

/// The feature state that enables `kClearUndecryptablePasswords`.
fn features_with(feature: &chromium_base::feature::Feature, enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(feature, enabled);
    features
}

/// `ShouldNotRemoveSyncMetadataWhenUndecryptablePasswordsWereNotDeleted`.
#[test]
fn should_not_remove_sync_metadata_when_undecryptable_passwords_were_not_deleted() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .push_were_undecryptable_logins_deleted(Some(false));
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Always,
        features_with(&CLEAR_UNDECRYPTABLE_PASSWORDS, true),
    );

    let events = fixture.events();
    assert_subsequence(&events, &[Event::GetAllSyncMetadata]);
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
    // kNone.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![0]);
}

/// `ShouldRemoveSyncMetadataWhenUndecryptablePasswordsWereDeleted`.
#[test]
fn should_remove_sync_metadata_when_undecryptable_passwords_were_deleted() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    {
        let mut store = fixture.store.borrow_mut();
        // The first call finds no value, and the second one finds that the
        // undecryptable passwords were deleted.
        store.push_were_undecryptable_logins_deleted(None);
        store.push_were_undecryptable_logins_deleted(Some(true));
        store.push_read_all_credentials_result(FormRetrievalResult::Success);
    }
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Always,
        features_with(&CLEAR_UNDECRYPTABLE_PASSWORDS, true),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[
            Event::GetAllSyncMetadata,
            Event::ReadAllCredentials,
            Event::DeleteAllSyncMetadata,
        ],
    );
    // kReadSuccessButCleared is 3.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![3]);
}

/// `ShouldRemoveSyncMetadataWhenUndecryptablePasswordsWereDeletedEarlier`.
#[test]
fn should_remove_sync_metadata_when_undecryptable_passwords_were_deleted_earlier() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .push_were_undecryptable_logins_deleted(Some(true));
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Always,
        features_with(&CLEAR_UNDECRYPTABLE_PASSWORDS, true),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[Event::GetAllSyncMetadata, Event::DeleteAllSyncMetadata],
    );
    assert_eq!(
        count_events(&events, |event| *event == Event::ReadAllCredentials),
        0
    );
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![3]);
}

/// `ShouldRemoveSyncMetadataWhenUndecryptablePasswordsDetected`.
#[test]
fn should_remove_sync_metadata_when_undecryptable_passwords_detected() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // A valid batch that does not trigger the other clearing conditions.
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            Some(metadata_batch_with_state(initial_sync_done_state(true), 1))
        }));
    // Reading the credentials finds undecryptable passwords.
    fixture
        .store
        .borrow_mut()
        .set_read_all_credentials_result(FormRetrievalResult::EncryptionServiceFailure);
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        FeatureList::default(),
    );

    let events = fixture.events();
    assert_subsequence(
        &events,
        &[Event::DeleteAllSyncMetadata, model_ready(false, 0)],
    );
    // kReadSuccessButClearedDueToUndecryptablePasswords is 7.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![7]);
}

/// `ShouldNotRemoveSyncMetadataWhenUndecryptablePasswordsDetectedButShouldRecoverPasswordsDuringMergeIsFalse`.
#[test]
fn should_not_remove_sync_metadata_when_undecryptable_passwords_detected_but_recover_is_false() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    fixture
        .store
        .borrow_mut()
        .set_get_all_sync_metadata(Box::new(|| {
            Some(metadata_batch_with_state(initial_sync_done_state(true), 1))
        }));
    fixture
        .store
        .borrow_mut()
        .set_read_all_credentials_result(FormRetrievalResult::EncryptionServiceFailure);
    fixture.clear_events();
    let before = sample_count(SYNC_METADATA_READ_ERROR);

    let _bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        features_with(&CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC, false),
    );

    let events = fixture.events();
    assert_eq!(
        count_events(&events, |event| *event == Event::DeleteAllSyncMetadata),
        0
    );
    // kNone.
    assert_eq!(samples_since(SYNC_METADATA_READ_ERROR, before), vec![0]);
}

/// `ShouldFixWhenDatabaseEncryptionFails`, for each of the two failures that
/// the parameter of the C++ test covers.
fn should_fix_when_database_encryption_fails(failure: FormRetrievalResult) {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    // Reading fails with the encryption failure, the undecryptable passwords
    // are deleted, and reading then succeeds.
    {
        let mut store = fixture.store.borrow_mut();
        store.push_read_all_credentials_result(failure);
        store.push_read_all_credentials_result(FormRetrievalResult::Success);
        store.set_delete_undecryptable_result(DatabaseCleanupResult::Success);
    }
    fixture.clear_events();

    let error = fixture.bridge_merge(Vec::new());
    assert!(error.is_none());
    assert_subsequence(
        &fixture.events(),
        &[
            Event::ReadAllCredentials,
            Event::DeleteUndecryptableCredentials,
            Event::ReadAllCredentials,
        ],
    );
}

/// `ShouldFixWhenDatabaseEncryptionFails` with `kEncryptionServiceFailure`.
#[test]
fn should_fix_when_database_encryption_fails_service_failure() {
    should_fix_when_database_encryption_fails(FormRetrievalResult::EncryptionServiceFailure);
}

/// `ShouldFixWhenDatabaseEncryptionFails` with
/// `kEncryptionServiceFailureWithPartialData`.
#[test]
fn should_fix_when_database_encryption_fails_partial_data() {
    should_fix_when_database_encryption_fails(
        FormRetrievalResult::EncryptionServiceFailureWithPartialData,
    );
}

/// `UniquePositionDebugString` of the tests. The debugging dump of these tests
/// has no unique positions.
struct NoPositions;

impl UniquePositionDebugString for NoPositions {
    fn to_debug_string(&self, _proto: &UniquePosition) -> String {
        String::new()
    }
}

/// `TimeDebugString` of the tests. The dump of these tests has no times that
/// they check.
struct NoTimes;

impl TimeDebugString for NoTimes {
    fn get_time_debug_string(&self, _time: Time) -> String {
        String::new()
    }
}

/// The value of the dotted `path` of `dict`, if it is a dictionary at each step.
fn dict_at_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a Dict> {
    path.split('.').try_fold(dict, |current, key| {
        current.get(key).and_then(Value::as_dict)
    })
}

/// `FindStrByDottedPath`.
fn str_at_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a str> {
    let (parent, leaf) = path.rsplit_once('.')?;
    dict_at_dotted_path(dict, parent)?
        .get(leaf)
        .and_then(Value::as_str)
}

/// `FindListByDottedPath`.
fn list_at_dotted_path<'a>(dict: &'a Dict, path: &str) -> Option<&'a List> {
    let (parent, leaf) = path.rsplit_once('.')?;
    dict_at_dotted_path(dict, parent)?
        .get(leaf)
        .and_then(Value::as_list)
}

/// `ShouldGetAllDataForDebuggingWithRedactedPassword`.
#[test]
fn should_get_all_data_for_debugging_with_redacted_password() {
    let mut fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let mut form1 = make_stored_credential(SIGNON_REALM_1, 1000);
    form1.password_value = PasswordString::new(utf16("hunter2"));
    form1.notes = vec![PasswordNote::new(
        utf16("recovery"),
        utf16("my secret note"),
        Time::from_time_t(100),
        true,
    )];
    let mut form2 = make_stored_credential(SIGNON_REALM_2, 1001);
    form2.password_value = PasswordString::new(utf16("another_pwd"));
    {
        let mut store = fixture.store.borrow_mut();
        store.add_login_with_primary_key(form1);
        store.add_login_with_primary_key(form2);
    }

    let mut batch = fixture.bridge.get_all_data_for_debugging();
    assert!(batch.has_next());
    let (key1, data1) = batch.next();
    assert!(batch.has_next());
    let (key2, data2) = batch.next();
    assert!(!batch.has_next());

    let mut dicts_by_key: BTreeMap<String, Dict> = BTreeMap::new();
    dicts_by_key.insert(key1, data1.to_dictionary_value(&NoPositions, &NoTimes));
    dicts_by_key.insert(key2, data2.to_dictionary_value(&NoPositions, &NoTimes));
    let dict1 = dicts_by_key.get("1000").expect("1000 is dumped");
    let dict2 = dicts_by_key.get("1001").expect("1001 is dumped");

    assert_eq!(
        str_at_dotted_path(
            dict1,
            "SPECIFICS.password.client_only_encrypted_data.password_value"
        ),
        Some("<7-byte secret>")
    );
    let notes = list_at_dotted_path(
        dict1,
        "SPECIFICS.password.client_only_encrypted_data.notes.note",
    )
    .expect("the note is dumped");
    assert_eq!(notes.len(), 1);
    let note = notes
        .first()
        .and_then(Value::as_dict)
        .expect("a note dictionary");
    assert_eq!(
        note.get("value").and_then(Value::as_str),
        Some("<14-byte secret>")
    );

    assert_eq!(
        str_at_dotted_path(
            dict2,
            "SPECIFICS.password.client_only_encrypted_data.password_value"
        ),
        Some("<11-byte secret>")
    );
}

/// The password specifics with every supported field set, and with unknown
/// fields in the client-only data.
fn specifics_with_all_supported_fields() -> EntitySpecifics {
    let data = PasswordSpecificsData {
        scheme: Some(2),
        signon_realm: Some(SIGNON_REALM_1.to_string()),
        origin: Some("http://www.origin.com/".to_string()),
        action: Some("action".to_string()),
        username_element: Some("username_element".to_string()),
        username_value: Some("username_value".to_string()),
        password_element: Some("password_element".to_string()),
        password_value: Some("password_value".to_string()),
        date_created: Some(1000),
        blacklisted: Some(false),
        r#type: Some(0),
        times_used: Some(1),
        display_name: Some("display_name".to_string()),
        avatar_url: Some("avatar_url".to_string()),
        federation_url: Some("federation_url".to_string()),
        date_last_used: Some(1000),
        password_issues: Some(create_password_issues(&[InsecureType::Leaked])),
        date_password_modified_windows_epoch_micros: Some(1000),
        actor_login_approved: Some(true),
        unknown_fields: b"unknown_fields".to_vec(),
        ..Default::default()
    };
    password_entity_specifics(data)
}

/// The entity specifics that carry `data` as the client-only password data.
fn password_entity_specifics(data: PasswordSpecificsData) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Password(
            PasswordSpecifics {
                client_only_encrypted_data: Some(data),
                ..Default::default()
            },
        )),
        ..Default::default()
    }
}

/// `TrimAllSupportedFieldsFromRemoteSpecificsPreservesOnlyUnknownFieldsWithActorPermissions`.
#[test]
fn trim_all_supported_fields_preserves_only_unknown_fields_with_actor_permissions() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        features_with(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS, true),
    );
    let expected = password_entity_specifics(PasswordSpecificsData {
        unknown_fields: b"unknown_fields".to_vec(),
        ..Default::default()
    });

    let trimmed = bridge
        .trim_all_supported_fields_from_remote_specifics(&specifics_with_all_supported_fields());
    assert_eq!(trimmed.encode(), expected.encode());
    assert_eq!(trimmed, expected);
}

/// `TrimAllSupportedFieldsFromRemoteSpecificsPreservesOnlyUnknownFieldsNoActorPermissions`.
#[test]
fn trim_all_supported_fields_preserves_only_unknown_fields_no_actor_permissions() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let bridge = fixture.new_bridge(
        WipeModelUponSyncDisabledBehavior::Never,
        features_with(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS, false),
    );
    // Without the feature, actor_login_approved is not a supported field, so it
    // survives the trimming.
    let expected = password_entity_specifics(PasswordSpecificsData {
        unknown_fields: b"unknown_fields".to_vec(),
        actor_login_approved: Some(true),
        ..Default::default()
    });

    let mut specifics = specifics_with_all_supported_fields();
    if let Some(EntitySpecifics_SpecificsVariantOneof::Password(password)) =
        &mut specifics.specifics_variant
    {
        if let Some(data) = &mut password.client_only_encrypted_data {
            data.actor_login_approved = Some(true);
        }
    }

    let trimmed = bridge.trim_all_supported_fields_from_remote_specifics(&specifics);
    assert_eq!(trimmed.encode(), expected.encode());
    assert_eq!(trimmed, expected);
}

/// `TrimRemoteSpecificsReturnsEmptyProtoWhenAllFieldsAreSupported`.
#[test]
fn trim_remote_specifics_returns_empty_proto_when_all_fields_are_supported() {
    let fixture = Fixture::with_wipe_behavior(WipeModelUponSyncDisabledBehavior::Never);
    let specifics = password_entity_specifics(PasswordSpecificsData {
        username_value: Some("username_value".to_string()),
        ..Default::default()
    });
    let trimmed = fixture
        .bridge
        .trim_all_supported_fields_from_remote_specifics(&specifics);
    assert!(trimmed.encode().is_empty());
}

#[test]
fn parse_primary_key_keeps_the_partial_value_of_the_storage_key() {
    use crate::password_sync_bridge::parse_primary_key;

    // base::StringToInt keeps the digits read before an invalid character, the
    // bound of int on overflow, and the value after leading whitespace.
    assert_eq!(parse_primary_key("12abc").value(), 12);
    assert_eq!(parse_primary_key(" 7").value(), 7);
    assert_eq!(parse_primary_key("+8").value(), 8);
    assert_eq!(parse_primary_key("-5").value(), -5);
    assert_eq!(parse_primary_key("99999999999").value(), i32::MAX);
    assert_eq!(parse_primary_key("-99999999999").value(), i32::MIN);
    assert_eq!(parse_primary_key("").value(), 0);
    assert_eq!(parse_primary_key("x").value(), 0);
}
