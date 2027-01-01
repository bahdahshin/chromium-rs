// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_data_type_controller.{h,cc}`.
//!
//! The controller's own logic: the precondition state and the policy callback.
//! The base class `syncer::DataTypeController` and its delegates are wired by
//! the embedder, as in
//! [`incoming_password_sharing_invitation_data_type_controller`](crate::incoming_password_sharing_invitation_data_type_controller).

use std::cell::RefCell;
use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_sync_s9::data_type_controller::{PreconditionContext, PreconditionState};

use crate::incoming_password_sharing_invitation_data_type_controller::{
    ControllerSyncService, PasswordSharingEnabledPolicy,
};

/// `OutgoingPasswordSharingInvitationDataTypeController`.
pub struct OutgoingPasswordSharingInvitationDataTypeController<S: ControllerSyncService + ?Sized> {
    /// `sync_service_`.
    sync_service: Rc<RefCell<S>>,
    /// `password_sharing_enabled_policy_`.
    password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
}

impl<S: ControllerSyncService + ?Sized> OutgoingPasswordSharingInvitationDataTypeController<S> {
    /// The constructor. The embedder calls
    /// [`Self::on_password_sharing_enabled_policy_changed`] when the policy
    /// preference changes.
    pub fn new(
        sync_service: Rc<RefCell<S>>,
        password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
    ) -> Self {
        Self {
            sync_service,
            password_sharing_enabled_policy,
        }
    }

    /// `type()`.
    pub fn data_type(&self) -> DataType {
        DataType::OutgoingPasswordSharingInvitation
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
    use super::*;
    use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
    use components_sync_s6::service::sync_service::DataTypeDownloadStatus;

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

    fn context() -> PreconditionContext {
        PreconditionContext {
            account_managed_status: AccountManagedStatusFinderOutcome::ConsumerGmail,
        }
    }

    fn controller(
        policy: bool,
    ) -> (
        OutgoingPasswordSharingInvitationDataTypeController<FakeSync>,
        Rc<RefCell<FakeSync>>,
    ) {
        let sync = Rc::new(RefCell::new(FakeSync::default()));
        let controller = OutgoingPasswordSharingInvitationDataTypeController::new(
            Rc::clone(&sync),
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
