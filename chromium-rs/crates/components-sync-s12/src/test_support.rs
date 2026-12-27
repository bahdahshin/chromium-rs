// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The fakes of `components/sync/test` that the ported tests use. They are
//! only compiled for tests.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeTicks};
use chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective;
use chromium_proto::components::sync::protocol::data_type_state::{
    DataTypeState, DataTypeState_Invalidation,
};
use chromium_proto::components::sync::protocol::encryption::EncryptedData;
use components_sync_base_2::data_type::get_specifics_field_number_from_data_type;
use components_sync_base_2::DataType;
use components_sync_s3::engine::cryptographer::{CrossUserSharingAuthEncryptedData, Cryptographer};
use components_sync_s3::engine::nudge_handler::NudgeHandler;
use components_sync_s7::engine::commit_and_get_updates_types::{
    CommitRequestDataList, CommitResponseDataList, FailedCommitResponseDataList, SyncCommitError,
    UpdateResponseDataList,
};
use components_sync_s7::engine::data_type_processor::DataTypeProcessor;
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use crypto_s1::primitives::{HashState, HmacState};

use crate::data_type_worker::{CommitQueueProxy, WorkerDataTypeProcessor};

pub mod fake_cryptographer;
pub mod mock_data_type_processor;
pub mod mock_invalidation;
pub mod mock_invalidation_tracker;
pub mod single_type_mock_server;

pub use fake_cryptographer::FakeCryptographer;
pub use mock_data_type_processor::MockDataTypeProcessor;
pub use mock_invalidation::MockInvalidation;
pub use mock_invalidation_tracker::MockInvalidationTracker;
pub use single_type_mock_server::SingleTypeMockServer;

/// `FakeDataTypeProcessor`: a processor that has no local changes, and stores
/// nothing.
#[derive(Debug, Default)]
pub struct FakeDataTypeProcessor;

impl DataTypeProcessor for FakeDataTypeProcessor {
    type CommitQueue = CommitQueueProxy;
    type CommitRequestDataList = CommitRequestDataList;
    type CommitResponseDataList = CommitResponseDataList;
    type FailedCommitResponseDataList = FailedCommitResponseDataList;
    type UpdateResponseDataList = UpdateResponseDataList;

    fn connect_sync(&mut self, _commit_queue: Box<CommitQueueProxy>) {}

    fn disconnect_sync(&mut self) {}

    fn get_local_changes(
        &mut self,
        _max_entries: usize,
        _max_target_specifics_bytes: usize,
        callback: Box<dyn FnOnce(CommitRequestDataList, bool)>,
    ) {
        callback(CommitRequestDataList::new(), false);
    }

    fn on_commit_completed(
        &mut self,
        _type_state: &DataTypeState,
        _committed_response_list: &CommitResponseDataList,
        _error_response_list: &FailedCommitResponseDataList,
    ) {
    }

    fn on_commit_failed(&mut self, _commit_error: SyncCommitError) {}

    fn on_update_received(
        &mut self,
        _type_state: &DataTypeState,
        _updates: UpdateResponseDataList,
        _gc_directive: Option<GarbageCollectionDirective>,
    ) {
    }

    fn store_pending_invalidations(
        &mut self,
        _invalidations_to_store: Vec<DataTypeState_Invalidation>,
    ) {
    }
}

/// `MockNudgeHandler`: counts the nudges.
#[derive(Debug, Default)]
pub struct MockNudgeHandler {
    num_initial_nudges: i32,
    pub num_commit_nudges: i32,
}

impl MockNudgeHandler {
    /// `GetNumCommitNudges`.
    pub fn get_num_commit_nudges(&self) -> i32 {
        self.num_commit_nudges
    }

    /// `GetNumInitialDownloadNudges`.
    pub fn get_num_initial_download_nudges(&self) -> i32 {
        self.num_initial_nudges
    }

    /// `ClearCounters`.
    pub fn clear_counters(&mut self) {
        self.num_initial_nudges = 0;
        self.num_commit_nudges = 0;
    }
}

