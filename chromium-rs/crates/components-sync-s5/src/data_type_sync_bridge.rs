// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_sync_bridge.h` and `.cc`.
//!
//! The C++ class is a base class with the change processor as its state. Here
//! it is the trait [`DataTypeSyncBridge`], whose default methods are the C++
//! defaults. The implementor stores the change processor and returns it from
//! [`DataTypeSyncBridge::change_processor`].
//!
//! ## Differences from the C++
//!
//! - The constructor stored the processor and called `OnModelStarting(this)`.
//!   The implementor does the first part. The second part is for the caller,
//!   once the bridge is in an `Rc`: `processor.on_model_starting(Rc::downgrade(&bridge))`.
//!   The check that the processor is not null is not needed, as a processor
//!   is always given.
//! - `CreateMetadataChangeList` defaults to an `InMemoryMetadataChangeList`,
//!   which is ported in [`crate::in_memory_metadata_change_list`].
//! - The types that are not ported are associated types: the entity change
//!   (`entity_change.h`), the commit error (`commit_and_get_updates_types.h`) and
//!   the failed commit response (`FailedCommitResponseData`).

use std::cell::RefCell;
use std::rc::Rc;

use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
use components_sync_s2::model::conflict_resolution::ConflictResolution;
use components_sync_s2::model::data_batch::DataBatch;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_local_change_processor::DataTypeLocalChangeProcessor;
use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s2::model::model_error::ModelError;

use crate::entity_data::EntityData;
use crate::in_memory_metadata_change_list::InMemoryMetadataChangeList;

/// `DataTypeSyncBridge::CommitAttemptFailedBehavior`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitAttemptFailedBehavior {
    DontRetryOnNextCycle,
    ShouldRetryOnNextCycle,
}

/// `DataTypeSyncBridge`: the model-side bridge of one data type. The sync
/// service calls it, and it uses its change processor to tell sync about local
/// changes.
pub trait DataTypeSyncBridge {
    /// `EntityChange`: one change of a list of `MergeFullSyncData` and
    /// `ApplyIncrementalSyncChanges`.
    type EntityChange;
    /// The commit error that `OnCommitAttemptFailed` receives.
    type CommitError;
    /// `FailedCommitResponseData`: one item of `OnCommitAttemptErrors`.
    type FailedCommitResponse;
    /// The change processor that the bridge owns.
    type ChangeProcessor: DataTypeLocalChangeProcessor<EntityData = EntityData>;

    /// `OnSyncStarting`. Does nothing by default.
    fn on_sync_starting(&mut self, _request: &DataTypeActivationRequest) {}

    /// `CreateMetadataChangeList`: the default is an
    /// [`InMemoryMetadataChangeList`], as in C++.
    fn create_metadata_change_list(&self) -> Box<dyn MetadataChangeList> {
        Box::new(InMemoryMetadataChangeList::new())
    }

    /// `MergeFullSyncData`.
    fn merge_full_sync_data(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_data: Vec<Self::EntityChange>,
    ) -> Option<ModelError>;

    /// `ApplyIncrementalSyncChanges`.
    fn apply_incremental_sync_changes(
        &mut self,
        metadata_change_list: Box<dyn MetadataChangeList>,
        entity_changes: Vec<Self::EntityChange>,
    ) -> Option<ModelError>;

    /// `GetDataForCommit`: the data of the storage keys, for a commit.
    fn get_data_for_commit(
        &mut self,
        storage_keys: Vec<String>,
    ) -> Box<dyn DataBatch<Entity = EntityData>>;

    /// `GetAllDataForDebugging`.
    fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>>;

    /// `GetClientTag`.
    fn get_client_tag(&self, entity_data: &EntityData) -> String;

    /// `GetStorageKey`.
    fn get_storage_key(&self, entity_data: &EntityData) -> String;

    /// `SupportsGetClientTag`. True by default.
    fn supports_get_client_tag(&self) -> bool {
        true
    }

