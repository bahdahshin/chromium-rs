// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/forwarding_data_type_controller_delegate.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_base::value::List;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;

/// A delegate that forwards each call to another delegate, with no task posting.
/// It is useful when an API takes ownership, while the caller keeps the
/// implementation and can guarantee its lifetime.
///
/// The other delegate is held weakly, because it may be destroyed just before
/// this object. A call to a delegate that is gone, or that was never set, does
/// nothing. A call made while the other delegate is already borrowed panics,
/// because each forwarded call holds the borrow for its whole duration. The C++
/// code has no such check.
pub struct ForwardingDataTypeControllerDelegate<D: DataTypeControllerDelegate> {
    other: Option<Weak<RefCell<D>>>,
}

impl<D: DataTypeControllerDelegate> ForwardingDataTypeControllerDelegate<D> {
    /// Creates a forwarder to `other`. `None` is for tests only.
    pub fn new(other: Option<Weak<RefCell<D>>>) -> Self {
        Self { other }
    }

    /// The other delegate, if it is still alive.
    fn other(&self) -> Option<std::rc::Rc<RefCell<D>>> {
        self.other.as_ref().and_then(Weak::upgrade)
    }
}

impl<D: DataTypeControllerDelegate> DataTypeControllerDelegate
    for ForwardingDataTypeControllerDelegate<D>
{
    type ActivationResponse = D::ActivationResponse;

    fn on_sync_starting(
        &mut self,
        request: &DataTypeActivationRequest,
        callback: Box<dyn FnOnce(Box<Self::ActivationResponse>)>,
    ) {
        if let Some(other) = self.other() {
            other.borrow_mut().on_sync_starting(request, callback);
        }
    }

    fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate) {
        if let Some(other) = self.other() {
            other.borrow_mut().on_sync_stopping(metadata_fate);
        }
    }

    fn get_unsynced_data_count(&mut self, callback: Box<dyn FnOnce(usize)>) {
        if let Some(other) = self.other() {
            other.borrow_mut().get_unsynced_data_count(callback);
        }
    }

    fn get_all_nodes_for_debugging(&mut self, callback: Box<dyn FnOnce(List)>) {
        if let Some(other) = self.other() {
            other.borrow_mut().get_all_nodes_for_debugging(callback);
        }
    }

    fn get_type_entities_count_for_debugging(&self, callback: Box<dyn FnOnce(&TypeEntitiesCount)>) {
        if let Some(other) = self.other() {
            other
                .borrow()
                .get_type_entities_count_for_debugging(callback);
        }
    }

    fn record_memory_usage_and_counts_histograms(&mut self) {
        if let Some(other) = self.other() {
            other
                .borrow_mut()
                .record_memory_usage_and_counts_histograms();
        }
    }

    fn clear_metadata_if_stopped(&mut self) {
        if let Some(other) = self.other() {
            other.borrow_mut().clear_metadata_if_stopped();
        }
    }

    fn report_bridge_error_for_test(&mut self) {
        if let Some(other) = self.other() {
            other.borrow_mut().report_bridge_error_for_test();
        }
    }
}
