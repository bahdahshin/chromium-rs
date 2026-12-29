// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_sync_bridge.{h,cc}`.
//!
//! The C++ class is a `DataTypeSyncBridge` whose change processor is a
//! `DataTypeLocalChangeProcessor`. Here the bridge is generic over that
//! processor, and it implements the trait [`DataTypeSyncBridge`] over it. The
//! other parts it calls are small traits: [`ClientTagHasher`] for
//! `ClientTagHash::FromUnhashed()` (which needs SHA-1), and [`UuidGenerator`]
//! for `base::Uuid::GenerateRandomV4()`. The entity types are those of
//! `components-sync-s5`.
//!
//! The inherent methods have the names and the logic of the C++ methods. The
//! trait methods call them. The metadata change list is passed to `Put()`, as
//! in C++. `MergeFullSyncData` and `ApplyIncrementalSyncChanges` take it and
//! do not use it, as in C++. The sequence checks are not ported.

use std::collections::{BTreeMap, VecDeque};

use chromium_base::metrics::Histograms;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof,
};
use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
    OutgoingPasswordSharingInvitationSpecifics, PasswordSharingInvitationData,
    PasswordSharingInvitationData_PasswordGroupData,
    PasswordSharingInvitationData_PasswordGroupElementData,
};
use chromium_proto::components::sync::protocol::sync::CommitResponse_ResponseType;
use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::sharing::password_sender_service::PasswordRecipient;
use components_password_manager_s4::browser::sharing::recipient_info::PublicKey;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_batch::MetadataBatch;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;
use components_sync_s5::data_type_sync_bridge::{CommitAttemptFailedBehavior, DataTypeSyncBridge};
use components_sync_s5::empty_metadata_change_list::EmptyMetadataChangeList;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::engine::commit_and_get_updates_types::{
    FailedCommitResponseData, SyncCommitError,
};

/// `Sync.OutgoingPassordSharingInvitation.CommitError`: the histogram of the
/// error codes of the server. The name has the spelling of the C++ code.
const COMMIT_ERROR_HISTOGRAM: &str = "Sync.OutgoingPassordSharingInvitation.CommitError";

/// `sync_pb::OutgoingPasswordSharingInvitationCommitError::ErrorCode_ARRAYSIZE`:
/// the largest error code is `NOT_FAMILY_MEMBER` (2).
const ERROR_CODE_ARRAYSIZE: i64 = 3;

/// `ClientTagHash::FromUnhashed(OUTGOING_PASSWORD_SHARING_INVITATION, storage_key)`.
/// The hash function is supplied by the caller, because it needs SHA-1.
pub trait ClientTagHasher {
    /// Returns the client tag hash of an outgoing invitation with `storage_key`.
    fn client_tag_hash(&self, storage_key: &str) -> ClientTagHash;
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
pub trait UuidGenerator {
    /// Returns a new random version 4 UUID in lowercase.
    fn generate_random_v4_lowercase(&self) -> String;
}

/// A change of `EntityChangeList`. For a commit-only data type only deletions
/// are expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingInvitationChange {
    /// `EntityChange::storage_key()`.
    pub storage_key: String,
    /// `EntityChange::type() == ACTION_DELETE`.
    pub is_delete: bool,
}

/// `OutgoingInvitationWithEncryptionKey`: what is needed to create the
/// `EntityData` of an outgoing invitation.
#[derive(Clone, Debug)]
struct OutgoingInvitationWithEncryptionKey {
    specifics: OutgoingPasswordSharingInvitationSpecifics,
    recipient_public_key: PublicKey,
}

/// `OutgoingPasswordSharingInvitationSyncBridge`. `P` is the change processor,
/// a `DataTypeLocalChangeProcessor` of `EntityData`.
pub struct OutgoingPasswordSharingInvitationSyncBridge<P> {
    change_processor: P,
    client_tag_hasher: Box<dyn ClientTagHasher>,
    uuid_generator: Box<dyn UuidGenerator>,
    histograms: Histograms,
    // Last sent passwords are cached until they are committed to the server.
    // This is required to keep data in case of retries.
    outgoing_invitations_in_flight: BTreeMap<ClientTagHash, OutgoingInvitationWithEncryptionKey>,
}

/// The storage key of an invitation, which is its GUID.
fn get_storage_key_from_specifics(
    specifics: &OutgoingPasswordSharingInvitationSpecifics,
) -> String {
    specifics.guid().to_string()
}

/// `GetStorageKey()` of an entity: the GUID of its outgoing invitation.
fn get_storage_key_from_entity(entity_data: &EntityData) -> String {
    get_storage_key_from_specifics(entity_data.specifics.outgoing_password_sharing_invitation())
}

/// `base::UTF16ToUTF8()`: invalid surrogates become U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// Wraps an invitation into the entity data that is sent to the server.
fn entity_specifics_for(specifics: OutgoingPasswordSharingInvitationSpecifics) -> EntitySpecifics {
    EntitySpecifics {
        specifics_variant: Some(
            EntitySpecifics_SpecificsVariantOneof::OutgoingPasswordSharingInvitation(specifics),
        ),
        ..EntitySpecifics::default()
    }
}

