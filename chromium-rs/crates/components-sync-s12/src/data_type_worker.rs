// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_worker.h` and `.cc`.
//!
//! The worker lives on the sync sequence. It is shared as
//! `Rc<RefCell<DataTypeWorker>>`, so that the callbacks that a commit
//! contribution carries can reach it through a `Weak`, as the C++ uses a
//! `WeakPtr`. The borrow of the worker must end before a contribution is
//! processed, or the callback panics.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::data_type_progress_marker::{
    DataTypeContext, DataTypeProgressMarker, GarbageCollectionDirective, GetUpdateTriggers,
};
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_InitialSyncState, DataTypeState_Invalidation,
};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use chromium_proto::components::sync::protocol::entity_specifics::{
    EntitySpecifics, EntitySpecifics_SpecificsVariantOneof as Variant,
};
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordSpecifics, PasswordSpecificsData,
};
use chromium_proto::components::sync::protocol::sync_entity::SyncEntity;
use chromium_proto::wire::Message;
use components_sync_base_2::data_type::{
    always_encrypted_user_types, apply_updates_immediately_types, commit_only_types,
    data_type_to_histogram_suffix, get_data_type_from_specifics,
    get_data_type_from_specifics_field_number, shared_types,
};
use components_sync_base_2::DataType;
use components_sync_s1::base::client_tag_hash::ClientTagHash;
use components_sync_s1::base::data_type_histogram::{
    sync_record_data_type_update_drop_reason, UpdateDropReason,
};
use components_sync_s1::base::passphrase_enums::{is_explicit_passphrase, PassphraseType};
use components_sync_s1::base::sync_invalidation::{less_than_by_version, SyncInvalidation};
use components_sync_s1::base::time::proto_time_to_time;
use components_sync_s1::engine::cancelation_signal::{
    CancelationSignal, CancelationSignalObserver,
};
use components_sync_s10::engine::commit_contribution_impl::CommitContributionImpl;
use components_sync_s10::engine::commit_queue::CommitQueue;
use components_sync_s2::engine::update_handler::{NudgedUpdateResult, UpdateHandler};
use components_sync_s2::protocol::data_type_state_helper::{
    is_initial_sync_at_least_partially_done, is_initial_sync_done,
};
use components_sync_s3::base::sync_invalidation_adapter::SyncInvalidationAdapter;
use components_sync_s3::engine::commit_contributor::CommitContributor;
use components_sync_s3::engine::cryptographer::Cryptographer;
use components_sync_s3::engine::cycle::entity_change_metric_recording::{
    record_entity_change_metrics, DataTypeEntityChange,
};
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s4::engine::cycle::status_controller::StatusController;
use components_sync_s5::entity_data::EntityData;
use components_sync_s7::engine::bookmark_update_preprocessing::{
    adapt_guid_for_bookmark, adapt_title_for_bookmark, adapt_type_for_bookmark,
    adapt_unique_position_for_bookmark,
};
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestDataList, CommitResponseDataList, FailedCommitResponseDataList, SyncCommitError,
    UpdateResponseData, UpdateResponseDataList, UNCOMMITTED_VERSION,
};
use components_sync_s7::engine::data_type_processor::DataTypeProcessor;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;

/// `kPasswordNotesStateHistogramName`.
const PASSWORD_NOTES_STATE_HISTOGRAM_NAME: &str = "Sync.PasswordNotesStateInUpdate2";

/// `kMinGuResponsesToIgnoreKey`.
const MIN_GU_RESPONSES_TO_IGNORE_KEY: i32 = 3;

/// `PasswordNotesStateForUMA`. The values are persisted to logs. Entries should
/// not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum PasswordNotesStateForUMA {
    /// No password note is set in the proto or the backup.
    Unset = 0,
    /// Password note is set in the password specifics data.
    SetInSpecificsData = 1,
    // 2 is deprecated: split into 5 and 6.
    /// Similar to the backup cases, but the backup is corrupted.
    SetOnlyInBackupButCorrupted = 3,
    /// The backup was encrypted with a different key than `encrypted`, or had
    /// an empty key name, so the backup was ignored.
    SetOnlyInBackupWithDifferentKey = 4,
    /// Set only in the backup, and decrypts to an empty Notes message.
    SetOnlyInBackupEmpty = 5,
    /// Set only in the backup, and decrypts to at least one non-empty note.
    SetOnlyInBackupNonEmpty = 6,
}

impl PasswordNotesStateForUMA {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SetOnlyInBackupNonEmpty;
}

/// `CrossUserSharingDecryptionResult`. Not persisted to logs, and not recorded
/// by this file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum CrossUserSharingDecryptionResult {
    Success = 0,
    InvitationMissingFields = 1,
    FailedToDecryptInvitation = 2,
    FailedToParseDecryptedInvitation = 3,
}

/// `PendingInvalidationStatus`. The values are persisted to logs. Entries
/// should not be renumbered and numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum PendingInvalidationStatus {
    Acknowledged = 0,
    Lost = 1,
    InvalidationsOverflow = 2,
    // The C++ enum has no entry with the value 3.
    SameKnownVersion = 4,
    SameUnknownVersion = 5,
    DataTypeNotConnected = 6,
}

impl PendingInvalidationStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DataTypeNotConnected;
}

/// `DataTypeWorker::DecryptionStatus`. Public for testing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptionStatus {
    Success,
    DecryptionPending,
    FailedToDecrypt,
}

/// `DataTypeWorker::HasLocalChangesState`. Reflects the processor's state of
/// having local changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HasLocalChangesState {
    /// There are no new nudged pending changes in the processor.
    NoNudgedLocalChanges,
    /// There are new pending changes in the processor which are not committed
    /// yet.
    NewlyNudgedLocalChanges,
    /// All known local changes are contributed in the last commit request (and
    /// there is no commit response yet).
    AllNudgedLocalChangesInFlight,
}

/// `DataTypeWorker::UnknownEncryptionKeyInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct UnknownEncryptionKeyInfo {
    /// Not increased if the cryptographer knows it's in a pending state
    /// (cf. `Cryptographer::CanEncrypt()`).
    get_updates_while_should_have_been_known: i32,
}

/// `DataTypeWorker::PendingInvalidation`.
struct PendingInvalidation {
    /// The invalidation itself. `None` never happens in this port: the C++
    /// `unique_ptr` is always set.
    pending_invalidation: Box<dyn SyncInvalidation>,
    /// True if the invalidation was included in a GetUpdates trigger message.
    is_processed: bool,
    /// The time the invalidation was received. Available only during the
    /// browser session, not persisted.
    received_time: Option<TimeTicks>,
}

impl PendingInvalidation {
    /// `PendingInvalidation(invalidation, is_processed, received_time)`.
    fn new(
        invalidation: Box<dyn SyncInvalidation>,
        is_processed: bool,
        received_time: Option<TimeTicks>,
    ) -> Self {
        Self {
            pending_invalidation: invalidation,
            is_processed,
            received_time,
        }
    }
}

/// The processor type that a worker connects to. The C++ type is
/// `DataTypeProcessor`, whose commit queue is a `CommitQueueProxy`.
pub type WorkerDataTypeProcessor = dyn DataTypeProcessor<
    CommitQueue = CommitQueueProxy,
    CommitRequestDataList = CommitRequestDataList,
    CommitResponseDataList = CommitResponseDataList,
    FailedCommitResponseDataList = FailedCommitResponseDataList,
    UpdateResponseDataList = UpdateResponseDataList,
>;

/// `CommitQueueProxy`: the commit queue that the processor gets. Its nudges are
/// delivered to the worker's sequence. This port delivers them at once, when
/// the worker is not in a call. A nudge that comes during a call is kept, and
/// runs when the worker's call returns ([`DataTypeWorker::process_posted_nudges`]).
pub struct CommitQueueProxy {
    commit_queue: Weak<RefCell<DataTypeWorker>>,
    nudge_pending: Rc<Cell<bool>>,
}

impl CommitQueue for CommitQueueProxy {
    fn nudge_for_commit(&mut self) {
        let Some(worker) = self.commit_queue.upgrade() else {
            return;
        };
        if let Ok(mut guard) = worker.try_borrow_mut() {
            guard.nudge_for_commit();
        } else {
            self.nudge_pending.set(true);
        };
    }
}

/// `GetLocalChangesRequest`: the response of a `GetLocalChanges` call. It lets
/// the sync sequence block until the processor calls `SetResponse`, or until
/// the cancelation signal is signalled.
pub struct GetLocalChangesRequest {
    state: Mutex<GetLocalChangesState>,
    response_accepted: Condvar,
}

#[derive(Default)]
struct GetLocalChangesState {
    response_accepted: bool,
    response: CommitRequestDataList,
    has_more_local_changes: bool,
}