    /// `SupportsGetStorageKey`. True by default.
    fn supports_get_storage_key(&self) -> bool {
        true
    }

    /// `SupportsIncrementalUpdates`. True by default.
    fn supports_incremental_updates(&self) -> bool {
        true
    }

    /// `SupportsUniquePositions`. False by default.
    fn supports_unique_positions(&self) -> bool {
        false
    }

    /// `GetUniquePosition`. The default is a `CHECK` that the bridge supports
    /// unique positions, and then a `NOTREACHED`, so it always panics. A bridge
    /// that supports them must override it.
    ///
    /// # Panics
    ///
    /// Always, in the default. The `CHECK` fails if the bridge does not support
    /// unique positions, and otherwise the default is not overridden.
    fn get_unique_position(&self, _specifics: &EntitySpecifics) -> UniquePosition {
        assert!(
            self.supports_unique_positions(),
            "GetUniquePosition() called without support for unique positions"
        );
        panic!("GetUniquePosition() must be implemented to support unique positions.");
    }

    /// `ResolveConflict`. A deleted remote entity loses to the local data. Any
    /// other remote data wins.
    fn resolve_conflict(&self, _storage_key: &str, remote_data: &EntityData) -> ConflictResolution {
        if remote_data.is_deleted() {
            ConflictResolution::UseLocal
        } else {
            ConflictResolution::UseRemote
        }
    }

    /// `ApplyDisableSyncChanges`. Applies the metadata deletions with no entity
    /// changes. The error is ignored, as in C++.
    fn apply_disable_sync_changes(
        &mut self,
        delete_metadata_change_list: Box<dyn MetadataChangeList>,
    ) {
        let _ = self.apply_incremental_sync_changes(delete_metadata_change_list, Vec::new());
    }

    /// `OnSyncPaused`. Does nothing by default.
    fn on_sync_paused(&mut self) {}

    /// `OnCommitAttemptErrors`. Failed commit items are ignored by default.
    fn on_commit_attempt_errors(&mut self, _error_response_list: &[Self::FailedCommitResponse]) {}

    /// `OnCommitAttemptFailed`. Does not retry on the next cycle by default.
    fn on_commit_attempt_failed(
        &mut self,
        _commit_error: Self::CommitError,
    ) -> CommitAttemptFailedBehavior {
        CommitAttemptFailedBehavior::DontRetryOnNextCycle
    }

    /// `EstimateSyncOverheadMemoryUsage`. Zero by default.
    fn estimate_sync_overhead_memory_usage(&self) -> usize {
        0
    }

    /// `TrimAllSupportedFieldsFromRemoteSpecifics`.
    fn trim_all_supported_fields_from_remote_specifics(
        &self,
        entity_specifics: &EntitySpecifics,
    ) -> EntitySpecifics;

    /// `IsEntityDataValid`.
    fn is_entity_data_valid(&self, entity_data: &EntityData) -> bool;

    /// `change_processor()`: the processor that the bridge owns.
    fn change_processor(&self) -> &Self::ChangeProcessor;

    /// `change_processor()` for a mutable bridge.
    fn change_processor_mut(&mut self) -> &mut Self::ChangeProcessor;
}

