// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `incoming_password_sharing_invitation_sync_bridge_unittest.cc`.
//!
//! The data type store is a fake that keeps the sync metadata in memory, and
//! runs its callbacks when the test calls [`Env::flush`], as the C++ store posts
//! them. The change processor is a fake that records its calls.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState,
};
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
    IncomingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData,
    PasswordSharingInvitationData_PasswordGroupData,
    PasswordSharingInvitationData_PasswordGroupElementData, UserDisplayInfo, UserInfo,
};
use chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics;
use components_history_s2::model::entity_change::EntityChange;
use components_password_manager_s4::browser::password_form::Scheme;
use components_sync_s1::base::deletion_origin::DeletionOrigin;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s5::entity_data::EntityData;
use google_apis_gaia_s1::gaia_id::GaiaId;

use super::{
    CommitCallback, IncomingInvitationReceiver, IncomingPasswordSharingInvitationSyncBridge,
    ReadMetadataCallback, StoreFactory, StoreInitCallback, SyncMetadataStore, SyncWriteBatch,
};
use components_sync_s5::data_type_sync_bridge::DataTypeSyncBridge;

const PASSWORD_VALUE: &str = "password";
const SIGNON_REALM: &str = "signon_realm";
const ORIGIN: &str = "http://abc.com/";
const USERNAME_ELEMENT: &str = "username_element";
const USERNAME_VALUE: &str = "username";
const PASSWORD_ELEMENT: &str = "password_element";
const PASSWORD_DISPLAY_NAME: &str = "password_display_name";
const PASSWORD_AVATAR_URL: &str = "http://avatar.url/";
const SENDER_EMAIL: &str = "sender@gmail.com";
const SENDER_DISPLAY_NAME: &str = "sender_display_name";
const SENDER_PROFILE_IMAGE_URL: &str = "http://www.sender/profile_iamge";
/// A version 4 UUID in lowercase. The C++ test uses a random one.
const GUID: &str = "3f2504e0-4f89-41d3-9a0c-0305e82c3301";

/// The queued store callbacks.
type Queue = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

/// The fake receiver: it records the invitations.
#[derive(Default)]
struct FakeReceiver {
    invitations: Vec<IncomingPasswordSharingInvitationSpecifics>,
}

impl IncomingInvitationReceiver for FakeReceiver {
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    ) {
        self.invitations.push(invitation);
    }
}

/// The sync metadata of the fake store. It also takes the changes of the
/// metadata change lists that are committed.
#[derive(Default, Clone)]
struct PersistedMetadata {
    state: DataTypeState,
    entities: BTreeMap<String, EntityMetadata>,
}

impl MetadataChangeList for PersistedMetadata {
    fn update_data_type_state(&mut self, data_type_state: &DataTypeState) {
        self.state = data_type_state.clone();
    }

    fn clear_data_type_state(&mut self) {
        self.state = DataTypeState::default();
    }

    fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata) {
        self.entities
            .insert(storage_key.to_string(), metadata.clone());
    }

    fn clear_metadata(&mut self, storage_key: &str) {
        self.entities.remove(storage_key);
    }

    fn transfer_changes_to(&mut self, _other: &mut dyn MetadataChangeList) {}

    fn drop_all_changes(&mut self) {}
}

/// The fake store. Its callbacks are queued, and run by [`Env::flush`].
struct FakeStore {
    persisted: Rc<RefCell<PersistedMetadata>>,
    queue: Queue,
}

struct FakeWriteBatch {
    metadata_change_list: Box<dyn MetadataChangeList>,
}

impl SyncWriteBatch for FakeWriteBatch {
    fn metadata_change_list(&mut self) -> &mut dyn MetadataChangeList {
        self.metadata_change_list.as_mut()
    }
}

impl SyncMetadataStore for FakeStore {
    type WriteBatch = FakeWriteBatch;