impl<P> OutgoingPasswordSharingInvitationSyncBridge<P>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData>,
{
    /// `OutgoingPasswordSharingInvitationSyncBridge()`. The data type keeps no
    /// data on disk, so it is ready to sync immediately.
    pub fn new(
        mut change_processor: P,
        client_tag_hasher: Box<dyn ClientTagHasher>,
        uuid_generator: Box<dyn UuidGenerator>,
        histograms: Histograms,
    ) -> Self {
        change_processor.model_ready_to_sync(Box::new(MetadataBatch::default()));
        Self {
            change_processor,
            client_tag_hasher,
            uuid_generator,
            histograms,
            outgoing_invitations_in_flight: BTreeMap::new(),
        }
    }

    /// `CreateMetadataChangeList()`: an empty change list, because the data
    /// type does not persist metadata.
    pub fn create_metadata_change_list(&self) -> Box<dyn MetadataChangeList> {
        Box::new(EmptyMetadataChangeList::new())
    }

    /// `SendPasswordGroup()`. All `passwords` must have the same username and
    /// password.
    ///
    /// # Panics
    ///
    /// Panics if `passwords` is empty or if the passwords do not all have the
    /// same username and password, like the `CHECK`s of the C++ code.
    pub fn send_password_group(
        &mut self,
        passwords: &[PasswordForm],
        recipient: &PasswordRecipient,
    ) {
        let Some(first) = passwords.first() else {
            panic!("CHECK(!passwords.empty()) failed");
        };
        let same_username = passwords
            .iter()
            .filter(|password| password.username_value == first.username_value)
            .count();
        assert_eq!(same_username, passwords.len(), "CHECK_EQ(username) failed");
        let first_password = first.password_value.value();
        let same_password = passwords
            .iter()
            .filter(|password| password.password_value.value() == first_password)
            .count();
        assert_eq!(same_password, passwords.len(), "CHECK_EQ(password) failed");

        if !self.change_processor.is_tracking_metadata() {
            return;
        }

        let specifics =
            self.create_outgoing_password_sharing_invitation_specifics(passwords, recipient);
        let storage_key = get_storage_key_from_specifics(&specifics);
        let client_tag_hash = self.client_tag_hasher.client_tag_hash(&storage_key);

        // `emplace()` keeps an entry that is already in flight.
        self.outgoing_invitations_in_flight
            .entry(client_tag_hash.clone())
            .or_insert(OutgoingInvitationWithEncryptionKey {
                specifics,
                recipient_public_key: recipient.public_key.clone(),
            });
        let invitation = self.outgoing_invitations_in_flight.get(&client_tag_hash);
        if let Some(invitation) = invitation {
            let entity_data = self.convert_to_entity_data(invitation);
            let mut metadata_change_list = self.create_metadata_change_list();
            self.change_processor.put(
                &storage_key,
                Box::new(entity_data),
                &mut *metadata_change_list,
            );
        }
    }

    /// `MergeFullSyncData()`. The data type is commit-only, so the server data
    /// must be empty.
    ///
    /// # Panics
    ///
    /// Panics if `entity_data` is not empty, like the `CHECK` of the C++ code.
    pub fn merge_full_sync_data(&mut self, entity_data: &[EntityData]) -> Option<ModelError> {
        assert!(entity_data.is_empty(), "CHECK(entity_data.empty()) failed");
        None
    }

    /// `ApplyIncrementalSyncChanges()`. Only deletions are expected: a
    /// successful commit removes the invitation from the cache.
    ///
    /// # Panics
    ///
    /// Panics if a change is not a deletion, like the `CHECK_EQ` of the C++ code.
    pub fn apply_incremental_sync_changes(
        &mut self,
        entity_changes: &[OutgoingInvitationChange],
    ) -> Option<ModelError> {
        for change in entity_changes {
            assert!(change.is_delete, "CHECK_EQ(ACTION_DELETE) failed");
            let client_tag_hash = self.client_tag_hasher.client_tag_hash(&change.storage_key);
            self.outgoing_invitations_in_flight.remove(&client_tag_hash);
        }
        None
    }

    /// `GetDataForCommit()`: the invitations in flight among `storage_keys`.
    pub fn get_data_for_commit(&self, storage_keys: &[String]) -> Vec<(String, EntityData)> {
        let mut batch = Vec::new();
        for storage_key in storage_keys {
            let client_tag_hash = self.client_tag_hasher.client_tag_hash(storage_key);
            if let Some(invitation) = self.outgoing_invitations_in_flight.get(&client_tag_hash) {
                batch.push((storage_key.clone(), self.convert_to_entity_data(invitation)));
            }
        }
        batch
    }

    /// `GetAllDataForDebugging()`: all invitations in flight.
    pub fn get_all_data_for_debugging(&self) -> Vec<(String, EntityData)> {
        self.outgoing_invitations_in_flight
            .values()
            .map(|invitation| {
                (
                    get_storage_key_from_specifics(&invitation.specifics),
                    self.convert_to_entity_data(invitation),
                )
            })
            .collect()
    }

    /// `GetClientTag()`: the same as the storage key.
    pub fn get_client_tag(&self, entity_data: &EntityData) -> String {
        self.get_storage_key(entity_data)
    }

