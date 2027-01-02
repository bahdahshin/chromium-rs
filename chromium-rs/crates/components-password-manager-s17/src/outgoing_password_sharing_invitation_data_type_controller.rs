// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_data_type_controller.{h,cc}`.
//!
//! The controller is a [`DataTypeController`] of `components-sync-s9`. Its
//! delegates are [`ForwardingDelegate`]s to the delegate of the password sender,
//! as `CreateDelegateFromPasswordSenderService` builds them. The sync service and
//! the policy are the traits of the incoming controller.
//!
//! The sender's controller delegate is the marker type of
//! `components-password-manager-s4`, which is not the sync delegate. The
//! constructor therefore takes a delegate with the real activation response, and
//! the embedder provides it, as for the incoming controller.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_sync_base_2::data_type::DataType;
use components_sync_s9::data_type_controller::{
    DataTypeController, Delegate, DelegateRef, PreconditionContext, PreconditionState,
};

use crate::incoming_password_sharing_invitation_data_type_controller::{
    ControllerSyncService, ForwardingDelegate, PasswordSharingEnabledPolicy,
};

/// `OutgoingPasswordSharingInvitationDataTypeController`.
pub struct OutgoingPasswordSharingInvitationDataTypeController<
    S: ControllerSyncService + ?Sized,
    P: ?Sized + 'static,
> {
    /// The base class `syncer::DataTypeController`.
    base: DataTypeController<P>,
    /// `sync_service_`.
    sync_service: Rc<RefCell<S>>,
    /// `password_sharing_enabled_policy_`.
    password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
}