    fn read_all_metadata(&mut self, callback: ReadMetadataCallback) {
        let persisted = Rc::clone(&self.persisted);
        self.queue.borrow_mut().push_back(Box::new(move || {
            let persisted = persisted.borrow();
            let mut batch = MetadataBatch::default();
            batch.set_data_type_state(&persisted.state);
            for (storage_key, metadata) in &persisted.entities {
                batch.add_metadata(storage_key, Box::new(metadata.clone()));
            }
            callback(None, Some(batch));
        }));
    }

    fn create_write_batch(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
    ) -> FakeWriteBatch {
        FakeWriteBatch {
            metadata_change_list,
        }
    }

    fn commit_write_batch(&mut self, mut batch: FakeWriteBatch, callback: CommitCallback) {
        let persisted = Rc::clone(&self.persisted);
        self.queue.borrow_mut().push_back(Box::new(move || {
            batch
                .metadata_change_list
                .transfer_changes_to(&mut *persisted.borrow_mut());
            callback(None);
        }));
    }

    fn delete_all_data_and_metadata(
        &mut self,
        mut metadata_change_list: Box<dyn MetadataChangeList>,
        callback: CommitCallback,
    ) {
        let persisted = Rc::clone(&self.persisted);
        self.queue.borrow_mut().push_back(Box::new(move || {
            *persisted.borrow_mut() = PersistedMetadata::default();
            metadata_change_list.transfer_changes_to(&mut *persisted.borrow_mut());
            callback(None);
        }));
    }
}

/// What the fake processor recorded.
#[derive(Default)]
struct ProcessorLog {
    deleted_storage_keys: Vec<String>,
    /// For each `ModelReadyToSync`: whether the initial sync is done, and the
    /// number of entities.
    ready: Vec<(bool, usize)>,
    errors: Vec<ModelError>,
}

/// The fake change processor, which records into a shared log.
struct FakeProcessor {
    log: Rc<RefCell<ProcessorLog>>,
}

impl DataTypeLocalChangeProcessor for FakeProcessor {
    type EntityData = EntityData;
    type Bridge = RefCell<
        IncomingPasswordSharingInvitationSyncBridge<FakeProcessor, FakeStore, FakeReceiver>,
    >;
    type ControllerDelegate = dyn DataTypeControllerDelegate<ActivationResponse = ()>;

    fn put(
        &mut self,
        _storage_key: &str,
        _entity_data: Box<EntityData>,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        panic!("the bridge does not put entities");
    }

