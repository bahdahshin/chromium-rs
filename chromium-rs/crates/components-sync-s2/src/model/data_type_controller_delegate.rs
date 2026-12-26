// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_controller_delegate.h` and `.cc`.
//!
//! The C++ `DataTypeActivationResponse` is not in this slice. The trait takes
//! it as the associated type `ActivationResponse`.

use std::rc::{Rc, Weak};

use chromium_base::value::List;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;

use super::data_type_activation_request::DataTypeActivationRequest;

/// `DataTypeControllerDelegate`: the communication of a `DataTypeController`
/// with a data type. The implementations live on the model sequence. There is
/// often a proxy on the UI thread for the controller.
pub trait DataTypeControllerDelegate {
    /// `DataTypeActivationResponse`.
    type ActivationResponse;

    /// Gathers the information that the processor needs before it can be
    /// connected to a sync worker. Once the metadata is loaded, `callback` gets
    /// the information.
    fn on_sync_starting(
        &mut self,
        request: &DataTypeActivationRequest,
        callback: Box<dyn FnOnce(Box<Self::ActivationResponse>)>,
    );

    /// Indicates that sync no longer does anything for this data type. This
    /// severs the ties to the sync thread, and depending on `metadata_fate`
    /// deletes the local sync metadata.
    fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate);

    /// Gives the number of unsynced local changes, which are waiting to be
    /// committed. May be called at any time. If the model is not loaded yet or
    /// is in an error state, this is typically 0.
    fn get_unsynced_data_count(&mut self, callback: Box<dyn FnOnce(usize)>);

    /// Gives all the nodes of the type, for the sync node browser of
    /// chrome://sync-internals. The C++ `base::ListValue` is a `List` here.
    fn get_all_nodes_for_debugging(&mut self, callback: Box<dyn FnOnce(List)>);

    /// Gives the `TypeEntitiesCount` of the type, for chrome://sync-internals.
    fn get_type_entities_count_for_debugging(&self, callback: Box<dyn FnOnce(&TypeEntitiesCount)>);

    /// Records the entity count and the estimated memory usage of the type.
    fn record_memory_usage_and_counts_histograms(&mut self);

    /// Clears the metadata if the model is stopped.
    fn clear_metadata_if_stopped(&mut self);

    /// Simulates a model error from the bridge.
    fn report_bridge_error_for_test(&mut self);
}

/// `DataTypeControllerDelegate::GetWeakPtr`. The C++ base class uses a
/// `WeakPtrFactory`. Here the delegate is owned by an `Rc`, and the weak pointer
/// is a `Weak` of that `Rc`.
pub fn get_weak_ptr<T: DataTypeControllerDelegate + ?Sized>(this: &Rc<T>) -> Weak<T> {
    Rc::downgrade(this)
}