/// The SHA-1 primitives of the tests, from `crypto_s1::reference`. The client
/// tag hashes of the tests are computed with it. MD5 and HMAC are not used by
/// the tests that run with it.
#[derive(Debug, Default)]
pub struct ReferenceSha1Primitives;

#[derive(Clone)]
struct ReferenceSha1 {
    data: Vec<u8>,
}

impl HashState for ReferenceSha1 {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }

    fn finish(&mut self) -> Vec<u8> {
        crypto_s1::reference::digest(crypto_s1::reference::Alg::Sha1, &self.data)
    }

    fn digest_size(&self) -> usize {
        20
    }

    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(self.clone())
    }
}

impl ObsoletePrimitives for ReferenceSha1Primitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        Box::new(ReferenceSha1 { data: Vec::new() })
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        unreachable!("the tests do not use MD5")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        unreachable!("the tests do not use HMAC")
    }
}

impl NudgeHandler for MockNudgeHandler {
    fn nudge_for_initial_download(&mut self, _data_type: DataType) {
        self.num_initial_nudges += 1;
    }

    fn nudge_for_commit(&mut self, _data_type: DataType) {
        self.num_commit_nudges += 1;
    }

    fn set_has_pending_invalidations(&mut self, _data_type: DataType, _has_pending: bool) {}
}

/// A cryptographer with no keys: nothing can be encrypted or decrypted. The
/// registry tests do not encrypt.
#[derive(Debug, Default)]
pub struct NoKeysCryptographer;

impl Cryptographer for NoKeysCryptographer {
    fn can_encrypt(&self) -> bool {
        false
    }

    fn can_decrypt(&self, _encrypted: &EncryptedData) -> bool {
        false
    }

    fn get_primary_encryption_key_name(&self) -> String {
        String::new()
    }

    fn encrypt_string(&self, _decrypted: &[u8], _encrypted: &mut EncryptedData) -> bool {
        false
    }

    fn decrypt_to_bytes(&self, _encrypted: &EncryptedData, _decrypted: &mut Vec<u8>) -> bool {
        false
    }

    fn auth_encrypt_for_cross_user_sharing(
        &self,
        _plaintext: &[u8],
        _recipient_public_key: &[u8],
    ) -> Option<CrossUserSharingAuthEncryptedData> {
        None
    }

    fn auth_decrypt_for_cross_user_sharing(
        &self,
        _encrypted_data: &[u8],
        _sender_public_key: &[u8],
        _recipient_key_version: u32,
    ) -> Option<Vec<u8>> {
        None
    }
}

/// The SHA-1 primitives for a test that never computes a client tag hash. Any
/// call is a bug in the test.
#[derive(Debug, Default)]
pub struct UnusedPrimitives;

impl ObsoletePrimitives for UnusedPrimitives {
    fn sha1_start(&self) -> Box<dyn HashState> {
        unreachable!("this test does not compute client tag hashes")
    }

    fn md5_start(&self) -> Box<dyn HashState> {
        unreachable!("this test does not compute client tag hashes")
    }

    fn hmac_sha1_start(&self, _key: &[u8]) -> Box<dyn HmacState> {
        unreachable!("this test does not compute client tag hashes")
    }
}

/// A clock that is always at the same instant.
#[derive(Debug, Default)]
pub struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> Time {
        Time::default()
    }

    fn now_ticks(&self) -> TimeTicks {
        TimeTicks::default()
    }
}

/// The initial state of `data_type`: only its progress marker, with the data
/// type id of the specifics.
pub fn make_initial_data_type_state(data_type: DataType) -> DataTypeState {
    let mut state = DataTypeState::default();
    let field_number = get_specifics_field_number_from_data_type(data_type).unwrap_or(0);
    state.progress_marker = Some(
        chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker {
            data_type_id: Some(field_number),
            ..Default::default()
        },
    );
    state
}

/// The processor box of a worker, for a fake processor.
pub fn fake_processor() -> Box<WorkerDataTypeProcessor> {
    Box::new(FakeDataTypeProcessor)
}

/// The histograms of a test, and a fixed clock.
pub fn test_histograms() -> (Histograms, std::rc::Rc<dyn Clock>) {
    (Histograms::default(), std::rc::Rc::new(FixedClock))
}