impl<S: ControllerSyncService + ?Sized, P: ?Sized + 'static>
    OutgoingPasswordSharingInvitationDataTypeController<S, P>
{
    /// The constructor. `password_sender_delegate` is the delegate of the
    /// password sender: both sync modes forward to it. The embedder calls
    /// [`Self::on_password_sharing_enabled_policy_changed`] when the policy
    /// preference changes.
    pub fn new(
        sync_service: Rc<RefCell<S>>,
        password_sender_delegate: Weak<RefCell<Delegate<P>>>,
        password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
    ) -> Self {
        let delegate_for_full_sync_mode: DelegateRef<P> = Rc::new(RefCell::new(
            ForwardingDelegate::new(Weak::clone(&password_sender_delegate)),
        ));
        let delegate_for_transport_mode: DelegateRef<P> = Rc::new(RefCell::new(
            ForwardingDelegate::new(password_sender_delegate),
        ));
        Self {
            base: DataTypeController::new(
                DataType::OutgoingPasswordSharingInvitation,
                delegate_for_full_sync_mode,
                Some(delegate_for_transport_mode),
                None,
            ),
            sync_service,
            password_sharing_enabled_policy,
        }
    }

    /// `type()`.
    pub fn data_type(&self) -> DataType {
        self.base.data_type()
    }

    /// `GetPreconditionState`: the controller must stop and clear the data while
    /// the policy disables password sharing, and the preconditions are met
    /// otherwise.
    pub fn get_precondition_state(&self, _context: &PreconditionContext) -> PreconditionState {
        if !self.password_sharing_enabled_policy.get_value() {
            return PreconditionState::MustStopAndClearData;
        }
        PreconditionState::PreconditionsMet
    }

    /// `OnPasswordSharingEnabledPolicyChanged`:
    /// `sync_service_->DataTypePreconditionChanged(type())`.
    pub fn on_password_sharing_enabled_policy_changed(&self) {
        self.sync_service
            .borrow_mut()
            .data_type_precondition_changed(self.data_type());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use chromium_base::value::List;
    use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
    use components_sync_s1::base::sync_mode::SyncMode;
    use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
    use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
    use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
    use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
    use components_sync_s6::service::sync_service::DataTypeDownloadStatus;
    use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

    /// A sync service that records the type of each precondition change.
    #[derive(Default)]
    struct FakeSync {
        changed: Vec<DataType>,
    }

    impl ControllerSyncService for FakeSync {
        fn get_download_status_for(&self, _data_type: DataType) -> DataTypeDownloadStatus {
            DataTypeDownloadStatus::Error
        }

        fn data_type_precondition_changed(&mut self, data_type: DataType) {
            self.changed.push(data_type);
        }
    }

    /// The value of the policy preference.
    struct FakePolicy(bool);

    impl PasswordSharingEnabledPolicy for FakePolicy {
        fn get_value(&self) -> bool {
            self.0
        }
    }

    /// The processor type of the activation responses in these tests.
    struct TestProcessor;

    /// A sender delegate that counts the calls of `clear_metadata_if_stopped`.
    struct CountingDelegate {
        clears: Rc<Cell<usize>>,
    }

    impl DataTypeControllerDelegate for CountingDelegate {
        type ActivationResponse = DataTypeActivationResponse<TestProcessor>;

        fn on_sync_starting(
            &mut self,
            _request: &DataTypeActivationRequest,
            _callback: Box<dyn FnOnce(Box<Self::ActivationResponse>)>,
        ) {
        }

        fn on_sync_stopping(&mut self, _metadata_fate: SyncStopMetadataFate) {}

        fn get_unsynced_data_count(&mut self, _callback: Box<dyn FnOnce(usize)>) {}

        fn get_all_nodes_for_debugging(&mut self, _callback: Box<dyn FnOnce(List)>) {}

        fn get_type_entities_count_for_debugging(
            &self,
            _callback: Box<dyn FnOnce(&TypeEntitiesCount)>,
        ) {
        }

        fn record_memory_usage_and_counts_histograms(&mut self) {}

        fn clear_metadata_if_stopped(&mut self) {
            self.clears.set(self.clears.get() + 1);
        }

        fn report_bridge_error_for_test(&mut self) {}
    }

    fn context() -> PreconditionContext {
        PreconditionContext {
            account_managed_status: AccountManagedStatusFinderOutcome::ConsumerGmail,
        }
    }

    /// Builds a controller whose sender delegate is already gone, so its
    /// forwarded calls do nothing. The forwarding test keeps its own delegate.
    fn controller(
        policy: bool,
    ) -> (
        OutgoingPasswordSharingInvitationDataTypeController<FakeSync, TestProcessor>,
        Rc<RefCell<FakeSync>>,
    ) {
        let sync = Rc::new(RefCell::new(FakeSync::default()));
        let sender: Rc<
            RefCell<
                dyn DataTypeControllerDelegate<
                    ActivationResponse = DataTypeActivationResponse<TestProcessor>,
                >,
            >,
        > = Rc::new(RefCell::new(CountingDelegate {
            clears: Rc::new(Cell::new(0)),
        }));
        let weak = Rc::downgrade(&sender);
        drop(sender);
        let controller = OutgoingPasswordSharingInvitationDataTypeController::new(
            Rc::clone(&sync),
            weak,
            Box::new(FakePolicy(policy)),
        );
        (controller, sync)
    }

    #[test]
    fn data_type_is_outgoing_invitation() {
        let (controller, _) = controller(true);
        assert_eq!(
            controller.data_type(),
            DataType::OutgoingPasswordSharingInvitation
        );
    }

    #[test]
    fn both_sync_modes_have_a_delegate_that_forwards_to_the_sender() {
        let sync = Rc::new(RefCell::new(FakeSync::default()));
        let clears = Rc::new(Cell::new(0));
        let sender: Rc<
            RefCell<
                dyn DataTypeControllerDelegate<
                    ActivationResponse = DataTypeActivationResponse<TestProcessor>,
                >,
            >,
        > = Rc::new(RefCell::new(CountingDelegate {
            clears: Rc::clone(&clears),
        }));
        let controller = OutgoingPasswordSharingInvitationDataTypeController::new(
            sync,
            Rc::downgrade(&sender),
            Box::new(FakePolicy(true)),
        );
        let full = controller
            .base
            .get_delegate_for_testing(SyncMode::Full)
            .expect("the full sync mode has a delegate");
        let transport = controller
            .base
            .get_delegate_for_testing(SyncMode::TransportOnly)
            .expect("the transport-only mode has a delegate");
        full.borrow_mut().clear_metadata_if_stopped();
        assert_eq!(clears.get(), 1);
        transport.borrow_mut().clear_metadata_if_stopped();
        assert_eq!(clears.get(), 2);
    }

    #[test]
    fn precondition_depends_only_on_the_policy() {
        let (disabled, _) = controller(false);
        assert_eq!(
            disabled.get_precondition_state(&context()),
            PreconditionState::MustStopAndClearData
        );
        // The passwords download status does not matter for the outgoing type.
        let (enabled, _) = controller(true);
        assert_eq!(
            enabled.get_precondition_state(&context()),
            PreconditionState::PreconditionsMet
        );
    }

    #[test]
    fn policy_changed_notifies_the_sync_service() {
        let (controller, sync) = controller(true);
        controller.on_password_sharing_enabled_policy_changed();
        assert_eq!(
            sync.borrow().changed,
            vec![DataType::OutgoingPasswordSharingInvitation]
        );
    }
}
