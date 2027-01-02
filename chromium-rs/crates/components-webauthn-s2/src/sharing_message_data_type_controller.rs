// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_message_data_type_controller.{h,cc}`.
//!
//! `SharingMessageDataTypeController` is the `DataTypeController` of the sharing
//! messages. The C++ class derives from `syncer::DataTypeController` and
//! overrides `Stop`. Here the base is the `DataTypeController` of
//! `components-sync-s9`, which this type holds and dereferences to. Its `stop`
//! is the override: a caller that stops the controller through this type gets
//! the override. A caller that holds only the base reaches the base `stop`.

use std::ops::Deref;

use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s9::data_type_controller::{DataTypeController, DelegateRef, StopCallback};

/// The controller of the sharing messages (`SharingMessageDataTypeController`).
pub struct SharingMessageDataTypeController<P: ?Sized> {
    base: DataTypeController<P>,
}

impl<P: ?Sized + 'static> SharingMessageDataTypeController<P> {
    /// Creates the controller for the sharing messages, with the delegates of the
    /// full sync mode and of the transport mode. Both are required.
    pub fn new(
        delegate_for_full_sync_mode: DelegateRef<P>,
        delegate_for_transport_mode: DelegateRef<P>,
    ) -> Self {
        Self {
            base: DataTypeController::new(
                DataType::SharingMessage,
                delegate_for_full_sync_mode,
                Some(delegate_for_transport_mode),
                None,
            ),
        }
    }

    /// `Stop`. The sync metadata is cleared whatever `_metadata_fate` is, also
    /// when sync gets paused. The bridge uses the metadata of the processor to
    /// decide whether sharing messages can be sent, and they cannot be sent while
    /// sync is paused. `callback` runs when the stop is complete.
    pub fn stop(&self, _metadata_fate: SyncStopMetadataFate, callback: StopCallback) {
        debug_assert!(self.base.called_on_valid_sequence());
        self.base
            .stop(SyncStopMetadataFate::ClearMetadata, callback);
    }
}

impl<P: ?Sized> Deref for SharingMessageDataTypeController<P> {
    type Target = DataTypeController<P>;

    fn deref(&self) -> &DataTypeController<P> {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::value::List;
    use components_sync_base_2::data_type::DataType;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

    use super::*;

    /// Records what the controller tells its delegate. The sharing messages
    /// never start in these tests, so no activation is requested.
    #[derive(Default)]
    struct FakeDelegate {
        clear_metadata_calls: usize,
        stopping_fates: Vec<SyncStopMetadataFate>,
    }

    impl DataTypeControllerDelegate for FakeDelegate {
        type ActivationResponse = DataTypeActivationResponse<()>;

        fn on_sync_starting(
            &mut self,
            _request: &DataTypeActivationRequest,
            _callback: Box<dyn FnOnce(Box<Self::ActivationResponse>)>,
        ) {
        }

        fn on_sync_stopping(&mut self, metadata_fate: SyncStopMetadataFate) {
            self.stopping_fates.push(metadata_fate);
        }

        fn get_unsynced_data_count(&mut self, callback: Box<dyn FnOnce(usize)>) {
            callback(0);
        }

        fn get_all_nodes_for_debugging(&mut self, callback: Box<dyn FnOnce(List)>) {
            callback(List::new());
        }

        fn get_type_entities_count_for_debugging(
            &self,
            callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
        ) {
            callback(&TypeEntitiesCount::new(DataType::SharingMessage));
        }

        fn record_memory_usage_and_counts_histograms(&mut self) {}

        fn clear_metadata_if_stopped(&mut self) {
            self.clear_metadata_calls += 1;
        }

        fn report_bridge_error_for_test(&mut self) {}
    }

    #[test]
    fn has_the_sharing_message_type() {
        let delegate: DelegateRef<()> = Rc::new(RefCell::new(FakeDelegate::default()));
        let controller =
            SharingMessageDataTypeController::new(Rc::clone(&delegate), Rc::clone(&delegate));
        assert_eq!(controller.data_type(), DataType::SharingMessage);
    }

    #[test]
    fn stop_clears_the_metadata_whatever_the_fate() {
        // One delegate for each sync mode, as the C++ fixture has.
        let full_mode = Rc::new(RefCell::new(FakeDelegate::default()));
        let transport_mode = Rc::new(RefCell::new(FakeDelegate::default()));
        let full_mode_ref: DelegateRef<()> = full_mode.clone();
        let transport_mode_ref: DelegateRef<()> = transport_mode.clone();
        let controller = SharingMessageDataTypeController::new(full_mode_ref, transport_mode_ref);

        let completed = Rc::new(Cell::new(0));
        let flag = Rc::clone(&completed);
        controller.stop(
            SyncStopMetadataFate::KeepMetadata,
            Box::new(move || flag.set(flag.get() + 1)),
        );

        // The controller is not running, so the stop completes at once. Each
        // delegate clears the metadata, and neither is told to keep it.
        assert_eq!(completed.get(), 1);
        for delegate in [&full_mode, &transport_mode] {
            assert_eq!(delegate.borrow().clear_metadata_calls, 1);
            assert!(delegate.borrow().stopping_fates.is_empty());
        }
    }
}