/// The part of the C++ constructor `DataTypeSyncBridge::DataTypeSyncBridge`
/// that passes the bridge to its processor: `change_processor_->OnModelStarting(this)`.
///
/// The implementor stores the processor, and the caller runs this once the
/// bridge is in an `Rc<RefCell<_>>`, as the C++ processor keeps a pointer to the
/// bridge, which must outlive it. The processor gets a `Weak` to the bridge.
pub fn model_starting<B>(bridge: &Rc<RefCell<B>>)
where
    B: DataTypeSyncBridge,
    B::ChangeProcessor: DataTypeLocalChangeProcessor<Bridge = RefCell<B>>,
{
    let weak = Rc::downgrade(bridge);
    bridge
        .borrow_mut()
        .change_processor_mut()
        .on_model_starting(weak);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};

    use chromium_base::time::Time;
    use chromium_base::value::List;
    use chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof;
    use chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics;
    use chromium_proto::components::sync::protocol::unique_position::UniquePosition;
    use components_sync_s1::base::client_tag_hash::ClientTagHash;
    use components_sync_s1::base::deletion_origin::DeletionOrigin;
    use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s2::model::metadata_batch::MetadataBatch;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::*;
    use crate::empty_metadata_change_list::EmptyMetadataChangeList;

    /// The controller delegate of the stub processor. Its methods are never
    /// called by the tests of this module.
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

    /// A processor that does nothing and is never asked for anything. The C++
    /// test gives a mock that is not checked.
    #[derive(Default)]
    struct NullProcessor {
        /// The bridge that `on_model_starting` was given.
        bridge: Option<Weak<RefCell<StubBridge>>>,
    }

    impl DataTypeLocalChangeProcessor for NullProcessor {
        type EntityData = EntityData;
        type Bridge = RefCell<StubBridge>;
        type ControllerDelegate = StubControllerDelegate;

        fn put(&mut self, _: &str, _: Box<EntityData>, _: &mut dyn MetadataChangeList) {}
        fn delete(&mut self, _: &str, _: &DeletionOrigin, _: &mut dyn MetadataChangeList) {}
        fn update_storage_key(&mut self, _: &EntityData, _: &str, _: &mut dyn MetadataChangeList) {}
        fn untrack_entity_for_storage_key(&mut self, _: &str) {}
        fn untrack_entity_for_client_tag_hash(&mut self, _: &ClientTagHash) {}
        fn get_all_tracked_storage_keys(&self) -> Vec<String> {
            Vec::new()
        }
        fn is_entity_unsynced(&self, _: &str) -> bool {
            false
        }
        fn get_entity_creation_time(&self, _: &str) -> Time {
            Time::default()
        }
        fn get_entity_modification_time(&self, _: &str) -> Time {
            Time::default()
        }
        fn on_model_starting(&mut self, bridge: Weak<RefCell<StubBridge>>) {
            self.bridge = Some(bridge);
        }
        fn model_ready_to_sync(&mut self, _: Box<MetadataBatch>) {}
        fn is_tracking_metadata(&self) -> bool {
            false
        }
        fn tracked_gaia_id(&self) -> GaiaId {
            GaiaId::default()
        }
        fn tracked_cache_guid(&self) -> String {
            String::new()
        }
        fn report_error(&mut self, _: &ModelError) {}
        fn get_error(&self) -> Option<ModelError> {
            None
        }
        fn get_controller_delegate(&mut self) -> Weak<StubControllerDelegate> {
            Weak::new()
        }
        fn get_possibly_trimmed_remote_specifics(&self, _: &str) -> &EntitySpecifics {
            unreachable!("not used by this test")
        }
        fn unique_position_after(&self, _: &str, _: &ClientTagHash) -> UniquePosition {
            unreachable!("not used by this test")
        }
        fn unique_position_before(&self, _: &str, _: &ClientTagHash) -> UniquePosition {
            unreachable!("not used by this test")
        }
        fn unique_position_between(&self, _: &str, _: &str, _: &ClientTagHash) -> UniquePosition {
            unreachable!("not used by this test")
        }
        fn unique_position_for_initial_entity(&self, _: &ClientTagHash) -> UniquePosition {
            unreachable!("not used by this test")
        }
        fn get_unique_position_for_storage_key(&self, _: &str) -> UniquePosition {
            unreachable!("not used by this test")
        }
        fn get_weak_ptr(this: &Rc<Self>) -> Weak<Self> {
            Rc::downgrade(this)
        }
    }

    /// A bridge with no data. It implements the methods that have no default.
    struct StubBridge {
        processor: NullProcessor,
    }

    /// A batch with no entries.
    struct NoData;

    impl DataBatch for NoData {
        type Entity = EntityData;
        fn has_next(&self) -> bool {
            false
        }
        fn next(&mut self) -> (String, Box<EntityData>) {
            unreachable!("NoData has no entries")
        }
    }

    impl DataTypeSyncBridge for StubBridge {
        type EntityChange = ();
        type CommitError = ();
        type FailedCommitResponse = ();
        type ChangeProcessor = NullProcessor;

        fn create_metadata_change_list(&self) -> Box<dyn MetadataChangeList> {
            Box::new(EmptyMetadataChangeList::new())
        }
        fn merge_full_sync_data(
            &mut self,
            _: Box<dyn MetadataChangeList>,
            _: Vec<()>,
        ) -> Option<ModelError> {
            None
        }
        fn apply_incremental_sync_changes(
            &mut self,
            _: Box<dyn MetadataChangeList>,
            _: Vec<()>,
        ) -> Option<ModelError> {
            None
        }
        fn get_data_for_commit(
            &mut self,
            _: Vec<String>,
        ) -> Box<dyn DataBatch<Entity = EntityData>> {
            Box::new(NoData)
        }
        fn get_all_data_for_debugging(&mut self) -> Box<dyn DataBatch<Entity = EntityData>> {
            Box::new(NoData)
        }
        fn get_client_tag(&self, _: &EntityData) -> String {
            String::new()
        }
        fn get_storage_key(&self, _: &EntityData) -> String {
            String::new()
        }
        fn trim_all_supported_fields_from_remote_specifics(
            &self,
            entity_specifics: &EntitySpecifics,
        ) -> EntitySpecifics {
            entity_specifics.clone()
        }
        fn is_entity_data_valid(&self, _: &EntityData) -> bool {
            true
        }
        fn change_processor(&self) -> &NullProcessor {
            &self.processor
        }
        fn change_processor_mut(&mut self) -> &mut NullProcessor {
            &mut self.processor
        }
    }

    #[test]
    fn model_starting_gives_the_processor_a_weak_bridge() {
        let bridge = Rc::new(RefCell::new(stub_bridge()));
        model_starting(&bridge);
        let weak = bridge.borrow().processor.bridge.clone();
        let upgraded = weak.and_then(|weak| weak.upgrade());
        assert!(upgraded.is_some_and(|upgraded| Rc::ptr_eq(&upgraded, &bridge)));
    }

    fn stub_bridge() -> StubBridge {
        StubBridge {
            processor: NullProcessor::default(),
        }
    }

    /// `specifics.mutable_preference()->set_value("value")`.
    fn set_preference_value(specifics: &mut EntitySpecifics) {
        let preference = PreferenceSpecifics {
            value: Some("value".to_owned()),
            ..PreferenceSpecifics::default()
        };
        specifics.specifics_variant = Some(EntitySpecifics_SpecificsVariantOneof::Preference(
            preference,
        ));
    }

    // ResolveConflicts should return kUseRemote unless the remote data is deleted.
    #[test]
    fn default_conflict_resolution() {
        let bridge = stub_bridge();
        let mut local_data = EntityData::new();
        let mut remote_data = EntityData::new();

        // There is no deleted/deleted case because that's not a conflict.
        set_preference_value(&mut local_data.specifics);
        assert!(!local_data.is_deleted());
        assert!(remote_data.is_deleted());
        assert_eq!(
            bridge.resolve_conflict("", &remote_data),
            ConflictResolution::UseLocal
        );

        set_preference_value(&mut remote_data.specifics);
        assert!(!local_data.is_deleted());
        assert!(!remote_data.is_deleted());
        assert_eq!(
            bridge.resolve_conflict("", &remote_data),
            ConflictResolution::UseRemote
        );

        local_data.specifics = EntitySpecifics::default();
        assert!(local_data.is_deleted());
        assert!(!remote_data.is_deleted());
        assert_eq!(
            bridge.resolve_conflict("", &remote_data),
            ConflictResolution::UseRemote
        );
    }
}