    fn delete(
        &mut self,
        storage_key: &str,
        _origin: &DeletionOrigin,
        _metadata_change_list: &mut dyn MetadataChangeList,
    ) {
        self.log
            .borrow_mut()
            .deleted_storage_keys
            .push(storage_key.to_string());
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

    fn untrack_entity_for_client_tag_hash(
        &mut self,
        _client_tag_hash: &components_sync_s1::base::client_tag_hash::ClientTagHash,
    ) {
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

    fn on_model_starting(
        &mut self,
        _bridge: std::rc::Weak<
            RefCell<
                IncomingPasswordSharingInvitationSyncBridge<FakeProcessor, FakeStore, FakeReceiver>,
            >,
        >,
    ) {
    }

    fn model_ready_to_sync(&mut self, batch: Box<MetadataBatch>) {
        let state = batch.get_data_type_state();
        let initial_sync_done =
            state.initial_sync_state == Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE);
        self.log
            .borrow_mut()
            .ready
            .push((initial_sync_done, batch.get_all_metadata().len()));
    }

    fn is_tracking_metadata(&self) -> bool {
        true
    }

    fn tracked_gaia_id(&self) -> GaiaId {
        GaiaId::default()
    }

    fn tracked_cache_guid(&self) -> String {
        String::new()
    }

    fn report_error(&mut self, error: &ModelError) {
        self.log.borrow_mut().errors.push(error.clone());
    }

    fn get_error(&self) -> Option<ModelError> {
        None
    }

    fn get_controller_delegate(
        &mut self,
    ) -> std::rc::Weak<dyn DataTypeControllerDelegate<ActivationResponse = ()>> {
        panic!("the bridge does not use the controller delegate");
    }

    fn get_unique_position_for_storage_key(
        &self,
        _storage_key: &str,
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        panic!("the bridge does not use unique positions");
    }

    fn get_weak_ptr(_this: &Rc<Self>) -> std::rc::Weak<Self> {
        panic!("the bridge does not use weak pointers to the processor");
    }

    fn get_possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> &EntitySpecifics {
        panic!("the bridge does not read remote specifics");
    }

    fn unique_position_after(
        &self,
        _storage_key_before: &str,
        _client_tag_hash: &components_sync_s1::base::client_tag_hash::ClientTagHash,
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        panic!("the bridge does not use unique positions");
    }

    fn unique_position_before(
        &self,
        _storage_key_after: &str,
        _client_tag_hash: &components_sync_s1::base::client_tag_hash::ClientTagHash,
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        panic!("the bridge does not use unique positions");
    }

    fn unique_position_between(
        &self,
        _storage_key_before: &str,
        _storage_key_after: &str,
        _client_tag_hash: &components_sync_s1::base::client_tag_hash::ClientTagHash,
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        panic!("the bridge does not use unique positions");
    }

    fn unique_position_for_initial_entity(
        &self,
        _client_tag_hash: &components_sync_s1::base::client_tag_hash::ClientTagHash,
    ) -> chromium_proto::components::sync::protocol::unique_position::UniquePosition {
        panic!("the bridge does not use unique positions");
    }
}

type Bridge = IncomingPasswordSharingInvitationSyncBridge<FakeProcessor, FakeStore, FakeReceiver>;

/// The fakes of one test, with the bridge.
struct Env {
    queue: Queue,
    persisted: Rc<RefCell<PersistedMetadata>>,
    log: Rc<RefCell<ProcessorLog>>,
    receiver: Rc<RefCell<FakeReceiver>>,
    bridge: Rc<RefCell<Bridge>>,
}

impl Env {
    fn new() -> Self {
        let persisted = Rc::new(RefCell::new(PersistedMetadata::default()));
        Self::with_store(persisted)
    }

    /// `CreateBridgeAndWaitForReadyToSync`, with the store of `persisted`.
    fn with_store(persisted: Rc<RefCell<PersistedMetadata>>) -> Self {
        let queue: Queue = Rc::new(RefCell::new(VecDeque::new()));
        let log = Rc::new(RefCell::new(ProcessorLog::default()));
        let processor = FakeProcessor {
            log: Rc::clone(&log),
        };
        let factory_persisted = Rc::clone(&persisted);
        let factory_queue = Rc::clone(&queue);
        let factory: StoreFactory<FakeStore> =
            Box::new(move |init: StoreInitCallback<FakeStore>| {
                init(
                    None,
                    Some(FakeStore {
                        persisted: factory_persisted,
                        queue: factory_queue,
                    }),
                );
            });
        let bridge = Bridge::new(processor, factory);
        let receiver = Rc::new(RefCell::new(FakeReceiver::default()));
        bridge
            .borrow_mut()
            .set_password_receiver_service(Rc::clone(&receiver));
        let env = Self {
            queue,
            persisted,
            log,
            receiver,
            bridge,
        };
        env.flush();
        env
    }

    /// Runs the queued callbacks of the store, as the posted tasks would run.
    fn flush(&self) {
        loop {
            let next = self.queue.borrow_mut().pop_front();
            match next {
                Some(task) => task(),
                None => break,
            }
        }
    }