    /// `GetStorageKey()`.
    pub fn get_storage_key(&self, entity_data: &EntityData) -> String {
        get_storage_key_from_entity(entity_data)
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics()`: clears all fields, to
    /// avoid the memory and I/O cost of a copy of the data.
    pub fn trim_all_supported_fields_from_remote_specifics(
        &self,
        _entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        EntitySpecifics::default()
    }

    /// `IsEntityDataValid()`. The data type is commit-only, so this is never
    /// called.
    ///
    /// # Panics
    ///
    /// Always panics, like `NOTREACHED()` of the C++ code.
    pub fn is_entity_data_valid(&self, _entity_data: &EntityData) -> bool {
        unreachable!("IsEntityDataValid() is not called for a commit-only data type");
    }

    /// `SupportsGetClientTag()`.
    pub fn supports_get_client_tag(&self) -> bool {
        true
    }

    /// `SupportsGetStorageKey()`.
    pub fn supports_get_storage_key(&self) -> bool {
        true
    }

    /// `ApplyDisableSyncChanges()`: drops all invitations in flight.
    pub fn apply_disable_sync_changes(&mut self) {
        self.outgoing_invitations_in_flight.clear();
    }

    /// `OnCommitAttemptErrors()`. Invalid messages are not retried: they are
    /// removed, and their error code is recorded.
    pub fn on_commit_attempt_errors(&mut self, error_response_list: &[FailedCommitResponseData]) {
        for error_response in error_response_list {
            if error_response.response_type != CommitResponse_ResponseType::INVALID_MESSAGE {
                continue;
            }
            let specific_error = &error_response.datatype_specific_error;
            if specific_error.has_outgoing_password_sharing_invitation_error() {
                let error_code = specific_error
                    .outgoing_password_sharing_invitation_error()
                    .error_code();
                // `UmaHistogramExactLinear` counts a code at or above
                // `ErrorCode_ARRAYSIZE` in the overflow bucket, which is reported
                // at that size.
                self.histograms.record(
                    COMMIT_ERROR_HISTOGRAM,
                    i64::from(error_code.0).min(ERROR_CODE_ARRAYSIZE),
                );
            }
            self.change_processor
                .untrack_entity_for_client_tag_hash(&error_response.client_tag_hash);
            self.outgoing_invitations_in_flight
                .remove(&error_response.client_tag_hash);
        }
    }

    /// `OnCommitAttemptFailed()`. Network and auth errors may be temporary, so
    /// the commit is retried. Server errors are not.
    pub fn on_commit_attempt_failed(
        &self,
        commit_error: SyncCommitError,
    ) -> CommitAttemptFailedBehavior {
        match commit_error {
            SyncCommitError::NetworkError | SyncCommitError::AuthError => {
                CommitAttemptFailedBehavior::ShouldRetryOnNextCycle
            }
            SyncCommitError::ServerError | SyncCommitError::BadServerResponse => {
                CommitAttemptFailedBehavior::DontRetryOnNextCycle
            }
        }
    }

    /// `GetClientTagHashFromStorageKeyForTest()`.
    pub fn get_client_tag_hash_from_storage_key_for_test(
        &self,
        storage_key: &str,
    ) -> ClientTagHash {
        self.client_tag_hasher.client_tag_hash(storage_key)
    }

    /// `CreateOutgoingPasswordSharingInvitationSpecifics()`.
    ///
    /// # Panics
    ///
    /// Panics if `passwords` is empty, like the `CHECK` of the C++ code.
    fn create_outgoing_password_sharing_invitation_specifics(
        &self,
        passwords: &[PasswordForm],
        recipient: &PasswordRecipient,
    ) -> OutgoingPasswordSharingInvitationSpecifics {
        let Some(first) = passwords.first() else {
            panic!("CHECK(!passwords.empty()) failed");
        };
        let mut password_group_data = PasswordSharingInvitationData_PasswordGroupData {
            username_value: Some(utf16_to_utf8(&first.username_value)),
            password_value: Some(utf16_to_utf8(&first.password_value.value())),
            element_data: Vec::new(),
            ..Default::default()
        };

        for password in passwords {
            password_group_data.element_data.push(
                PasswordSharingInvitationData_PasswordGroupElementData {
                    scheme: Some(password.scheme as i32),
                    signon_realm: Some(password.signon_realm.clone()),
                    origin: Some(if password.url.is_valid() {
                        String::from_utf8_lossy(password.url.spec()).into_owned()
                    } else {
                        String::new()
                    }),
                    username_element: Some(utf16_to_utf8(&password.username_element)),
                    password_element: Some(utf16_to_utf8(&password.password_element)),
                    display_name: Some(utf16_to_utf8(&password.display_name)),
                    avatar_url: Some(if password.icon_url.is_valid() {
                        String::from_utf8_lossy(password.icon_url.spec()).into_owned()
                    } else {
                        String::new()
                    }),
                    ..Default::default()
                },
            );
        }

        OutgoingPasswordSharingInvitationSpecifics {
            guid: Some(self.uuid_generator.generate_random_v4_lowercase()),
            recipient_user_id: Some(recipient.user_id.clone()),
            client_only_unencrypted_data: Some(PasswordSharingInvitationData {
                password_group_data: Some(password_group_data),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// `ConvertToEntityData()`.
    fn convert_to_entity_data(
        &self,
        invitation_with_encryption_key: &OutgoingInvitationWithEncryptionKey,
    ) -> EntityData {
        let specifics = &invitation_with_encryption_key.specifics;
        let storage_key = get_storage_key_from_specifics(specifics);
        EntityData {
            name: specifics.guid().to_string(),
            client_tag_hash: self.client_tag_hasher.client_tag_hash(&storage_key),
            specifics: entity_specifics_for(specifics.clone()),
            recipient_public_key: invitation_with_encryption_key
                .recipient_public_key
                .to_proto(),
            ..EntityData::default()
        }
    }
}

impl<P> Drop for OutgoingPasswordSharingInvitationSyncBridge<P> {
    /// The C++ destructor only checks the sequence, which is not ported.
    fn drop(&mut self) {}
}

/// A `DataBatch` over the entries that the bridge has collected.
struct VecDataBatch {
    entries: VecDeque<(String, EntityData)>,
}

impl VecDataBatch {
    fn new(entries: Vec<(String, EntityData)>) -> Self {
        Self {
            entries: entries.into(),
        }
    }
}

impl DataBatch for VecDataBatch {
    type Entity = EntityData;

    fn has_next(&self) -> bool {
        !self.entries.is_empty()
    }

    /// # Panics
    ///
    /// Panics if the batch is empty. The caller must check `has_next()` first.
    fn next(&mut self) -> (String, Box<EntityData>) {
        match self.entries.pop_front() {
            Some((storage_key, entity_data)) => (storage_key, Box::new(entity_data)),
            None => panic!("DataBatch::next() called on an empty batch"),
        }
    }
}

/// The `DataTypeSyncBridge` of the outgoing invitations. Each method calls the
/// inherent method of the same logic. The trait methods take the entity types
/// of the trait: the entity changes are [`OutgoingInvitationChange`], and the
/// commit errors are those of `components-sync-s7`.
impl<P> DataTypeSyncBridge for OutgoingPasswordSharingInvitationSyncBridge<P>
where
    P: DataTypeLocalChangeProcessor<EntityData = EntityData>,
{
    type EntityChange = OutgoingInvitationChange;
    type CommitError = SyncCommitError;
    type FailedCommitResponse = FailedCommitResponseData;
    type ChangeProcessor = P;

    fn create_metadata_change_list(&self) -> Box<dyn MetadataChangeList> {
        Self::create_metadata_change_list(self)
    }

    /// The entity changes must be empty, as in C++. The metadata change list is
    /// not used, as in C++.
    fn merge_full_sync_data(
        &mut self,
        _metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<OutgoingInvitationChange>,
    ) -> Option<ModelError> {
        assert!(entity_data.is_empty(), "CHECK(entity_data.empty()) failed");
        Self::merge_full_sync_data(self, &[])
    }

    /// The metadata change list is not used, as in C++.
    fn apply_incremental_sync_changes(
        &mut self,
        _metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<OutgoingInvitationChange>,
    ) -> Option<ModelError> {
        Self::apply_incremental_sync_changes(self, &entity_changes)
    }

    fn get_data_for_commit(
        &mut self,
        storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>> {
        Box::new(VecDataBatch::new(Self::get_data_for_commit(
            self,
            &storage_keys,
        )))
    }

    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
        Box::new(VecDataBatch::new(Self::get_all_data_for_debugging(self)))
    }

    fn get_client_tag(&self, entity_data: &EntityData) -> String {
        Self::get_client_tag(self, entity_data)
    }

    fn get_storage_key(&self, entity_data: &EntityData) -> String {
        Self::get_storage_key(self, entity_data)
    }

    fn supports_get_client_tag(&self) -> bool {
        Self::supports_get_client_tag(self)
    }

    fn supports_get_storage_key(&self) -> bool {
        Self::supports_get_storage_key(self)
    }

    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics {
        Self::trim_all_supported_fields_from_remote_specifics(self, entity_specifics)
    }

    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool {
        Self::is_entity_data_valid(self, entity_data)
    }

    /// The metadata change list is not used, as in C++.
    fn apply_disable_sync_changes(
        &mut self,
        _delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        Self::apply_disable_sync_changes(self)
    }

    fn on_commit_attempt_errors(&mut self, error_response_list: &[FailedCommitResponseData]) {
        Self::on_commit_attempt_errors(self, error_response_list)
    }

    fn on_commit_attempt_failed(
        &mut self,
        commit_error: SyncCommitError,
    ) -> CommitAttemptFailedBehavior {
        Self::on_commit_attempt_failed(self, commit_error)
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
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    use chromium_base::time::Time;
    use chromium_base::value::List;
    use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
    use components_sync_s1::base::deletion_origin::DeletionOrigin;
    use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s5::data_type_sync_bridge::model_starting;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::{
        OutgoingPasswordSharingInvitationCommitError,
        OutgoingPasswordSharingInvitationCommitError_ErrorCode,
    };
    use chromium_proto::components::sync::protocol::sync::{
        CommitResponse_EntryResponse_DatatypeSpecificError,
        CommitResponse_EntryResponse_DatatypeSpecificError_DatatypeErrorOneof,
    };
    use components_password_manager_s1::browser::password_string::PasswordString;
    use components_password_manager_s4::browser::password_form::Scheme;
    use components_sync_base_2::DataType;
    use crypto_obsolete_s1::primitives::ObsoletePrimitives;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s1::reference::{digest, Alg};

    /// The real SHA-1, for the client tag hashes.
    struct ReferencePrimitives;

    struct ReferenceSha1 {
        data: Vec<u8>,
    }

    impl HashState for ReferenceSha1 {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }
        fn finish(&mut self) -> Vec<u8> {
            digest(Alg::Sha1, &self.data)
        }
        fn digest_size(&self) -> usize {
            20
        }
        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 {
                data: self.data.clone(),
            })
        }
    }

    impl ObsoletePrimitives for ReferencePrimitives {
        fn sha1_start(&self) -> Box<dyn HashState> {
            Box::new(ReferenceSha1 { data: Vec::new() })
        }
        fn md5_start(&self) -> Box<dyn HashState> {
            panic!("MD5 is not used by these tests")
        }
        fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
            panic!("HMAC is not used by these tests")
        }
    }

    const RECIPIENT_USER_ID: &str = "recipient_user_id";
    const PASSWORD_VALUE: &str = "password";
    const SIGNON_REALM: &str = "http://abc.com/";
    const PSL_MATCH_SIGNON_REALM: &str = "http://n.abc.com/";
    const ORIGIN: &str = "http://abc.com/";
    const USERNAME_ELEMENT: &str = "username_element";
    const USERNAME_VALUE: &str = "username";
    const PASSWORD_ELEMENT: &str = "password_element";
    const PASSWORD_DISPLAY_NAME: &str = "password_display_name";
    const PASSWORD_AVATAR_URL: &str = "http://avatar.url/";

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn make_password_form() -> PasswordForm {
        PasswordForm {
            password_value: PasswordString::new(utf16(PASSWORD_VALUE)),
            signon_realm: SIGNON_REALM.to_string(),
            url: url_parse_s1::gurl(ORIGIN),
            username_element: utf16(USERNAME_ELEMENT),
            username_value: utf16(USERNAME_VALUE),
            password_element: utf16(PASSWORD_ELEMENT),
            display_name: utf16(PASSWORD_DISPLAY_NAME),
            icon_url: url_parse_s1::gurl(PASSWORD_AVATAR_URL),
            ..PasswordForm::default()
        }
    }

    fn make_recipient() -> PasswordRecipient {
        PasswordRecipient {
            user_id: RECIPIENT_USER_ID.to_string(),
            ..PasswordRecipient::default()
        }
    }

    fn entity_data_from_specifics(
        specifics: OutgoingPasswordSharingInvitationSpecifics,
    ) -> EntityData {
        EntityData {
            name: "test".to_string(),
            specifics: entity_specifics_for(specifics),
            ..EntityData::default()
        }
    }

    /// The controller delegate of the fake processor. The bridge never asks for
    /// it, so its methods are not called.
    struct StubControllerDelegate;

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

    /// The fake processor records the calls of the bridge.
    #[derive(Default)]
    struct FakeProcessorState {
        tracking: Cell<bool>,
        ready_calls: Cell<u32>,
        starting_calls: Cell<u32>,
        puts: RefCell<Vec<(String, EntityData)>>,
        untracked: RefCell<Vec<ClientTagHash>>,
    }

    /// The processor of the tests. The bridge owns one clone, the test keeps
    /// the other, and both share the state.
    #[derive(Clone)]
    struct FakeProcessor(Rc<FakeProcessorState>);

    impl DataTypeLocalChangeProcessor for FakeProcessor {
        type EntityData = EntityData;
        type Bridge = RefCell<OutgoingPasswordSharingInvitationSyncBridge<FakeProcessor>>;
        type ControllerDelegate = StubControllerDelegate;

        fn put(
            &mut self,
            storage_key: &str,
            entity_data: Box<EntityData>,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            self.0
                .puts
                .borrow_mut()
                .push((storage_key.to_string(), *entity_data));
        }

        fn delete(
            &mut self,
            _storage_key: &str,
            _origin: &DeletionOrigin,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            unreachable!("the bridge does not delete entities")
        }

        fn update_storage_key(
            &mut self,
            _entity_data: &EntityData,
            _storage_key: &str,
            _metadata_change_list: &mut dyn MetadataChangeList,
        ) {
            unreachable!("the bridge does not update storage keys")
        }

        fn untrack_entity_for_storage_key(&mut self, _storage_key: &str) {
            unreachable!("the bridge untracks by client tag hash")
        }

        fn untrack_entity_for_client_tag_hash(&mut self, client_tag_hash: &ClientTagHash) {
            self.0.untracked.borrow_mut().push(client_tag_hash.clone());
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

        fn on_model_starting(&mut self, _bridge: Weak<Self::Bridge>) {
            self.0.starting_calls.set(self.0.starting_calls.get() + 1);
        }

        fn model_ready_to_sync(&mut self, _batch: Box<MetadataBatch>) {
            self.0.ready_calls.set(self.0.ready_calls.get() + 1);
        }

        fn is_tracking_metadata(&self) -> bool {
            self.0.tracking.get()
        }

        fn tracked_gaia_id(&self) -> GaiaId {
            GaiaId::default()
        }

        fn tracked_cache_guid(&self) -> String {
            String::new()
        }

        fn report_error(&mut self, _error: &ModelError) {}

        fn get_error(&self) -> Option<ModelError> {
            None
        }

        fn get_controller_delegate(&mut self) -> Weak<StubControllerDelegate> {
            Weak::new()
        }

        fn get_possibly_trimmed_remote_specifics(&self, _storage_key: &str) -> &EntitySpecifics {
            unreachable!("the bridge does not read remote specifics")
        }

        fn unique_position_after(
            &self,
            _storage_key_before: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            unreachable!("the bridge does not use unique positions")
        }

        fn unique_position_before(
            &self,
            _storage_key_after: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            unreachable!("the bridge does not use unique positions")
        }

        fn unique_position_between(
            &self,
            _storage_key_before: &str,
            _storage_key_after: &str,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            unreachable!("the bridge does not use unique positions")
        }

        fn unique_position_for_initial_entity(
            &self,
            _target_client_tag_hash: &ClientTagHash,
        ) -> UniquePosition {
            unreachable!("the bridge does not use unique positions")
        }

        fn get_unique_position_for_storage_key(&self, _storage_key: &str) -> UniquePosition {
            unreachable!("the bridge does not use unique positions")
        }

        fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
            Rc::downgrade(this)
        }
    }

    /// `ClientTagHash::FromUnhashed(OUTGOING_PASSWORD_SHARING_INVITATION, storage_key)`,
    /// with the real SHA-1.
    struct KeyHasher;

    impl ClientTagHasher for KeyHasher {
        fn client_tag_hash(&self, storage_key: &str) -> ClientTagHash {
            ClientTagHash::from_unhashed(
                &ReferencePrimitives,
                DataType::OutgoingPasswordSharingInvitation,
                storage_key.as_bytes(),
            )
        }
    }

    /// Makes distinct GUIDs: `guid-1`, `guid-2`, and so on.
    #[derive(Default)]
    struct CountingUuids(Cell<u32>);

    impl UuidGenerator for CountingUuids {
        fn generate_random_v4_lowercase(&self) -> String {
            self.0.set(self.0.get() + 1);
            format!("guid-{}", self.0.get())
        }
    }

    struct Fixture {
        processor: FakeProcessor,
        histograms: Histograms,
        bridge: OutgoingPasswordSharingInvitationSyncBridge<FakeProcessor>,
    }

    impl Fixture {
        /// Creates the bridge. The processor is tracking the metadata unless the
        /// test says otherwise.
        fn new() -> Self {
            let processor = FakeProcessor(Rc::new(FakeProcessorState::default()));
            processor.0.tracking.set(true);
            let histograms = Histograms::default();
            let bridge = OutgoingPasswordSharingInvitationSyncBridge::new(
                processor.clone(),
                Box::new(KeyHasher),
                Box::new(CountingUuids::default()),
                histograms.clone(),
            );
            Self {
                processor,
                histograms,
                bridge,
            }
        }

        /// Takes the last `Put()` of the processor.
        fn last_put(&self) -> (String, EntityData) {
            self.processor.0.puts.borrow_mut().pop().expect("a put")
        }

        /// The data of the bridge for `storage_key`, if there is one.
        fn data_from_bridge(&self, storage_key: &str) -> Option<EntityData> {
            let mut batch = self.bridge.get_data_for_commit(&[storage_key.to_string()]);
            if batch.len() != 1 {
                return None;
            }
            let (key, data) = batch.remove(0);
            assert_eq!(key, storage_key);
            Some(data)
        }
    }

    #[test]
    fn model_ready_to_sync_is_called_by_the_constructor() {
        let fixture = Fixture::new();
        assert_eq!(fixture.processor.0.ready_calls.get(), 1);
        assert_eq!(fixture.histograms.total(COMMIT_ERROR_HISTOGRAM), 0);
    }

    #[test]
    fn should_return_client_tag() {
        let fixture = Fixture::new();
        assert!(fixture.bridge.supports_get_client_tag());
        let specifics = OutgoingPasswordSharingInvitationSpecifics {
            guid: Some("guid-x".to_string()),
            ..Default::default()
        };
        assert!(!fixture
            .bridge
            .get_client_tag(&entity_data_from_specifics(specifics))
            .is_empty());
    }

    #[test]
    fn should_send_entity_for_commit() {
        let mut fixture = Fixture::new();
        fixture
            .bridge
            .send_password_group(&[make_password_form()], &make_recipient());

        let (storage_key, entity_data) = fixture.last_put();
        let invitation = entity_data.specifics.outgoing_password_sharing_invitation();
        assert_eq!(invitation.guid(), storage_key);
        assert_eq!(invitation.recipient_user_id(), RECIPIENT_USER_ID);

        let group = invitation
            .client_only_unencrypted_data
            .as_ref()
            .and_then(|data| data.password_group_data.as_ref())
            .expect("password group data");
        assert_eq!(group.username_value.as_deref(), Some(USERNAME_VALUE));
        assert_eq!(group.password_value.as_deref(), Some(PASSWORD_VALUE));

        let element = &group.element_data[0];
        assert_eq!(element.scheme, Some(Scheme::Html as i32));
        assert_eq!(element.signon_realm.as_deref(), Some(SIGNON_REALM));
        assert_eq!(element.origin.as_deref(), Some(ORIGIN));
        assert_eq!(element.username_element.as_deref(), Some(USERNAME_ELEMENT));
        assert_eq!(element.password_element.as_deref(), Some(PASSWORD_ELEMENT));
        assert_eq!(element.display_name.as_deref(), Some(PASSWORD_DISPLAY_NAME));
        assert_eq!(element.avatar_url.as_deref(), Some(PASSWORD_AVATAR_URL));
    }

    #[test]
    fn should_return_in_flight_data_for_retry() {
        let mut fixture = Fixture::new();
        fixture
            .bridge
            .send_password_group(&[make_password_form()], &make_recipient());
        let (storage_key, _) = fixture.last_put();
        assert!(!storage_key.is_empty());

        let data = fixture
            .data_from_bridge(&storage_key)
            .expect("the invitation is in flight");
        let invitation = data.specifics.outgoing_password_sharing_invitation();
        assert_eq!(invitation.guid(), storage_key);
        assert_eq!(invitation.recipient_user_id(), RECIPIENT_USER_ID);

        let group = invitation
            .client_only_unencrypted_data
            .as_ref()
            .and_then(|data| data.password_group_data.as_ref())
            .expect("password group data");
        assert_eq!(group.username_value.as_deref(), Some(USERNAME_VALUE));
        assert_eq!(group.password_value.as_deref(), Some(PASSWORD_VALUE));
        let element = &group.element_data[0];
        assert_eq!(element.scheme, Some(Scheme::Html as i32));
        assert_eq!(element.signon_realm.as_deref(), Some(SIGNON_REALM));
        assert_eq!(element.origin.as_deref(), Some(ORIGIN));
        assert_eq!(element.username_element.as_deref(), Some(USERNAME_ELEMENT));
        assert_eq!(element.password_element.as_deref(), Some(PASSWORD_ELEMENT));
        assert_eq!(element.display_name.as_deref(), Some(PASSWORD_DISPLAY_NAME));
        assert_eq!(element.avatar_url.as_deref(), Some(PASSWORD_AVATAR_URL));
    }

    #[test]
    fn should_send_entity_for_commit_for_password_group() {
        let mut fixture = Fixture::new();
        let form = make_password_form();
        let mut psl_match_form = form.clone();
        psl_match_form.signon_realm = PSL_MATCH_SIGNON_REALM.to_string();

        fixture
            .bridge
            .send_password_group(&[form, psl_match_form], &make_recipient());

        let (storage_key, entity_data) = fixture.last_put();
        let invitation = entity_data.specifics.outgoing_password_sharing_invitation();
        assert_eq!(invitation.guid(), storage_key);
        assert_eq!(invitation.recipient_user_id(), RECIPIENT_USER_ID);

        let group = invitation
            .client_only_unencrypted_data
            .as_ref()
            .and_then(|data| data.password_group_data.as_ref())
            .expect("password group data");
        assert_eq!(group.username_value.as_deref(), Some(USERNAME_VALUE));
        assert_eq!(group.password_value.as_deref(), Some(PASSWORD_VALUE));

        let mut realms: Vec<&str> = group
            .element_data
            .iter()
            .filter_map(|element| element.signon_realm.as_deref())
            .collect();
        realms.sort_unstable();
        let mut expected = vec![SIGNON_REALM, PSL_MATCH_SIGNON_REALM];
        expected.sort_unstable();
        assert_eq!(realms, expected);
    }

    #[test]
    fn should_clear_committed_in_flight_invitations() {
        let mut fixture = Fixture::new();
        fixture
            .bridge
            .send_password_group(&[make_password_form()], &make_recipient());
        let (storage_key, _) = fixture.last_put();
        assert!(fixture.data_from_bridge(&storage_key).is_some());

        // Simulate a successful commit request.
        fixture
            .bridge
            .apply_incremental_sync_changes(&[OutgoingInvitationChange {
                storage_key: storage_key.clone(),
                is_delete: true,
            }]);

        assert!(fixture.data_from_bridge(&storage_key).is_none());
    }

    #[test]
    fn should_clear_in_flight_invitations_when_sync_disabled() {
        let mut fixture = Fixture::new();
        fixture
            .bridge
            .send_password_group(&[make_password_form()], &make_recipient());
        let (storage_key, _) = fixture.last_put();
        assert!(fixture.data_from_bridge(&storage_key).is_some());

        // Simulate that the data type is disabled.
        fixture.bridge.apply_disable_sync_changes();

        assert!(fixture.data_from_bridge(&storage_key).is_none());
    }

    #[test]
    fn should_drop_data_on_permanent_error() {
        let mut fixture = Fixture::new();
        fixture
            .bridge
            .send_password_group(&[make_password_form()], &make_recipient());
        let (storage_key, _) = fixture.last_put();
        assert!(fixture.data_from_bridge(&storage_key).is_some());

        // Simulate an invalid message error from the server.
        let client_tag_hash = fixture
            .bridge
            .get_client_tag_hash_from_storage_key_for_test(&storage_key);
        let error_response = FailedCommitResponseData {
            client_tag_hash: client_tag_hash.clone(),
            response_type: CommitResponse_ResponseType::INVALID_MESSAGE,
            datatype_specific_error: CommitResponse_EntryResponse_DatatypeSpecificError::default(),
        };
        fixture.bridge.on_commit_attempt_errors(&[error_response]);

        assert_eq!(
            *fixture.processor.0.untracked.borrow(),
            vec![client_tag_hash]
        );
        assert!(fixture.data_from_bridge(&storage_key).is_none());
    }

    #[test]
    fn commit_error_code_above_array_size_is_recorded_at_array_size() {
        let mut fixture = Fixture::new();
        // A code that the proto does not name: 7 is above `ErrorCode_ARRAYSIZE`.
        let error_response = FailedCommitResponseData {
            client_tag_hash: ClientTagHash::from_hashed(b"unknown".to_vec()),
            response_type: CommitResponse_ResponseType::INVALID_MESSAGE,
            datatype_specific_error: CommitResponse_EntryResponse_DatatypeSpecificError {
                datatype_error: Some(
                    CommitResponse_EntryResponse_DatatypeSpecificError_DatatypeErrorOneof::OutgoingPasswordSharingInvitationError(
                        OutgoingPasswordSharingInvitationCommitError {
                            error_code: Some(OutgoingPasswordSharingInvitationCommitError_ErrorCode(7)),
                            ..Default::default()
                        },
                    ),
                ),
                ..Default::default()
            },
        };
        fixture.bridge.on_commit_attempt_errors(&[error_response]);

        assert_eq!(fixture.histograms.count(COMMIT_ERROR_HISTOGRAM, 3), 1);
        assert_eq!(fixture.histograms.total(COMMIT_ERROR_HISTOGRAM), 1);
    }

    /// Goes through the `DataTypeSyncBridge` trait. The model starts the bridge,
    /// the bridge sends an invitation with `Put()`, the commit reads it through
    /// the trait's batch, a retry-able failure is reported as such, and a
    /// successful commit and a disable remove the data.
    #[test]
    fn bridge_works_through_data_type_sync_bridge_trait() {
        let processor = FakeProcessor(Rc::new(FakeProcessorState::default()));
        processor.0.tracking.set(true);
        let bridge = Rc::new(RefCell::new(
            OutgoingPasswordSharingInvitationSyncBridge::new(
                processor.clone(),
                Box::new(KeyHasher),
                Box::new(CountingUuids::default()),
                Histograms::default(),
            ),
        ));

        model_starting(&bridge);
        assert_eq!(processor.0.starting_calls.get(), 1);
        assert_eq!(processor.0.ready_calls.get(), 1);

        bridge
            .borrow_mut()
            .send_password_group(&[make_password_form()], &make_recipient());
        let (storage_key, put_data) = processor.0.puts.borrow_mut().pop().expect("a put");
        assert_eq!(
            put_data
                .specifics
                .outgoing_password_sharing_invitation()
                .guid(),
            storage_key
        );

        let mut bridge_ref = bridge.borrow_mut();
        assert!(DataTypeSyncBridge::supports_get_client_tag(&*bridge_ref));
        assert!(DataTypeSyncBridge::supports_get_storage_key(&*bridge_ref));

        // The data for the commit is read through the batch of the trait.
        let mut batch =
            DataTypeSyncBridge::get_data_for_commit(&mut *bridge_ref, vec![storage_key.clone()]);
        assert!(batch.has_next());
        let (key, data) = batch.next();
        assert_eq!(key, storage_key);
        assert_eq!(
            data.specifics.outgoing_password_sharing_invitation().guid(),
            storage_key
        );
        assert!(!batch.has_next());

        assert_eq!(
            DataTypeSyncBridge::on_commit_attempt_failed(
                &mut *bridge_ref,
                SyncCommitError::NetworkError
            ),
            CommitAttemptFailedBehavior::ShouldRetryOnNextCycle
        );
        assert_eq!(
            DataTypeSyncBridge::on_commit_attempt_failed(
                &mut *bridge_ref,
                SyncCommitError::ServerError
            ),
            CommitAttemptFailedBehavior::DontRetryOnNextCycle
        );

        // A successful commit removes the invitation from the cache.
        let error = DataTypeSyncBridge::apply_incremental_sync_changes(
            &mut *bridge_ref,
            Box::new(EmptyMetadataChangeList::new()),
            vec![OutgoingInvitationChange {
                storage_key: storage_key.clone(),
                is_delete: true,
            }],
        );
        assert!(error.is_none());
        let batch = DataTypeSyncBridge::get_all_data_for_debugging(&mut *bridge_ref);
        assert!(!batch.has_next());

        // Sync disabled drops what is in flight.
        drop(bridge_ref);
        bridge
            .borrow_mut()
            .send_password_group(&[make_password_form()], &make_recipient());
        let (second_key, _) = processor.0.puts.borrow_mut().pop().expect("a put");
        let mut bridge_ref = bridge.borrow_mut();
        let batch = DataTypeSyncBridge::get_data_for_commit(&mut *bridge_ref, vec![second_key]);
        assert!(batch.has_next());
        DataTypeSyncBridge::apply_disable_sync_changes(
            &mut *bridge_ref,
            Box::new(EmptyMetadataChangeList::new()),
        );
        let batch = DataTypeSyncBridge::get_all_data_for_debugging(&mut *bridge_ref);
        assert!(!batch.has_next());
    }
}
