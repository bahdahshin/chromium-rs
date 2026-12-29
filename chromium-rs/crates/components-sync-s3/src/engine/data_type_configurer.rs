// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_configurer.h` and `.cc`.

use chromium_base::value::List;
use components_sync_base_2::data_type::{DataType, DataTypeSet};
use components_sync_s1::engine::configure_reason::ConfigureReason;

/// `DataTypeConfigurer::AllNodesCallback`.
pub type AllNodesCallback = Box<dyn FnOnce(List)>;

/// `DataTypeConfigurer::ConfigureParams`: the options of
/// [`DataTypeConfigurer::configure_data_types`].
pub struct ConfigureParams {
    pub reason: ConfigureReason,
    pub to_download: DataTypeSet,
    /// Called with the types that succeeded and the types that failed.
    pub ready_task: Option<Box<dyn FnOnce(DataTypeSet, DataTypeSet)>>,
    /// Whether full sync (or sync the feature) is enabled.
    pub is_sync_feature_enabled: bool,
}

impl Default for ConfigureParams {
    fn default() -> Self {
        Self {
            reason: ConfigureReason::Unknown,
            to_download: DataTypeSet::default(),
            ready_task: None,
            is_sync_feature_enabled: false,
        }
    }
}

/// `DataTypeConfigurer`.
pub trait DataTypeConfigurer {
    /// `DataTypeActivationResponse`: the response that connects a type. The
    /// class is not in any crate yet, so the caller names it.
    type DataTypeActivationResponse;

    /// `ConfigureDataTypes`: changes the set of types that are being synced.
    fn configure_data_types(&mut self, params: ConfigureParams);

    /// `ConnectDataType`: the engine propagates changes between the server and
    /// the processor of `data_type`. Must be called before the initial download
    /// of the type is requested with [`DataTypeConfigurer::configure_data_types`].
    fn connect_data_type(
        &mut self,
        data_type: DataType,
        activation_response: Box<Self::DataTypeActivationResponse>,
    );

    /// `DisconnectDataType`: stops propagating changes for `data_type`. A no-op
    /// if the type is not connected.
    fn disconnect_data_type(&mut self, data_type: DataType);

    /// `ClearNigoriDataForMigration`: NIGORI data is cleared and downloaded
    /// again. NIGORI has no controller outside the sync engine.
    fn clear_nigori_data_for_migration(&mut self);

    /// `RecordNigoriMemoryUsageAndCountsHistograms`.
    fn record_nigori_memory_usage_and_counts_histograms(&mut self);

    /// `GetNigoriNodeForDebugging`: calls `callback` with a list that represents
    /// the Nigori node.
    fn get_nigori_node_for_debugging(&mut self, callback: AllNodesCallback);
}