    /// The metadata change list that the bridge creates.
    fn create_metadata_change_list(&self) -> Box<dyn MetadataChangeList> {
        self.bridge.borrow().create_metadata_change_list()
    }
}

fn make_specifics() -> IncomingPasswordSharingInvitationSpecifics {
    let element = PasswordSharingInvitationData_PasswordGroupElementData {
        scheme: Some(Scheme::Html as i32),
        signon_realm: Some(SIGNON_REALM.to_string()),
        origin: Some(ORIGIN.to_string()),
        username_element: Some(USERNAME_ELEMENT.to_string()),
        password_element: Some(PASSWORD_ELEMENT.to_string()),
        display_name: Some(PASSWORD_DISPLAY_NAME.to_string()),
        avatar_url: Some(PASSWORD_AVATAR_URL.to_string()),
        ..Default::default()
    };
    IncomingPasswordSharingInvitationSpecifics {
        guid: Some(GUID.to_string()),
        sender_info: Some(UserInfo {
            user_display_info: Some(UserDisplayInfo {
                email: Some(SENDER_EMAIL.to_string()),
                display_name: Some(SENDER_DISPLAY_NAME.to_string()),
                profile_image_url: Some(SENDER_PROFILE_IMAGE_URL.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }),
        client_only_unencrypted_data: Some(PasswordSharingInvitationData {
            password_group_data: Some(PasswordSharingInvitationData_PasswordGroupData {
                password_value: Some(PASSWORD_VALUE.to_string()),
                username_value: Some(USERNAME_VALUE.to_string()),
                element_data: vec![element],
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn entity_data_from_specifics(
    specifics: &IncomingPasswordSharingInvitationSpecifics,
) -> EntityData {
    EntityData {
        specifics: EntitySpecifics {
            specifics_variant: Some(
                EntitySpecifics_SpecificsVariantOneof::IncomingPasswordSharingInvitation(
                    specifics.clone(),
                ),
            ),
            ..Default::default()
        },
        name: "test".to_string(),
        ..Default::default()
    }
}

fn make_entity_data() -> EntityData {
    entity_data_from_specifics(&make_specifics())
}

fn entity_change_from_specifics(
    specifics: &IncomingPasswordSharingInvitationSpecifics,
) -> Box<EntityChange> {
    EntityChange::create_add(
        specifics.guid.as_deref().unwrap_or_default(),
        entity_data_from_specifics(specifics),
    )
}

#[test]
fn should_return_client_tag() {
    let env = Env::new();
    let bridge = env.bridge.borrow();
    assert!(bridge.supports_get_client_tag());
    assert!(!bridge.get_client_tag(&make_entity_data()).is_empty());
}

#[test]
fn should_process_incremental_incoming_invitations() {
    let env = Env::new();
    let metadata_changes = env.create_metadata_change_list();
    let entity_changes = vec![entity_change_from_specifics(&make_specifics())];
    let storage_key = entity_changes[0].storage_key().to_string();

    let result = env
        .bridge
        .borrow_mut()
        .apply_incremental_sync_changes(metadata_changes, entity_changes);
    env.flush();

    assert_eq!(None, result);
    assert_eq!(vec![storage_key], env.log.borrow().deleted_storage_keys);
    let receiver = env.receiver.borrow();
    assert_eq!(1, receiver.invitations.len());
    check_received_invitation(&receiver.invitations[0]);
}

/// The fields of the invitation that the receiver gets.
fn check_received_invitation(received: &IncomingPasswordSharingInvitationSpecifics) {
    let credentials = received
        .client_only_unencrypted_data
        .as_ref()
        .and_then(|data| data.password_group_data.as_ref())
        .unwrap();
    assert_eq!(credentials.password_value.as_deref(), Some(PASSWORD_VALUE));
    assert_eq!(credentials.username_value.as_deref(), Some(USERNAME_VALUE));
    let element = &credentials.element_data[0];
    assert_eq!(element.scheme(), Scheme::Html as i32);
    assert_eq!(element.signon_realm.as_deref(), Some(SIGNON_REALM));
    assert_eq!(element.origin.as_deref(), Some(ORIGIN));
    assert_eq!(element.username_element.as_deref(), Some(USERNAME_ELEMENT));
    assert_eq!(element.password_element.as_deref(), Some(PASSWORD_ELEMENT));
    assert_eq!(element.display_name.as_deref(), Some(PASSWORD_DISPLAY_NAME));
    assert_eq!(element.avatar_url.as_deref(), Some(PASSWORD_AVATAR_URL));
    let display = received
        .sender_info
        .as_ref()
        .and_then(|info| info.user_display_info.as_ref())
        .unwrap();
    assert_eq!(display.email.as_deref(), Some(SENDER_EMAIL));
    assert_eq!(display.display_name.as_deref(), Some(SENDER_DISPLAY_NAME));
    assert_eq!(
        display.profile_image_url.as_deref(),
        Some(SENDER_PROFILE_IMAGE_URL)
    );
}

#[test]
fn should_process_invitations_during_initial_merge() {
    let env = Env::new();
    let metadata_changes = env.create_metadata_change_list();
    let entity_changes = vec![entity_change_from_specifics(&make_specifics())];

    let result = env
        .bridge
        .borrow_mut()
        .merge_full_sync_data(metadata_changes, entity_changes);
    env.flush();

    assert_eq!(None, result);
    assert_eq!(
        vec![GUID.to_string()],
        env.log.borrow().deleted_storage_keys
    );
    // Check only the password value for sanity, the other fields are covered by
    // the incremental test.
    let receiver = env.receiver.borrow();
    assert_eq!(
        receiver.invitations[0]
            .client_only_unencrypted_data
            .as_ref()
            .and_then(|data| data.password_group_data.as_ref())
            .and_then(|group| group.password_value.as_deref()),
        Some(PASSWORD_VALUE)
    );
}

#[test]
fn should_store_and_load_sync_metadata() {
    let env = Env::new();
    // The first call is expected in the very beginning, when there is no
    // metadata yet.
    assert_eq!(vec![(false, 0)], env.log.borrow().ready);

    // Simulate the initial sync merge.
    let mut metadata_changes = env.create_metadata_change_list();
    let data_type_state = DataTypeState {
        initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
        ..Default::default()
    };
    metadata_changes.update_data_type_state(&data_type_state);
    let result = env
        .bridge
        .borrow_mut()
        .merge_full_sync_data(metadata_changes, Vec::new());
    env.flush();
    assert_eq!(None, result);

    // Simulate restarting the sync bridge, with the same store. The second
    // initialization has the metadata with the initial sync done, and no
    // entities.
    let restarted = Env::with_store(Rc::clone(&env.persisted));
    assert_eq!(vec![(true, 0)], restarted.log.borrow().ready);
}

#[test]
fn is_entity_data_valid_accepts_valid_invitations() {
    let env = Env::new();
    assert!(env
        .bridge
        .borrow()
        .is_entity_data_valid(&make_entity_data()));
}

#[test]
fn is_entity_data_valid_rejects_invalid_invitations() {
    let env = Env::new();
    let bridge = env.bridge.borrow();
    // Missing invitation specifics.
    assert!(!bridge.is_entity_data_valid(&EntityData::default()));
    {
        // Other data type.
        let other_type = EntityData {
            specifics: EntitySpecifics {
                specifics_variant: Some(EntitySpecifics_SpecificsVariantOneof::Password(
                    PasswordSpecifics::default(),
                )),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(!bridge.is_entity_data_valid(&other_type));
    }
    // Invalid GUID.
    {
        let mut specifics = make_specifics();
        specifics.guid = Some("not-a-uuid".to_string());
        assert!(!bridge.is_entity_data_valid(&entity_data_from_specifics(&specifics)));
    }
    // Missing sender email.
    {
        let mut specifics = make_specifics();
        if let Some(display) = specifics
            .sender_info
            .as_mut()
            .and_then(|info| info.user_display_info.as_mut())
        {
            display.email = None;
        }
        assert!(!bridge.is_entity_data_valid(&entity_data_from_specifics(&specifics)));
    }
    // Missing `client_only_unencrypted_data`.
    {
        let mut specifics = make_specifics();
        specifics.client_only_unencrypted_data = None;
        assert!(!bridge.is_entity_data_valid(&entity_data_from_specifics(&specifics)));
    }
}
