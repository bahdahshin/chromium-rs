// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/nigori/nigori_local_change_processor.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s2::model::model_error::ModelError;

use super::nigori_sync_bridge::NigoriSyncBridge;

/// `NigoriMetadataBatch`: the metadata and the data type state that the Nigori
/// model persists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NigoriMetadataBatch {
    pub data_type_state: DataTypeState,
    pub entity_metadata: Option<EntityMetadata>,
}

/// `NigoriLocalChangeProcessor`: sends the local changes of the Nigori entity.
pub trait NigoriLocalChangeProcessor {
    /// `EntityData`: the entity that [`NigoriLocalChangeProcessor::put`] takes.
    /// The class is not in any crate yet, so the caller names it.
    type EntityData;
    /// `DataTypeControllerDelegate::ActivationResponse` of the delegate that
    /// [`NigoriLocalChangeProcessor::get_controller_delegate`] returns.
    type ActivationResponse;

    /// `ModelReadyToSync`: called as soon as the Nigori model initializes, before
    /// any [`NigoriLocalChangeProcessor::put`]. `bridge` is the bridge that
    /// receives the sync changes.
    fn model_ready_to_sync(
        &mut self,
        bridge: &mut dyn NigoriSyncBridge<EntityData = Self::EntityData>,
        nigori_metadata: NigoriMetadataBatch,
    );

    /// `Put`: informs the processor of a new or updated Nigori entity.
    fn put(&mut self, entity_data: Box<Self::EntityData>);

    /// `IsEntityUnsynced`: whether the Nigori entity has local changes. A commit
    /// may or may not be in progress.
    fn is_entity_unsynced(&mut self) -> bool;

    /// `GetMetadata`: the entity metadata and the data type state, for the model
    /// to persist.
    fn get_metadata(&mut self) -> NigoriMetadataBatch;

    /// `ReportError`: reports a model error to sync. Sync is disabled, usually
    /// until the next restart, and outstanding callbacks are not expected to run.
    fn report_error(&mut self, error: &ModelError);

    /// `GetControllerDelegate`: the delegate of the controller.
    fn get_controller_delegate(
        &mut self,
    ) -> Weak<RefCell<dyn DataTypeControllerDelegate<ActivationResponse = Self::ActivationResponse>>>;

    /// `IsTrackingMetadata`: whether the metadata is up to date. If it is not,
    /// and [`NigoriLocalChangeProcessor::model_ready_to_sync`] has run, `put`
    /// and the deletes do nothing.
    fn is_tracking_metadata(&mut self) -> bool;
}