impl GetLocalChangesRequest {
    /// `GetLocalChangesRequest()`.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(GetLocalChangesState::default()),
            response_accepted: Condvar::new(),
        }
    }

    fn state(&self) -> MutexGuard<'_, GetLocalChangesState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `WaitForResponseOrCancelation`: blocks the current thread until
    /// `set_response` is called, or the cancelation signal is signalled.
    pub fn wait_for_response_or_cancelation(
        self: &Arc<Self>,
        cancelation_signal: &CancelationSignal,
    ) {
        let observer: Arc<dyn CancelationSignalObserver> = self.clone();
        if !cancelation_signal.try_register_handler(&observer) {
            return;
        }
        {
            let mut state = self.state();
            while !state.response_accepted {
                state = self
                    .response_accepted
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
        cancelation_signal.unregister_handler(&observer);
    }

    /// `SetResponse`: takes `local_changes` and unblocks the waiting call. It is
    /// the callback that the processor gets.
    pub fn set_response(&self, local_changes: CommitRequestDataList, has_more_local_changes: bool) {
        let mut state = self.state();
        state.response = local_changes;
        state.has_more_local_changes = has_more_local_changes;
        state.response_accepted = true;
        self.response_accepted.notify_all();
    }

    /// `ExtractResponse`: returns the response that `set_response` stored. It
    /// moves the list out, so a second call returns an empty list.
    pub fn extract_response(&self) -> CommitRequestDataList {
        std::mem::take(&mut self.state().response)
    }

    /// `has_more_local_changes()`.
    pub fn has_more_local_changes(&self) -> bool {
        self.state().has_more_local_changes
    }
}

impl Default for GetLocalChangesRequest {
    fn default() -> Self {
        Self::new()
    }
}

impl CancelationSignalObserver for GetLocalChangesRequest {
    /// `OnCancelationSignalReceived`.
    fn on_cancelation_signal_received(&self) {
        let mut state = self.state();
        state.response_accepted = true;
        self.response_accepted.notify_all();
    }
}

/// Returns a mutable reference to the `password` field of `specifics`, after
/// setting the oneof to it, as the C++ `mutable_password()` does.
fn mutable_password(specifics: &mut EntitySpecifics) -> &mut PasswordSpecifics {
    if !matches!(specifics.specifics_variant, Some(Variant::Password(_))) {
        specifics.specifics_variant = Some(Variant::Password(PasswordSpecifics::default()));
    }
    match &mut specifics.specifics_variant {
        Some(Variant::Password(password)) => password,
        _ => unreachable!("the oneof was set above"),
    }
}

/// `mutable_outgoing_password_sharing_invitation()`: sets the oneof to it, then
/// returns it.
fn mutable_outgoing_password_sharing_invitation(
    specifics: &mut EntitySpecifics,
) -> &mut chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics{
    if !matches!(
        specifics.specifics_variant,
        Some(Variant::OutgoingPasswordSharingInvitation(_))
    ) {
        specifics.specifics_variant = Some(Variant::OutgoingPasswordSharingInvitation(
            Default::default(),
        ));
    }
    match &mut specifics.specifics_variant {
        Some(Variant::OutgoingPasswordSharingInvitation(v)) => v,
        _ => unreachable!("the oneof was set above"),
    }
}

/// Returns a mutable reference to the `incoming_password_sharing_invitation`
/// field of `specifics`, as the C++ `mutable_...()` does.
fn mutable_incoming_password_sharing_invitation(
    specifics: &mut EntitySpecifics,
) -> &mut chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics{
    if !matches!(
        specifics.specifics_variant,
        Some(Variant::IncomingPasswordSharingInvitation(_))
    ) {
        specifics.specifics_variant = Some(Variant::IncomingPasswordSharingInvitation(
            Default::default(),
        ));
    }
    match &mut specifics.specifics_variant {
        Some(Variant::IncomingPasswordSharingInvitation(v)) => v,
        _ => unreachable!("the oneof was set above"),
    }
}

/// `GetEncryptionKeyName`: the key that encrypts `entity`, or empty.
fn get_encryption_key_name(entity: &SyncEntity) -> String {
    if entity.deleted() {
        return String::new();
    }
    // Passwords use their own legacy encryption scheme.
    let specifics = entity.specifics();
    if let Some(encrypted) = specifics.password().encrypted.as_ref() {
        return encrypted.key_name().to_owned();
    }
    if specifics.has_encrypted() {
        return specifics.encrypted().key_name().to_owned();
    }
    String::new()
}

/// `Cryptographer::Encrypt` for a message. The trait method cannot be called
/// through a trait object, so the same steps are done here.
fn encrypt_message<M: Message>(
    cryptographer: &dyn Cryptographer,
    message: &M,
    encrypted: &mut EncryptedData,
) -> bool {
    if !message.is_initialized() {
        return false;
    }
    cryptographer.encrypt_string(&message.encode(), encrypted)
}

/// `Cryptographer::Decrypt` for a message. Like the C++, it writes the parsed
/// message only when the decryption and the parse both succeed.
fn decrypt_message<M: Message>(
    cryptographer: &dyn Cryptographer,
    encrypted: &EncryptedData,
    message: &mut M,
) -> bool {
    let mut plaintext = Vec::new();
    if !cryptographer.decrypt_to_bytes(encrypted, &mut plaintext) {
        return false;
    }
    match M::decode(&plaintext) {
        Ok(parsed) => {
            *message = parsed;
            true
        }
        Err(_) => false,
    }
}

/// `LogNudgedUpdateLatency`.
fn log_nudged_update_latency(histograms: &Histograms, data_type: DataType, latency: TimeDelta) {
    // `AddTimeMillisecondsGranularity` saturates the millisecond count to the
    // 32-bit sample type. The bucket layout of `UmaHistogramLongTimes` (1 ms to
    // 1 h, 50 buckets) is not kept by `Histograms`, which stores raw samples.
    let sample = latency
        .in_millis()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    histograms.record(
        &format!(
            "Sync.NudgedUpdateLatency.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        sample,
    );
}

/// `LogNudgedUpdateResult`.
fn log_nudged_update_result(
    histograms: &Histograms,
    result: NudgedUpdateResult,
    data_type: DataType,
) {
    histograms.record(
        &format!(
            "Sync.NudgedUpdateResult.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        result as i64,
    );
}

/// `LogPasswordNotesState`.
fn log_password_notes_state(histograms: &Histograms, state: PasswordNotesStateForUMA) {
    histograms.record(PASSWORD_NOTES_STATE_HISTOGRAM_NAME, state as i64);
}

/// `HasNonEmptyNote`.
fn has_non_empty_note(
    notes: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes,
) -> bool {
    notes.note.iter().any(|note| !note.value().is_empty())
}

/// `MaybeAdaptClientTagIfMissing`.
fn maybe_adapt_client_tag_if_missing(
    primitives: &dyn ObsoletePrimitives,
    data_type: DataType,
    data: &mut EntityData,
) {
    assert!(!data.specifics.has_encrypted());
    if !data.client_tag_hash.value().is_empty() || data.is_deleted() {
        // The client tag hash is already set, or the entity is a deletion (which
        // has no specifics from which to infer a client tag).
        return;
    }
    // The server does not send client tags for wallet and valuable entities.
    // Ask the bridge-side helpers to create them, so that the client tag based
    // processor can be used for AUTOFILL_WALLET_DATA and AUTOFILL_VALUABLE.
    if data.legacy_parent_id == "0" {
        // Ignore the permanent root node as that one should have no client tag
        // hash.
        return;
    }
    match data_type {
        DataType::AutofillWalletData => {
            assert!(data.specifics.has_autofill_wallet());
            data.client_tag_hash = ClientTagHash::from_unhashed(
                primitives,
                DataType::AutofillWalletData,
                components_autofill_s6::components::autofill::core::browser::webdata::payments::payments_sync_util::get_unhashed_client_tag_from_autofill_wallet_specifics(
                    data.specifics.autofill_wallet(),
                )
                .as_bytes(),
            );
        }
        DataType::AutofillValuable => {
            assert!(data.specifics.has_autofill_valuable());
            data.client_tag_hash = ClientTagHash::from_unhashed(
                primitives,
                DataType::AutofillValuable,
                components_autofill_s6::components::autofill::core::browser::webdata::payments::payments_sync_util::get_unhashed_client_tag_from_autofill_valuable_specifics(
                    data.specifics.autofill_valuable(),
                )
                .as_bytes(),
            );
        }
        // Other data types populate the client tag hash in the protocol, so
        // there is no need to infer it on the client.
        _ => {}
    }
}

/// `AdaptWebAuthnClientTagHash`.
fn adapt_webauthn_client_tag_hash(primitives: &dyn ObsoletePrimitives, data: &mut EntityData) {
    // Google Play Services may create entities where the client_tag_hash does
    // not conform to the form expected by Chromium. These values are the
    // hex-encoded, 16-byte random `sync_id`, and are always 32 bytes long. Valid
    // ClientTagHash values are Base64(SHA1(protobuf_prefix + client_tag)) and
    // are always 28 bytes long.
    let client_tag_hash = data.client_tag_hash.value().to_vec();
    if client_tag_hash.len() != 32 {
        return;
    }
    let Ok(hex) = std::str::from_utf8(&client_tag_hash) else {
        return;
    };
    let Some(sync_id) = chromium_base::strings::hex_decode(hex) else {
        return;
    };
    // Deletions do not include the specifics, only the client_tag_hash.
    if !data.specifics.has_webauthn_credential()
        || sync_id.as_slice() == data.specifics.webauthn_credential().sync_id()
    {
        data.client_tag_hash =
            ClientTagHash::from_unhashed(primitives, DataType::WebauthnCredential, &sync_id);
    }
}

/// `DecryptSpecifics`.
fn decrypt_specifics(
    cryptographer: &dyn Cryptographer,
    data_type: DataType,
    input: &EntitySpecifics,
    output: &mut EntitySpecifics,
) -> bool {
    // Passwords and password sharing invitations have their own encryption
    // schemes, and they are handled by different helpers.
    assert!(!input.has_incoming_password_sharing_invitation());
    debug_assert!(!input.has_password());
    debug_assert!(input.has_encrypted());
    debug_assert!(cryptographer.can_decrypt(input.encrypted()));
    if !decrypt_message(cryptographer, input.encrypted(), output) {
        return false;
    }
    if output.has_encrypted() {
        return false;
    }
    if get_data_type_from_specifics(output) != data_type {
        return false;
    }
    true
}

/// `DecryptPasswordSpecifics`.
fn decrypt_password_specifics(
    histograms: &Histograms,
    cryptographer: &dyn Cryptographer,
    input: &PasswordSpecifics,
    output: &mut PasswordSpecificsData,
) -> bool {
    assert!(input.encrypted.is_some());
    assert!(cryptographer.can_decrypt(input.encrypted()));
    if !decrypt_message(cryptographer, input.encrypted(), output) {
        return false;
    }
    // The `notes` field in the PasswordSpecificsData is the authoritative value.
    // When it is set, it disregards whatever `encrypted_notes_backup` contains.
    if output.notes.is_some() {
        log_password_notes_state(histograms, PasswordNotesStateForUMA::SetInSpecificsData);
        return true;
    }
    if input.encrypted_notes_backup.is_none() {
        log_password_notes_state(histograms, PasswordNotesStateForUMA::Unset);
        return true;
    }
    // Require both blobs to be encrypted with the same non-empty key name.
    // `NigoriKeyBag` keeps older keys across passphrase transitions, so
    // decrypting a backup encrypted under a different key than `encrypted`
    // could combine payloads across encryption boundaries. Ignore only the
    // backup, rather than dropping the entire password update.
    if input.encrypted().key_name().is_empty()
        || input.encrypted().key_name() != input.encrypted_notes_backup().key_name()
    {
        log_password_notes_state(
            histograms,
            PasswordNotesStateForUMA::SetOnlyInBackupWithDifferentKey,
        );
        return true;
    }
    // Both blobs share the same key name and `encrypted()` is decryptable, so
    // `encrypted_notes_backup()` must be decryptable too. Failing to decrypt it
    // means the data is corrupt.
    let mut notes = output.notes.take().unwrap_or_default();
    let decrypted = decrypt_message(cryptographer, input.encrypted_notes_backup(), &mut notes);
    output.notes = Some(notes);
    if !decrypted {
        log_password_notes_state(
            histograms,
            PasswordNotesStateForUMA::SetOnlyInBackupButCorrupted,
        );
        return false;
    }
    let state = if has_non_empty_note(output.notes()) {
        PasswordNotesStateForUMA::SetOnlyInBackupNonEmpty
    } else {
        PasswordNotesStateForUMA::SetOnlyInBackupEmpty
    };
    log_password_notes_state(histograms, state);
    true
}

/// `DecryptIncomingPasswordSharingInvitationSpecifics`.
fn decrypt_incoming_password_sharing_invitation_specifics(
    cryptographer: &dyn Cryptographer,
    invitation: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics,
    unencrypted_invitation_data: &mut chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData,
) -> bool {
    if !invitation.has_encrypted_password_sharing_invitation_data()
        || !invitation.sender_info().has_cross_user_sharing_public_key()
    {
        return false;
    }
    let Some(decrypted) = cryptographer.auth_decrypt_for_cross_user_sharing(
        invitation.encrypted_password_sharing_invitation_data(),
        invitation
            .sender_info()
            .cross_user_sharing_public_key()
            .x25519_public_key(),
        invitation.recipient_key_version(),
    ) else {
        return false;
    };
    match chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData::decode(&decrypted) {
        Ok(parsed) => {
            *unencrypted_invitation_data = parsed;
            true
        }
        Err(_) => {
            false
        }
    }
}

/// `DataTypeWorker::PopulateUpdateResponseData`. Public for testing.
///
/// `response_data` is filled in. `response_data.encryption_key_name` is set
/// before the decryption is tried.
pub fn populate_update_response_data(
    histograms: &Histograms,
    cryptographer: &dyn Cryptographer,
    primitives: &dyn ObsoletePrimitives,
    data_type: DataType,
    update_entity: &SyncEntity,
    response_data: &mut UpdateResponseData,
) -> DecryptionStatus {
    let mut data = EntityData::default();
    // Deleted entities use the default instance of EntitySpecifics, so that
    // EntityData reflects that they are deleted.
    let default_specifics = EntitySpecifics::default();
    let specifics: &EntitySpecifics = if update_entity.deleted() {
        &default_specifics
    } else {
        update_entity.specifics()
    };
    let mut specifics_were_encrypted = false;
    response_data.encryption_key_name = get_encryption_key_name(update_entity);

    // Try to decrypt any encrypted data. In rare cases the worker receives
    // encrypted data for a type that does not use encryption, so decrypt with
    // the available keys regardless.
    if specifics.password().encrypted.is_some() {
        // Passwords use their own legacy encryption scheme.
        if !cryptographer.can_decrypt(specifics.password().encrypted()) {
            return DecryptionStatus::DecryptionPending;
        }
        let client_only = mutable_password(&mut data.specifics)
            .client_only_encrypted_data
            .get_or_insert_with(PasswordSpecificsData::default);
        if !decrypt_password_specifics(histograms, cryptographer, specifics.password(), client_only)
        {
            return DecryptionStatus::FailedToDecrypt;
        }
        specifics_were_encrypted = true;
    } else if specifics.has_incoming_password_sharing_invitation() {
        // IncomingPasswordSharingInvitationSpecifics mixes encrypted and
        // unencrypted fields. Copy everything first, so that the unencrypted
        // fields reach the UpdateResponseData, then decrypt the encrypted part.
        *mutable_incoming_password_sharing_invitation(&mut data.specifics) =
            specifics.incoming_password_sharing_invitation().clone();
        // Password sharing invitations use their own encryption scheme.
        // DECRYPTION_PENDING is not used for them: the password is encrypted
        // with the recipient's public key, so it is expected to be present.
        let client_only = mutable_incoming_password_sharing_invitation(&mut data.specifics)
            .client_only_unencrypted_data
            .get_or_insert_with(Default::default);
        if !decrypt_incoming_password_sharing_invitation_specifics(
            cryptographer,
            specifics.incoming_password_sharing_invitation(),
            client_only,
        ) {
            return DecryptionStatus::FailedToDecrypt;
        }
        mutable_incoming_password_sharing_invitation(&mut data.specifics)
            .encrypted_password_sharing_invitation_data = None;
    } else if specifics.has_encrypted() {
        debug_assert!(
            !update_entity.deleted(),
            "Tombstones shouldn't be encrypted"
        );
        if !cryptographer.can_decrypt(specifics.encrypted()) {
            return DecryptionStatus::DecryptionPending;
        }
        if !decrypt_specifics(cryptographer, data_type, specifics, &mut data.specifics) {
            return DecryptionStatus::FailedToDecrypt;
        }
        specifics_were_encrypted = true;
    } else if specifics.has_send_tab_to_self() {
        // Special case: for SendTabToSelf, the `page_context` field is encrypted
        // when full encryption is not enabled.
        data.specifics = specifics.clone();
        // The non-encrypted `page_context` field should not be set in this case.
        // If it is, ignore it.
        if let Some(Variant::SendTabToSelf(send_tab)) = data.specifics.specifics_variant.as_mut() {
            send_tab.page_context = None;
            // Decrypt the `encrypted_page_context` field. If decryption fails, carry
            // on: it is better to receive the tab without the extra context than
            // not at all.
            if let Some(encrypted) = send_tab.encrypted_page_context.take() {
                let mut page_context = Default::default();
                if decrypt_message(cryptographer, &encrypted, &mut page_context) {
                    send_tab.page_context = Some(page_context);
                }
            }
        }
    } else {
        // No encryption.
        data.specifics = specifics.clone();
        // `client_only_encrypted_data` must never be set on the wire: it holds
        // unencrypted material. Clear it in case the server provided it.
        if let Some(Variant::Password(password)) = data.specifics.specifics_variant.as_mut() {
            password.client_only_encrypted_data = None;
        }
    }

    response_data.response_version = update_entity.version();

    // Prepare the message for the model thread.
    data.id = update_entity.id_string().to_owned();
    data.client_tag_hash =
        ClientTagHash::from_hashed(update_entity.client_tag_hash().as_bytes().to_vec());
    data.creation_time = proto_time_to_time(update_entity.ctime());
    data.modification_time = proto_time_to_time(update_entity.mtime());
    data.name = update_entity.name().to_owned();
    data.legacy_parent_id = update_entity.parent_id_string().to_owned();
    data.server_defined_unique_tag = update_entity.server_defined_unique_tag().to_owned();

    // Populate the shared type fields.
    if shared_types().has(data_type) {
        data.collaboration_metadata = Some(
            components_password_manager_s3::collaboration_metadata::CollaborationMetadata::from_remote_proto(
                update_entity.collaboration(),
            ),
        );
    }

    // Populate `originator_cache_guid` and `originator_client_item_id`. This is
    // currently relevant only for bookmarks.
    data.originator_cache_guid = update_entity.originator_cache_guid().to_owned();
    data.originator_client_item_id = update_entity.originator_client_item_id().to_owned();

    // Adapt the update for compatibility.
    if data_type == DataType::Bookmarks {
        data.is_bookmark_unique_position_in_specifics_preprocessed =
            adapt_unique_position_for_bookmark(primitives, update_entity, &mut data.specifics);
        adapt_type_for_bookmark(update_entity, &mut data.specifics);
        adapt_title_for_bookmark(update_entity, &mut data.specifics, specifics_were_encrypted);
        adapt_guid_for_bookmark(primitives, histograms, update_entity, &mut data.specifics);
        // The parent GUID in the specifics cannot be adapted here, because the
        // logic needs the tracked entities. It is done by the bookmark processor.
    } else if data_type == DataType::WebauthnCredential {
        adapt_webauthn_client_tag_hash(primitives, &mut data);
    }

    maybe_adapt_client_tag_if_missing(primitives, data_type, &mut data);
    response_data.entity = data;
    DecryptionStatus::Success
}

/// The processor and the commit queue types used by [`DataTypeWorker`].
pub type ProcessorBox = Box<WorkerDataTypeProcessor>;

/// The shared handle of a worker. The registry and the callbacks hold it.
pub type WorkerRef = Rc<RefCell<DataTypeWorker>>;

/// `DataTypeWorker`: a smart cache for one sync data type, between the sync
/// sequence and the processor on the model sequence. It understands the sync
/// protocol. For example, it cancels a pending commit when the server sends an
/// update for the same entity.
pub struct DataTypeWorker {
    /// The shared handle of this worker, for the callbacks of contributions.
    weak_self: Weak<RefCell<DataTypeWorker>>,
    /// `cryptographer_`. Shared with the sync encryption handler, which owns it.
    cryptographer: Rc<dyn Cryptographer>,
    /// The SHA-1 primitives of the client tag hashes. The C++ calls `base::SHA1`
    /// directly, so the caller supplies them here.
    primitives: Rc<dyn ObsoletePrimitives>,
    /// `nudge_handler_`. Not owned.
    nudge_handler: Rc<RefCell<dyn NudgeHandler>>,
    /// `cancelation_signal_`. Not owned.
    cancelation_signal: Arc<CancelationSignal>,
    /// `data_type_processor_`. Set by [`DataTypeWorker::connect_sync`].
    data_type_processor: Option<ProcessorBox>,
    /// The histograms the worker records into.
    histograms: Histograms,
    /// The clock for the times of the invalidations and of the latency. The C++
    /// reads `base::TimeTicks::Now()`.
    clock: Rc<dyn Clock>,
    /// Set when a nudge arrives during a call on this worker.
    nudge_pending: Rc<Cell<bool>>,
    /// `type_`.
    type_: DataType,
    /// `data_type_state_`: the state that applies to the whole data type.
    data_type_state: DataTypeState,
    /// `encryption_enabled_`.
    encryption_enabled: bool,
    /// `passphrase_type_`: a private copy of the most recent passphrase type.
    passphrase_type: PassphraseType,
    /// Entities encrypted with pending keys, keyed by server id. Entries are
    /// kept in a map so that only the latest one is applied.
    updates_pending_decryption_by_server_id: BTreeMap<String, SyncEntity>,
    /// Keys that encrypt pending updates, or that once did. See the header.
    unknown_encryption_keys_by_name: BTreeMap<String, UnknownEncryptionKeyInfo>,
    /// The updates of one GetUpdates cycle, to send to the processor at once.
    /// Their order is not guaranteed to match the download order.
    pending_updates: UpdateResponseDataList,
    /// The pending GC directive of the current sync cycle, if any. The latest
    /// one is kept.
    pending_gc_directive: Option<GarbageCollectionDirective>,
    /// Whether the processor has local changes.
    has_local_changes_state: HasLocalChangesState,
    /// The most recent invalidations since the last successful sync cycle, in
    /// version order.
    pending_invalidations: Vec<PendingInvalidation>,
    /// Whether any invalidations were dropped on overflow since the last
    /// GetUpdates cycle.
    has_dropped_invalidation: bool,
}

impl DataTypeWorker {
    /// `kMaxPendingInvalidations`.
    pub const MAX_PENDING_INVALIDATIONS: usize = 10;

    /// Builds a worker, with its histograms and its shared handle.
    ///
    /// `cryptographer`, `nudge_handler` and `cancelation_signal` must outlive
    /// the worker. Calling this constructs the object but no more:
    /// [`DataTypeWorker::connect_sync`] must be called immediately afterwards.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data_type: DataType,
        initial_state: &DataTypeState,
        cryptographer: Rc<dyn Cryptographer>,
        primitives: Rc<dyn ObsoletePrimitives>,
        encryption_enabled: bool,
        passphrase_type: PassphraseType,
        nudge_handler: Rc<RefCell<dyn NudgeHandler>>,
        cancelation_signal: Arc<CancelationSignal>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> WorkerRef {
        let mut worker = Self::build(
            data_type,
            initial_state,
            cryptographer,
            primitives,
            encryption_enabled,
            passphrase_type,
            nudge_handler,
            cancelation_signal,
            histograms,
            clock,
        );
        Rc::new_cyclic(move |weak| {
            worker.weak_self = weak.clone();
            RefCell::new(worker)
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        data_type: DataType,
        initial_state: &DataTypeState,
        cryptographer: Rc<dyn Cryptographer>,
        primitives: Rc<dyn ObsoletePrimitives>,
        encryption_enabled: bool,
        passphrase_type: PassphraseType,
        nudge_handler: Rc<RefCell<dyn NudgeHandler>>,
        cancelation_signal: Arc<CancelationSignal>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
    ) -> Self {
        debug_assert!(!always_encrypted_user_types().has(data_type) || encryption_enabled);
        let mut data_type_state = initial_state.clone();
        // The GC directive is stored independently of the progress marker, and
        // is used during a sync cycle only (in memory). Clear it on load, to
        // clean up values that were persisted before.
        // The C++ `mutable_progress_marker()` creates the marker if it is absent.
        data_type_state
            .progress_marker
            .get_or_insert_with(Default::default)
            .gc_directive = None;

        let mut pending_invalidations = Vec::new();
        if !data_type_state.invalidations.is_empty() {
            if data_type_state.invalidations.len() > Self::MAX_PENDING_INVALIDATIONS {
                data_type_state.invalidations.clear();
            }
            // Persisted invalidations are loaded here, but no sync cycle is
            // scheduled for them. A new cycle has to be triggered after loading.
            for invalidation in &data_type_state.invalidations {
                // `received_time` is not persisted, so it is not set on load.
                let adapter = SyncInvalidationAdapter::new(
                    invalidation.hint(),
                    invalidation.has_version().then(|| invalidation.version()),
                );
                pending_invalidations.push(PendingInvalidation::new(
                    Box::new(adapter),
                    false,
                    None,
                ));
            }
            let sorted = pending_invalidations.windows(2).all(|pair| {
                !less_than_by_version(
                    pair[1].pending_invalidation.as_ref(),
                    pair[0].pending_invalidation.as_ref(),
                )
            });
            if !sorted {
                // The invalidations are in the wrong version order.
                pending_invalidations.clear();
                data_type_state.invalidations.clear();
            }
        }

        if !commit_only_types().has(data_type) {
            debug_assert_eq!(
                data_type,
                get_data_type_from_specifics_field_number(
                    initial_state.progress_marker().data_type_id()
                )
            );
        }

        Self {
            weak_self: Weak::new(),
            cryptographer,
            primitives,
            nudge_handler,
            cancelation_signal,
            data_type_processor: None,
            histograms,
            clock,
            nudge_pending: Rc::new(Cell::new(false)),
            type_: data_type,
            data_type_state,
            encryption_enabled,
            passphrase_type,
            updates_pending_decryption_by_server_id: BTreeMap::new(),
            unknown_encryption_keys_by_name: BTreeMap::new(),
            pending_updates: Vec::new(),
            pending_gc_directive: None,
            has_local_changes_state: HasLocalChangesState::NoNudgedLocalChanges,
            pending_invalidations,
            has_dropped_invalidation: false,
        }
    }

    /// `LogPendingInvalidationStatus`.
    pub fn log_pending_invalidation_status(
        histograms: &Histograms,
        status: PendingInvalidationStatus,
    ) {
        histograms.record("Sync.PendingInvalidationStatus", status as i64);
    }

    /// Returns the histograms that this worker records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `ConnectSync`: initializes the two communication channels, DataTypeWorker
    /// to DataTypeProcessor (GetUpdates) and DataTypeProcessor to DataTypeWorker
    /// (Commit). Both are closed when the worker is destroyed. This is outside of
    /// the constructor, so that the object is not used while it is still being
    /// built. It must be called immediately after the constructor.
    pub fn connect_sync(&mut self, data_type_processor: ProcessorBox) {
        debug_assert!(self.data_type_processor.is_none());
        let mut processor = data_type_processor;
        processor.connect_sync(Box::new(CommitQueueProxy {
            commit_queue: self.weak_self.clone(),
            nudge_pending: Rc::clone(&self.nudge_pending),
        }));
        self.data_type_processor = Some(processor);

        if !is_initial_sync_done(self.data_type_state.initial_sync_state()) {
            self.nudge_handler
                .borrow_mut()
                .nudge_for_initial_download(self.type_);
        }

        // `data_type_state_` might have an outdated encryption key name, e.g.
        // because the cryptographer was updated before this worker was built.
        // Update the key here and push it to the processor. If the initial sync
        // is not done yet, the first ApplyUpdates() pushes it instead.
        let had_outdated_key_name = self.update_type_encryption_key_name();
        if had_outdated_key_name {
            self.send_pending_updates_to_processor_if_ready();
        }
        self.process_posted_nudges();
    }

    /// `GetDataType`.
    pub fn get_data_type(&self) -> DataType {
        self.type_
    }

    /// `EnableEncryption`: makes this an encrypted type. Commits are encrypted
    /// with the cryptographer, and the worker commits or pushes updates only
    /// once the cryptographer has selected a primary key. A no-op if encryption
    /// was already enabled.
    pub fn enable_encryption(&mut self) {
        if self.encryption_enabled {
            return;
        }
        self.encryption_enabled = true;
        // Without a primary key yet, the key name cannot be updated.
        if self.update_type_encryption_key_name() {
            self.send_pending_updates_to_processor_if_ready();
        }
        self.process_posted_nudges();
    }

    /// `OnCryptographerChange`. Must be called on every change of the state of
    /// the cryptographer.
    pub fn on_cryptographer_change(&mut self) {
        // Always try to decrypt, whether or not encryption is enabled. This may
        // add entries to `pending_updates`.
        self.decrypt_stored_entities();
        let had_outdated_key_name = self.update_type_encryption_key_name();
        if had_outdated_key_name || !self.pending_updates.is_empty() {
            self.send_pending_updates_to_processor_if_ready();
        }
        // If the worker could not commit before because of BlockForEncryption(),
        // this may now be resolved. It does nothing if there is nothing to commit.
        self.nudge_if_ready_to_commit();
        self.process_posted_nudges();
    }

    /// `UpdatePassphraseType`.
    pub fn update_passphrase_type(&mut self, passphrase_type: PassphraseType) {
        self.passphrase_type = passphrase_type;
    }

    /// `ProcessGetUpdatesResponse`, the `UpdateHandler` method.
    fn process_get_updates_response_impl(
        &mut self,
        progress_marker: &DataTypeProgressMarker,
        mutated_context: &DataTypeContext,
        applicable_updates: &[&SyncEntity],
        status: &mut StatusController,
    ) {
        let is_initial_sync = !is_initial_sync_done(self.data_type_state.initial_sync_state());

        self.data_type_state.type_context = Some(mutated_context.clone());

        let gc = progress_marker.gc_directive();
        if gc.has_version_watermark() || gc.clear_metadata() {
            // A new GC directive means that all the existing data must be cleaned
            // up.
            self.pending_updates.clear();
            self.updates_pending_decryption_by_server_id.clear();
            // With no entries pending decryption, there are no unknown keys left.
            self.unknown_encryption_keys_by_name.clear();
        }

        self.data_type_state.progress_marker = Some(progress_marker.clone());
        self.extract_gc_directive();

        for update_entity in applicable_updates {
            record_entity_change_metrics(
                &self.histograms,
                self.type_,
                if is_initial_sync {
                    DataTypeEntityChange::RemoteInitialUpdate
                } else {
                    DataTypeEntityChange::RemoteNonInitialUpdate
                },
            );
            if update_entity.deleted() {
                status.increment_num_tombstone_updates_downloaded_by(1);
                if !is_initial_sync {
                    record_entity_change_metrics(
                        &self.histograms,
                        self.type_,
                        DataTypeEntityChange::RemoteDeletion,
                    );
                }
            }

            // Negative versions are not allowed by the protocol.
            if update_entity.version() < 0 {
                continue;
            }

            assert_ne!(update_entity.version(), UNCOMMITTED_VERSION);

            let mut response_data = UpdateResponseData::default();
            match populate_update_response_data(
                &self.histograms,
                self.cryptographer.as_ref(),
                self.primitives.as_ref(),
                self.type_,
                update_entity,
                &mut response_data,
            ) {
                DecryptionStatus::Success => {
                    self.pending_updates.push(response_data);
                    // A newer decryptable update overrides any earlier undecryptable
                    // one for the same id.
                    self.updates_pending_decryption_by_server_id
                        .remove(update_entity.id_string());
                }
                DecryptionStatus::DecryptionPending => {
                    sync_record_data_type_update_drop_reason(
                        &self.histograms,
                        UpdateDropReason::DecryptionPending,
                        self.type_,
                    );
                    let key_name = response_data.encryption_key_name.clone();
                    debug_assert!(!key_name.is_empty());
                    // If there's no entry for this unknown key, create one.
                    self.unknown_encryption_keys_by_name
                        .entry(key_name.clone())
                        .or_default();
                    let server_id = update_entity.id_string().to_owned();
                    if self.should_ignore_updates_encrypted_with(&key_name) {
                        // The incoming update is not queued. An entry already queued
                        // for `server_id` is kept: outdated data is better than
                        // nothing.
                        sync_record_data_type_update_drop_reason(
                            &self.histograms,
                            UpdateDropReason::DecryptionPendingForTooLong,
                            self.type_,
                        );
                        continue;
                    }
                    // Keep a copy of the entity for a later decryption.
                    self.updates_pending_decryption_by_server_id
                        .insert(server_id, (*update_entity).clone());
                }
                DecryptionStatus::FailedToDecrypt => {
                    // The entity failed to decrypt. It is likely corrupt, so move on.
                    sync_record_data_type_update_drop_reason(
                        &self.histograms,
                        UpdateDropReason::FailedToDecrypt,
                        self.type_,
                    );
                }
            }
        }

        // Filter out the pending updates (including those of this response) that
        // belong to inactive collaborations, so they are never forwarded together
        // with a collaboration GC directive.
        if let Some(directive) = self.pending_gc_directive.as_ref() {
            if let Some(collaboration_gc) = directive.collaboration_gc.as_ref() {
                // `extract_gc_directive` drops `collaboration_gc` for non-shared types.
                assert!(shared_types().has(self.type_));
                if !self.pending_updates.is_empty()
                    || !self.updates_pending_decryption_by_server_id.is_empty()
                {
                    let active_collaborations: BTreeSet<&str> = collaboration_gc
                        .active_collaboration_ids
                        .iter()
                        .map(String::as_str)
                        .collect();
                    self.pending_updates.retain(|update| {
                        update
                            .entity
                            .collaboration_metadata
                            .as_ref()
                            .is_some_and(|metadata| {
                                active_collaborations.contains(metadata.collaboration_id().value())
                            })
                    });
                    self.updates_pending_decryption_by_server_id
                        .retain(|_, entity| {
                            active_collaborations
                                .contains(entity.collaboration().collaboration_id())
                        });
                }
            }
        }

        // Some updates pending decryption may have been overwritten by decryptable
        // ones, so some keys may no longer count as unknown.
        self.remove_keys_no_longer_unknown();

        // Usually updates are only applied at the end of a sync cycle, once all of
        // them are downloaded. This matters most for the initial sync, so that the
        // merge of local and remote data can happen. Types that do not merge need
        // not download everything first, and apply updates as they come in.
        if apply_updates_immediately_types().has(self.type_) {
            self.apply_updates_impl(status, false);
        }
    }

    /// `ApplyUpdates`.
    fn apply_updates_impl(&mut self, status: &mut StatusController, cycle_done: bool) {
        // Tell the processor the new initial sync state. If the cycle is complete,
        // the initial sync must be done. Otherwise it is started now. The latter
        // only happens for `apply_updates_immediately_types()`, since the others
        // wait for the cycle to complete before applying any updates.
        if cycle_done {
            self.data_type_state.initial_sync_state =
                Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE);
        } else {
            debug_assert!(apply_updates_immediately_types().has(self.type_));
            if self.data_type_state.initial_sync_state()
                != DataTypeState_InitialSyncState::INITIAL_SYNC_DONE
            {
                self.data_type_state.initial_sync_state =
                    Some(DataTypeState_InitialSyncState::INITIAL_SYNC_PARTIALLY_DONE);
            }
        }

        if !self.updates_pending_decryption_by_server_id.is_empty()
            && (!self.encryption_enabled || self.cryptographer.can_encrypt())
        {
            debug_assert!(self.block_for_encryption());
            let keys: Vec<String> = self
                .unknown_encryption_keys_by_name
                .keys()
                .cloned()
                .collect();
            for key in keys {
                if let Some(info) = self.unknown_encryption_keys_by_name.get_mut(&key) {
                    info.get_updates_while_should_have_been_known += 1;
                }
                // If the key has been missing for too long, drop the pending updates
                // encrypted with it. This eventually unblocks the worker.
                self.maybe_drop_pending_updates_encrypted_with(&key);
            }
        }

        // At the end of a sync cycle, clean up the invalidations that were used.
        // If the cycle is still ongoing, the invalidations stay, and are sent again
        // in the next request.
        if cycle_done {
            // Processed invalidations are deleted, and unprocessed ones are used in
            // the next cycle.
            let mut oldest_processed_invalidation_received_time: Option<TimeTicks> = None;
            let mut index = 0;
            while index < self.pending_invalidations.len() {
                if self.pending_invalidations[index].is_processed {
                    Self::log_pending_invalidation_status(
                        &self.histograms,
                        PendingInvalidationStatus::Acknowledged,
                    );
                    if let Some(received) = self.pending_invalidations[index].received_time {
                        let is_older = match oldest_processed_invalidation_received_time {
                            None => true,
                            Some(oldest) => oldest > received,
                        };
                        if is_older {
                            oldest_processed_invalidation_received_time = Some(received);
                        }
                    }
                    self.pending_invalidations[index]
                        .pending_invalidation
                        .acknowledge();
                    self.pending_invalidations.remove(index);
                } else {
                    index += 1;
                }
            }
            self.update_data_type_state_invalidations();

            if let Some(oldest) = oldest_processed_invalidation_received_time {
                // Record the latency between applying updates and the first
                // invalidation received for this data type.
                log_nudged_update_latency(
                    &self.histograms,
                    self.type_,
                    self.clock.now_ticks() - oldest,
                );
                // Record the result of the GetUpdates request that contained an
                // invalidation for this data type.
                log_nudged_update_result(
                    &self.histograms,
                    if self.pending_updates.is_empty() {
                        NudgedUpdateResult::EmptyResponse
                    } else {
                        NudgedUpdateResult::Success
                    },
                    self.type_,
                );
            }

            self.has_dropped_invalidation = false;
            let has_pending = self.has_pending_invalidations_impl();
            self.nudge_handler
                .borrow_mut()
                .set_has_pending_invalidations(self.type_, has_pending);
        }

        if self.has_non_deletion_updates() {
            status.add_updated_type(self.type_);
        }

        // The download cycle is done, so all the updates go to the processor.
        self.send_pending_updates_to_processor_if_ready();
        self.process_posted_nudges();
    }

    /// `SendPendingUpdatesToProcessorIfReady`.
    fn send_pending_updates_to_processor_if_ready(&mut self) {
        debug_assert!(self.data_type_processor.is_some());
        if !is_initial_sync_at_least_partially_done(self.data_type_state.initial_sync_state()) {
            return;
        }
        if self.block_for_encryption() {
            return;
        }
        debug_assert!(!always_encrypted_user_types().has(self.type_) || self.encryption_enabled);
        debug_assert!(
            !self.encryption_enabled || !self.data_type_state.encryption_key_name().is_empty()
        );
        debug_assert!(self.updates_pending_decryption_by_server_id.is_empty());

        // Deduplicate by server id first: it is the only legitimate source of
        // duplicates, mainly because of pagination.
        self.deduplicate_pending_updates_based_on_server_id();
        // As an extra precaution, deduplicate by client tag and by originator item
        // ID too, so that later code can rely on these being unique.
        self.deduplicate_pending_updates_based_on_client_tag_hash();
        self.deduplicate_pending_updates_based_on_originator_client_item_id();

        let updates = std::mem::take(&mut self.pending_updates);
        let gc_directive = self.pending_gc_directive.take();
        if let Some(processor) = self.data_type_processor.as_mut() {
            processor.on_update_received(&self.data_type_state, updates, gc_directive);
        }
    }

    /// `NudgeForCommit`, the `CommitQueue` method.
    fn nudge_for_commit_impl(&mut self) {
        self.has_local_changes_state = HasLocalChangesState::NewlyNudgedLocalChanges;
        self.nudge_if_ready_to_commit();
    }

    /// `NudgeIfReadyToCommit`.
    fn nudge_if_ready_to_commit(&mut self) {
        // `NoNudgedLocalChanges` is kept to match the existing behaviour. Perhaps
        // there is no need to nudge for commit when all known changes are already
        // in flight.
        if self.has_local_changes_state != HasLocalChangesState::NoNudgedLocalChanges
            && self.can_commit_items()
        {
            self.nudge_handler.borrow_mut().nudge_for_commit(self.type_);
        }
    }

    /// Delivers the nudges that the processor sent while the worker was in a
    /// call. Call it after such a call returns.
    pub fn process_posted_nudges(&mut self) {
        if self.nudge_pending.replace(false) {
            self.nudge_for_commit_impl();
        }
    }

    /// `CanCommitItems`.
    fn can_commit_items(&self) -> bool {
        // Commits need the initial update response, and no missing encryption keys.
        is_initial_sync_at_least_partially_done(self.data_type_state.initial_sync_state())
            && !self.block_for_encryption()
    }

    /// `BlockForEncryption`. True if this type must wait for the keys to be
    /// updated before it communicates.
    pub fn block_for_encryption(&self) -> bool {
        if !self.updates_pending_decryption_by_server_id.is_empty() {
            return true;
        }
        // Encryption is expected, but the keys are missing.
        self.encryption_enabled && !self.cryptographer.can_encrypt()
    }

    /// `UpdateTypeEncryptionKeyName`. Returns whether the key name changed.
    fn update_type_encryption_key_name(&mut self) -> bool {
        if !self.encryption_enabled {
            // The type encryption key is expected to be empty.
            if self.data_type_state.encryption_key_name().is_empty() {
                return false;
            }
            self.data_type_state.encryption_key_name = None;
            return true;
        }
        if !self.cryptographer.can_encrypt() {
            // No primary key is selected yet. Wait for one before updating.
            return false;
        }
        let primary_key_name = self.cryptographer.get_primary_encryption_key_name();
        debug_assert!(!primary_key_name.is_empty());
        self.data_type_state.encryption_key_name = Some(primary_key_name);
        true
    }

    /// `DecryptStoredEntities`. Decrypts the entries of
    /// `updates_pending_decryption_by_server_id` that now decrypt. Called during a
    /// GetUpdates cycle only.
    fn decrypt_stored_entities(&mut self) {
        let keys: Vec<String> = self
            .updates_pending_decryption_by_server_id
            .keys()
            .cloned()
            .collect();
        for key in keys {
            let Some(encrypted_update) = self
                .updates_pending_decryption_by_server_id
                .get(&key)
                .cloned()
            else {
                continue;
            };
            assert_ne!(encrypted_update.version(), UNCOMMITTED_VERSION);
            let mut response_data = UpdateResponseData::default();
            match populate_update_response_data(
                &self.histograms,
                self.cryptographer.as_ref(),
                self.primitives.as_ref(),
                self.type_,
                &encrypted_update,
                &mut response_data,
            ) {
                DecryptionStatus::Success => {
                    self.pending_updates.push(response_data);
                    self.updates_pending_decryption_by_server_id.remove(&key);
                }
                // Still cannot decrypt: keep it for later.
                DecryptionStatus::DecryptionPending => {}
                // Decryption errors are permanent (e.g. corrupt data), since the keys
                // are up to date. Ignore the update, so that others are not blocked.
                DecryptionStatus::FailedToDecrypt => {
                    self.updates_pending_decryption_by_server_id.remove(&key);
                }
            }
        }
        // This may remove keys that encrypted corrupt updates
        // (`FailedToDecrypt` above).
        self.remove_keys_no_longer_unknown();
    }

    /// `DeduplicatePendingUpdatesBasedOnServerId`.
    fn deduplicate_pending_updates_based_on_server_id(&mut self) {
        let candidates = std::mem::take(&mut self.pending_updates);
        let mut deduplicated: UpdateResponseDataList = Vec::with_capacity(candidates.len());
        let mut id_to_index: BTreeMap<String, usize> = BTreeMap::new();
        for candidate in candidates {
            if candidate.entity.id.is_empty() {
                continue;
            }
            match id_to_index.get(&candidate.entity.id).copied() {
                None => {
                    // New server id: append it at the end.
                    id_to_index.insert(candidate.entity.id.clone(), deduplicated.len());
                    deduplicated.push(candidate);
                }
                // Duplicate: overwrite the existing one if the candidate is at least as
                // recent.
                Some(existing_index) => {
                    let existing = &mut deduplicated[existing_index];
                    if candidate.response_version >= existing.response_version {
                        *existing = candidate;
                    }
                }
            }
        }
        self.pending_updates = deduplicated;
    }

    /// `DeduplicatePendingUpdatesBasedOnClientTagHash`.
    fn deduplicate_pending_updates_based_on_client_tag_hash(&mut self) {
        let candidates = std::mem::take(&mut self.pending_updates);
        let mut deduplicated: UpdateResponseDataList = Vec::with_capacity(candidates.len());
        let mut tag_to_index: BTreeMap<ClientTagHash, usize> = BTreeMap::new();
        for candidate in candidates {
            // Items with an empty client tag hash are passed through.
            if candidate.entity.client_tag_hash.value().is_empty() {
                deduplicated.push(candidate);
                continue;
            }
            match tag_to_index.get(&candidate.entity.client_tag_hash).copied() {
                None => {
                    tag_to_index
                        .insert(candidate.entity.client_tag_hash.clone(), deduplicated.len());
                    deduplicated.push(candidate);
                }
                Some(existing_index) => {
                    let existing = &mut deduplicated[existing_index];
                    if candidate.response_version >= existing.response_version {
                        *existing = candidate;
                    }
                }
            }
        }
        self.pending_updates = deduplicated;
    }

    /// `DeduplicatePendingUpdatesBasedOnOriginatorClientItemId`.
    fn deduplicate_pending_updates_based_on_originator_client_item_id(&mut self) {
        let candidates = std::mem::take(&mut self.pending_updates);
        let mut deduplicated: UpdateResponseDataList = Vec::with_capacity(candidates.len());
        let mut id_to_index: BTreeMap<String, usize> = BTreeMap::new();
        for candidate in candidates {
            // An item ID that is not a GUID is passed through without deduplication.
            // That covers every type except bookmarks, and also bookmarks created
            // before 2015, when the item ID was not unique across clients.
            if !is_valid_uuid_case_insensitive(&candidate.entity.originator_client_item_id) {
                deduplicated.push(candidate);
                continue;
            }
            let key = candidate
                .entity
                .originator_client_item_id
                .to_ascii_lowercase();
            match id_to_index.get(&key).copied() {
                None => {
                    id_to_index.insert(key, deduplicated.len());
                    deduplicated.push(candidate);
                }
                Some(existing_index) => {
                    let existing = &mut deduplicated[existing_index];
                    if candidate.response_version >= existing.response_version {
                        *existing = candidate;
                    }
                }
            }
        }
        self.pending_updates = deduplicated;
    }

    /// `ShouldIgnoreUpdatesEncryptedWith`.
    fn should_ignore_updates_encrypted_with(&self, key_name: &str) -> bool {
        self.unknown_encryption_keys_by_name
            .get(key_name)
            .is_some_and(|info| {
                info.get_updates_while_should_have_been_known >= MIN_GU_RESPONSES_TO_IGNORE_KEY
            })
    }

    /// `MaybeDropPendingUpdatesEncryptedWith`.
    fn maybe_drop_pending_updates_encrypted_with(&mut self, key_name: &str) {
        if !self.should_ignore_updates_encrypted_with(key_name) {
            return;
        }
        self.updates_pending_decryption_by_server_id
            .retain(|_, entity| key_name != get_encryption_key_name(entity));
    }

    /// `RemoveKeysNoLongerUnknown`.
    fn remove_keys_no_longer_unknown(&mut self) {
        let keys_blocking_updates: BTreeSet<String> = self
            .updates_pending_decryption_by_server_id
            .values()
            .map(|update| {
                let key_name = get_encryption_key_name(update);
                debug_assert!(!key_name.is_empty());
                key_name
            })
            .collect();
        self.unknown_encryption_keys_by_name
            .retain(|key, _| keys_blocking_updates.contains(key));
    }

    /// `HasNonDeletionUpdates`.
    fn has_non_deletion_updates(&self) -> bool {
        self.pending_updates
            .iter()
            .any(|update| !update.entity.is_deleted())
    }

    /// `ExtractGcDirective`.
    fn extract_gc_directive(&mut self) {
        debug_assert!(self.data_type_state.has_progress_marker());
        // A workaround for several GetUpdates requests in one sync cycle. The
        // server returns a gc_directive only if there are updates for the type.
        // For example, with many bookmarks and some Wallet entities (which use a GC
        // directive), the responses can be: a response with Wallet updates and
        // bookmarks, and then a response with only the remaining bookmarks. The GC
        // directive of the first response must be kept until the end of the cycle.
        let marker_gc = self
            .data_type_state
            .progress_marker
            .as_ref()
            .and_then(|marker| marker.gc_directive.clone());
        if let Some(directive) = marker_gc {
            // Keep a new GC directive if one is received.
            let mut directive = directive;
            if !shared_types().has(self.type_) {
                // Collaboration GC is ignored for non-shared types.
                directive.collaboration_gc = None;
            }
            self.pending_gc_directive = Some(directive);
            if let Some(marker) = self.data_type_state.progress_marker.as_mut() {
                marker.gc_directive = None;
            }
        }
        // Normally a download-only type that has non-empty updates also has a
        // non-empty gc_directive. Keeping the GC directive until it is applied is
        // safer, even if updates arrive later in the cycle without one.
    }

    /// `RecordRemoteInvalidation`.
    pub fn record_remote_invalidation_impl(&mut self, incoming: Box<dyn SyncInvalidation>) {
        // Merge the incoming invalidation into the list of pending ones. Two
        // invalidations can be equal by version and still have to be acknowledged
        // separately, so this does not use the set algorithms of the standard
        // library. Overlaps are rare, but they happen for unknown versions.
        let mut position = 0;
        while position < self.pending_invalidations.len()
            && less_than_by_version(
                self.pending_invalidations[position]
                    .pending_invalidation
                    .as_ref(),
                incoming.as_ref(),
            )
        {
            position += 1;
        }
        let overlaps = position < self.pending_invalidations.len() && {
            let existing = self.pending_invalidations[position]
                .pending_invalidation
                .as_ref();
            !less_than_by_version(incoming.as_ref(), existing)
                && !less_than_by_version(existing, incoming.as_ref())
        };
        if overlaps {
            // The incoming one overlaps an existing one. Insert it before the existing
            // one, then acknowledge and remove the old one.
            self.pending_invalidations.insert(
                position,
                PendingInvalidation::new(incoming, false, Some(self.clock.now_ticks())),
            );
            let status = if self.pending_invalidations[position]
                .pending_invalidation
                .is_unknown_version()
            {
                PendingInvalidationStatus::SameUnknownVersion
            } else {
                PendingInvalidationStatus::SameKnownVersion
            };
            Self::log_pending_invalidation_status(&self.histograms, status);
            let old = position + 1;
            self.pending_invalidations[old]
                .pending_invalidation
                .acknowledge();
            self.pending_invalidations.remove(old);
        } else {
            // A version that is not in the list yet: add it at the right position.
            self.pending_invalidations.insert(
                position,
                PendingInvalidation::new(incoming, false, Some(self.clock.now_ticks())),
            );
        }

        // The incoming invalidation may have exceeded the buffer size. Trim some
        // items, if necessary.
        while self.pending_invalidations.len() > Self::MAX_PENDING_INVALIDATIONS {
            self.has_dropped_invalidation = true;
            Self::log_pending_invalidation_status(
                &self.histograms,
                PendingInvalidationStatus::InvalidationsOverflow,
            );
            self.pending_invalidations[0]
                .pending_invalidation
                .drop_invalidation();
            self.pending_invalidations.remove(0);
        }

        let has_pending = self.has_pending_invalidations_impl();
        self.nudge_handler
            .borrow_mut()
            .set_has_pending_invalidations(self.type_, has_pending);
        self.send_pending_invalidations_to_processor();
        self.process_posted_nudges();
    }

    /// `RecordDownloadFailure`.
    pub fn record_download_failure_impl(&self, failure_result: NudgedUpdateResult) {
        // Record the failure only if the data type was nudged or invalidated.
        if self
            .pending_invalidations
            .iter()
            .any(|invalidation| invalidation.is_processed)
        {
            log_nudged_update_result(&self.histograms, failure_result, self.type_);
        }
    }

    /// `CollectPendingInvalidations`.
    pub fn collect_pending_invalidations_impl(&mut self, msg: &mut GetUpdateTriggers) {
        // Fill in the hints, oldest to newest, in the order they are stored.
        for invalidation in &mut self.pending_invalidations {
            if !invalidation.pending_invalidation.is_unknown_version() {
                // The hint is sent as a string. A payload that is not UTF-8 cannot be
                // represented, and is left out.
                if let Ok(hint) = std::str::from_utf8(invalidation.pending_invalidation.payload()) {
                    msg.notification_hint.push(hint.to_owned());
                }
            }
            invalidation.is_processed = true;
        }
        msg.server_dropped_hints = Some(
            self.pending_invalidations
                .first()
                .is_some_and(|invalidation| invalidation.pending_invalidation.is_unknown_version()),
        );
        msg.client_dropped_hints = Some(self.has_dropped_invalidation);
    }

    /// `HasPendingInvalidations`.
    pub fn has_pending_invalidations_impl(&self) -> bool {
        !self.pending_invalidations.is_empty() || self.has_dropped_invalidation
    }

    /// `SendPendingInvalidationsToProcessor`.
    fn send_pending_invalidations_to_processor(&mut self) {
        assert!(self.data_type_processor.is_some());
        self.update_data_type_state_invalidations();
        let invalidations: Vec<DataTypeState_Invalidation> =
            self.data_type_state.invalidations.clone();
        if let Some(processor) = self.data_type_processor.as_mut() {
            processor.store_pending_invalidations(invalidations);
        }
    }

    /// `UpdateDataTypeStateInvalidations`: copies the pending invalidations to the
    /// data type state.
    fn update_data_type_state_invalidations(&mut self) {
        self.data_type_state.invalidations.clear();
        for invalidation in &self.pending_invalidations {
            let source = invalidation.pending_invalidation.as_ref();
            let mut stored = DataTypeState_Invalidation {
                hint: Some(source.payload().to_vec()),
                ..Default::default()
            };
            if !source.is_unknown_version() {
                stored.version = Some(source.version());
            }
            self.data_type_state.invalidations.push(stored);
        }
    }

    /// `EncryptPasswordSpecificsData`.
    fn encrypt_password_specifics_data(&self, request_data_list: &mut CommitRequestDataList) {
        assert!(self.encryption_enabled);
        assert_eq!(self.type_, DataType::Passwords);
        for request_data in request_data_list.iter_mut() {
            let Some(entity_data) = request_data.entity.as_mut() else {
                continue;
            };
            if entity_data.is_deleted() {
                continue;
            }
            let password_specifics = entity_data.specifics.password();
            let password_data = password_specifics.client_only_encrypted_data().clone();
            let mut encrypted_password = EntitySpecifics::default();
            // Keep the unencrypted metadata for users without a custom passphrase.
            if !is_explicit_passphrase(self.passphrase_type) {
                mutable_password(&mut encrypted_password).unencrypted_metadata =
                    Some(password_specifics.unencrypted_metadata().clone());
            }
            let encrypted = &mut mutable_password(&mut encrypted_password).encrypted;
            let mut encrypted_blob = EncryptedData::default();
            // The result of this first encryption is not checked, as in the C++.
            encrypt_message(
                self.cryptographer.as_ref(),
                &password_data,
                &mut encrypted_blob,
            );
            *encrypted = Some(encrypted_blob);

            // The `encrypted_notes_backup` field is populated whether or not there
            // are any notes.
            let mut backup_blob = EncryptedData::default();
            let result = encrypt_message(
                self.cryptographer.as_ref(),
                password_data.notes(),
                &mut backup_blob,
            );
            mutable_password(&mut encrypted_password).encrypted_notes_backup = Some(backup_blob);
            assert!(result);

            // When both blobs are encrypted, both use the same key name.
            let password = mutable_password(&mut encrypted_password);
            assert_eq!(
                password.encrypted().key_name(),
                password.encrypted_notes_backup().key_name()
            );

            // Replace all the specifics, so that any client-only field is cleared.
            entity_data.specifics = encrypted_password;
            entity_data.name = "encrypted".to_owned();
        }
    }

    /// `EncryptOutgoingPasswordSharingInvitations`.
    fn encrypt_outgoing_password_sharing_invitations(
        &self,
        request_data_list: &mut CommitRequestDataList,
    ) {
        assert_eq!(self.type_, DataType::OutgoingPasswordSharingInvitation);
        for request_data in request_data_list.iter_mut() {
            let Some(entity_data) = request_data.entity.as_mut() else {
                continue;
            };
            let specifics =
                mutable_outgoing_password_sharing_invitation(&mut entity_data.specifics);
            assert!(specifics.client_only_unencrypted_data.is_some());
            let serialized = specifics
                .client_only_unencrypted_data
                .take()
                .unwrap_or_default()
                .encode();
            let recipient_key = entity_data
                .recipient_public_key
                .x25519_public_key()
                .to_vec();
            let encrypted_data = self
                .cryptographer
                .auth_encrypt_for_cross_user_sharing(&serialized, &recipient_key);
            // Encryption failing is not guaranteed to be impossible. If it fails, the
            // entity is committed with empty specifics, and no unencrypted data
            // reaches the server.
            if let Some(encrypted) = encrypted_data {
                specifics.encrypted_password_sharing_invitation_data = Some(encrypted.ciphertext);
                specifics.recipient_key_version =
                    Some(entity_data.recipient_public_key.version() as u32);
                specifics.sender_key_version = Some(encrypted.sender_key_version);
            }
        }
    }

    /// `EncryptSendTabToSelfPageContext`.
    fn encrypt_send_tab_to_self_page_context(&self, request_data_list: &mut CommitRequestDataList) {
        assert_eq!(self.type_, DataType::SendTabToSelf);
        assert!(!self.encryption_enabled);
        for request_data in request_data_list.iter_mut() {
            let Some(entity_data) = request_data.entity.as_mut() else {
                continue;
            };
            if entity_data.is_deleted() {
                continue;
            }
            let Some(Variant::SendTabToSelf(specifics)) =
                entity_data.specifics.specifics_variant.as_mut()
            else {
                continue;
            };
            let Some(page_context) = specifics.page_context.take() else {
                continue;
            };
            let mut encrypted = EncryptedData::default();
            encrypt_message(self.cryptographer.as_ref(), &page_context, &mut encrypted);
            specifics.encrypted_page_context = Some(encrypted);
        }
    }

    /// `EncryptSpecifics`.
    fn encrypt_specifics(&self, request_data_list: &mut CommitRequestDataList) {
        assert!(self.encryption_enabled);
        assert_ne!(self.type_, DataType::Passwords);
        assert_ne!(self.type_, DataType::OutgoingPasswordSharingInvitation);
        for request_data in request_data_list.iter_mut() {
            let Some(entity_data) = request_data.entity.as_mut() else {
                continue;
            };
            entity_data.name = "encrypted".to_owned();
            if entity_data.is_deleted() {
                // `is_deleted()` means the specifics are empty, so there is nothing to
                // encrypt.
                continue;
            }
            let mut encrypted = EncryptedData::default();
            encrypt_message(
                self.cryptographer.as_ref(),
                &entity_data.specifics,
                &mut encrypted,
            );
            entity_data.specifics = EntitySpecifics {
                encrypted: Some(encrypted),
                ..Default::default()
            };
        }
    }

    /// `OnCommitResponse`: the callback of a commit contribution that got a
    /// response.
    fn on_commit_response(
        &mut self,
        committed_response_list: &CommitResponseDataList,
        error_response_list: &FailedCommitResponseDataList,
    ) {
        // Send the responses to the processor. It needs to know which items were
        // committed (to save that in its storage) and which failed (to e.g. notify
        // the user).
        if let Some(processor) = self.data_type_processor.as_mut() {
            processor.on_commit_completed(
                &self.data_type_state,
                committed_response_list,
                error_response_list,
            );
        }
        if self.has_local_changes_state == HasLocalChangesState::AllNudgedLocalChangesInFlight {
            // No new nudged changes since the last commit.
            self.has_local_changes_state = HasLocalChangesState::NoNudgedLocalChanges;
        }
        self.process_posted_nudges();
    }

    /// `OnFullCommitFailure`: the callback of a commit contribution whose whole
    /// request failed.
    fn on_full_commit_failure(&mut self, commit_error: SyncCommitError) {
        if let Some(processor) = self.data_type_processor.as_mut() {
            processor.on_commit_failed(commit_error);
        }
        // The processor may have nudged while it was called above.
        self.process_posted_nudges();
    }

    /// `EstimateMemoryUsage`: the estimate of the dynamically allocated memory,
    /// in bytes.
    pub fn estimate_memory_usage(&self) -> usize {
        let mut memory_usage = 0;
        memory_usage += estimate_message_usage(&self.data_type_state);
        for entity in self.updates_pending_decryption_by_server_id.values() {
            memory_usage += estimate_message_usage(entity);
        }
        for update in &self.pending_updates {
            memory_usage += update.estimate_memory_usage();
        }
        memory_usage
    }

    /// `HasLocalChanges`.
    pub fn has_local_changes(&self) -> bool {
        self.has_local_changes_state != HasLocalChangesState::NoNudgedLocalChanges
    }

    /// `IsEncryptionEnabledForTest`.
    pub fn is_encryption_enabled_for_test(&self) -> bool {
        self.encryption_enabled
    }

    /// `GetContribution`. Gathers up to `max_entries` local changes from the
    /// processor, and returns them as a contribution. Returns `None` if the type
    /// is not ready to commit, or has no local changes.
    pub fn get_contribution_impl(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
    ) -> Option<Box<CommitContributionImpl>> {
        let contribution = self.build_contribution(max_entries, max_target_specifics_bytes);
        // The processor may have nudged while it was called above.
        self.process_posted_nudges();
        contribution
    }

    fn build_contribution(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
    ) -> Option<Box<CommitContributionImpl>> {
        assert!(max_entries > 0);
        assert!(max_target_specifics_bytes > 0);
        debug_assert!(is_initial_sync_at_least_partially_done(
            self.data_type_state.initial_sync_state()
        ));
        debug_assert!(self.data_type_processor.is_some());

        // Not ready to commit: the initial sync is not done, or the cryptographer
        // has pending keys.
        if !self.can_commit_items() {
            return None;
        }

        // The client must not commit before it has processed every update it
        // received.
        debug_assert!(self.updates_pending_decryption_by_server_id.is_empty());

        // Encrypted data is Base64-encoded, which expands it by about 4/3, so the
        // unencrypted byte limit given to the processor is scaled down.
        let max_target_specifics_bytes_before_encryption = if self.encryption_enabled {
            std::cmp::max(
                1,
                max_target_specifics_bytes - max_target_specifics_bytes / 4,
            )
        } else {
            max_target_specifics_bytes
        };

        // Pull the local changes from the processor (on the model sequence). This
        // is independent of the nudges, since the processor may decide that a change
        // is not worth a nudge.
        let request = Arc::new(GetLocalChangesRequest::new());
        let callback_request = Arc::clone(&request);
        if let Some(processor) = self.data_type_processor.as_mut() {
            processor.get_local_changes(
                max_entries,
                max_target_specifics_bytes_before_encryption,
                Box::new(move |changes, has_more| callback_request.set_response(changes, has_more)),
            );
        }
        request.wait_for_response_or_cancelation(&self.cancelation_signal);

        let mut response: CommitRequestDataList = Vec::new();
        if !self.cancelation_signal.is_signalled() {
            response = request.extract_response();
        }

        if response.is_empty() {
            self.has_local_changes_state = HasLocalChangesState::NoNudgedLocalChanges;
            return None;
        }
        // The C++ has a DCHECK here, which is a debug-only check.
        debug_assert!(response.len() <= max_entries);

        if !request.has_more_local_changes() {
            // Without more local changes reported by the processor, there is no need to
            // nudge for a commit again until new changes happen. If the commit fails,
            // the state goes back to `NewlyNudgedLocalChanges`.
            self.has_local_changes_state = HasLocalChangesState::AllNudgedLocalChangesInFlight;
        }

        if self.type_ == DataType::OutgoingPasswordSharingInvitation {
            // These have a different encryption scheme, handled separately.
            self.encrypt_outgoing_password_sharing_invitations(&mut response);
        } else if self.type_ == DataType::Passwords {
            self.encrypt_password_specifics_data(&mut response);
        } else if self.encryption_enabled {
            self.encrypt_specifics(&mut response);
        } else if self.type_ == DataType::SendTabToSelf {
            // SendTabToSelf encrypts `page_context` even without full encryption.
            self.encrypt_send_tab_to_self_page_context(&mut response);
        }

        debug_assert!(!always_encrypted_user_types().has(self.type_) || self.encryption_enabled);
        debug_assert!(
            !self.encryption_enabled
                || self.data_type_state.encryption_key_name()
                    == self.cryptographer.get_primary_encryption_key_name()
        );

        let weak_commit = self.weak_self.clone();
        let weak_failure = self.weak_self.clone();
        Some(Box::new(CommitContributionImpl::new(
            self.type_,
            self.data_type_state.type_context().clone(),
            response,
            Box::new(move |committed, errors| {
                if let Some(worker) = weak_commit.upgrade() {
                    worker.borrow_mut().on_commit_response(committed, errors);
                }
            }),
            Box::new(move |commit_error| {
                if let Some(worker) = weak_failure.upgrade() {
                    worker.borrow_mut().on_full_commit_failure(commit_error);
                }
            }),
            self.passphrase_type,
            request.has_more_local_changes(),
            self.histograms.clone(),
        )))
    }
}

impl Drop for DataTypeWorker {
    /// `~DataTypeWorker`: disconnects the processor, and logs the invalidations
    /// that are lost.
    fn drop(&mut self) {
        if let Some(processor) = self.data_type_processor.as_mut() {
            // This is always the case in production.
            processor.disconnect_sync();
        }
        for _ in &self.pending_invalidations {
            Self::log_pending_invalidation_status(
                &self.histograms,
                PendingInvalidationStatus::Lost,
            );
        }
    }
}

impl UpdateHandler for DataTypeWorker {
    type StatusController = StatusController;

    fn is_initial_sync_ended(&self) -> bool {
        is_initial_sync_done(self.data_type_state.initial_sync_state())
    }

    fn get_download_progress(&self) -> &DataTypeProgressMarker {
        self.data_type_state.progress_marker()
    }

    fn get_data_type_context(&self) -> &DataTypeContext {
        self.data_type_state.type_context()
    }

    fn record_remote_invalidation(&mut self, incoming: Box<dyn SyncInvalidation>) {
        self.record_remote_invalidation_impl(incoming);
    }

    fn record_download_failure(&self, failure_result: NudgedUpdateResult) {
        self.record_download_failure_impl(failure_result);
    }

    fn collect_pending_invalidations(&mut self, msg: &mut GetUpdateTriggers) {
        self.collect_pending_invalidations_impl(msg);
    }

    fn has_pending_invalidations(&self) -> bool {
        self.has_pending_invalidations_impl()
    }

    fn process_get_updates_response(
        &mut self,
        progress_marker: &DataTypeProgressMarker,
        mutated_context: &DataTypeContext,
        applicable_updates: &[&SyncEntity],
        status: &mut StatusController,
    ) {
        self.process_get_updates_response_impl(
            progress_marker,
            mutated_context,
            applicable_updates,
            status,
        );
    }

    fn apply_updates(&mut self, status: &mut StatusController, cycle_done: bool) {
        self.apply_updates_impl(status, cycle_done);
    }
}

impl CommitQueue for DataTypeWorker {
    fn nudge_for_commit(&mut self) {
        self.nudge_for_commit_impl();
    }
}

impl CommitContributor for DataTypeWorker {
    type CommitContribution = CommitContributionImpl;

    fn get_contribution(
        &mut self,
        max_entries: usize,
        max_target_specifics_bytes: usize,
    ) -> Option<Box<Self::CommitContribution>> {
        self.get_contribution_impl(max_entries, max_target_specifics_bytes)
    }
}

/// `base::Uuid::ParseCaseInsensitive(text).is_valid()`: the canonical form
/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`, with hexadecimal digits in either
/// case.
fn is_valid_uuid_case_insensitive(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}

/// Estimate of the memory of a protocol message, by its encoded size.
fn estimate_message_usage<M: Message>(message: &M) -> usize {
    message.encode().len()
}

#[cfg(test)]
mod tests;
