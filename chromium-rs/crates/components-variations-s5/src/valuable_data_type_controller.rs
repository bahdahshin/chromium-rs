// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/webdata/valuables/valuable_data_type_controller.{h,cc}`.
//!
//! The C++ class derives from `syncer::DataTypeController`. Here it holds one
//! and overrides `load_models` and `stop` by delegating to it.

use std::cell::Cell;

use components_sync_s1::base::sync_mode::SyncMode;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s2::service::configure_context::ConfigureContext;
use components_sync_s9::data_type_controller::{
    DataTypeController, ModelLoadCallback, StopCallback,
};

use components_sync_base_2::data_type::DataType;

/// Manages the startup and shutdown of Valuables. It clears the data when sync
/// is paused in transport mode.
pub struct AutofillValuableDataTypeController<P: ?Sized + 'static> {
    base: DataTypeController<P>,
    /// The sync mode of the last `load_models` call. Kept as in C++, where it
    /// is not read.
    sync_mode: Cell<SyncMode>,
}

impl<P: ?Sized + 'static> AutofillValuableDataTypeController<P> {
    /// Creates the controller for `data_type`, with the delegates of the full
    /// sync mode and of the transport mode.
    pub fn new(
        data_type: DataType,
        delegate_for_full_sync_mode: components_sync_s9::data_type_controller::DelegateRef<P>,
        delegate_for_transport_mode: components_sync_s9::data_type_controller::DelegateRef<P>,
    ) -> Self {
        Self {
            base: DataTypeController::new(
                data_type,
                delegate_for_full_sync_mode,
                Some(delegate_for_transport_mode),
                None,
            ),
            sync_mode: Cell::new(SyncMode::Full),
        }
    }

    /// The underlying controller.
    pub fn base(&self) -> &DataTypeController<P> {
        &self.base
    }

    /// `LoadModels`: records the sync mode, and loads the models with the
    /// configure context as given.
    pub fn load_models(
        &self,
        configure_context: &ConfigureContext,
        model_load_callback: ModelLoadCallback,
    ) {
        self.sync_mode.set(configure_context.sync_mode);
        self.base
            .load_models(configure_context, model_load_callback);
    }

    /// `Stop`: clears the metadata whatever `fate` is, because the Valuables
    /// data is cleared even when sync is stopped only temporarily.
    pub fn stop(&self, _fate: SyncStopMetadataFate, callback: StopCallback) {
        self.base
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
    }
}
