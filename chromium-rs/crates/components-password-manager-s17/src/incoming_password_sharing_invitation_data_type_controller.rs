// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_data_type_controller.{h,cc}`.
//!
//! The controller's own logic: the precondition state, the sync observer
//! callbacks and the policy callback. The sync service is the trait
//! `SyncService` of `components-sync-s6`, and the policy value is the trait
//! [`PasswordSharingEnabledPolicy`], which the embedder implements for the
//! `kPasswordSharingEnabled` preference.
//!
//! The base class `syncer::DataTypeController` and its two delegates are not
//! part of this module. The delegates come from the receiver service through
//! `PasswordReceiverService::get_controller_delegate`, which has the activation
//! response `()`, while `components-sync-s9`'s `DataTypeController` needs
//! `DataTypeActivationResponse<P>`. The embedder wires that adapter.

use std::cell::RefCell;
use std::rc::Rc;

use components_sync_base_2::data_type::DataType;
use components_sync_s6::service::sync_service::{DataTypeDownloadStatus, SyncService};
use components_sync_s9::data_type_controller::{PreconditionContext, PreconditionState};

/// The value of `prefs::kPasswordSharingEnabled`, as the `BooleanPrefMember` of
/// the controller reads it with `GetValue()`.
pub trait PasswordSharingEnabledPolicy {
    /// `BooleanPrefMember::GetValue()`.
    fn get_value(&self) -> bool;
}

/// The calls of the sync service that the controllers make:
/// `GetDownloadStatusFor` and `DataTypePreconditionChanged`. Every
/// `SyncService` has them, and a test can implement this trait alone.
pub trait ControllerSyncService {
    /// `SyncService::GetDownloadStatusFor`.
    fn get_download_status_for(&self, data_type: DataType) -> DataTypeDownloadStatus;

    /// `SyncService::DataTypePreconditionChanged`.
    fn data_type_precondition_changed(&mut self, data_type: DataType);
}

impl<S: SyncService + ?Sized> ControllerSyncService for S {
    fn get_download_status_for(&self, data_type: DataType) -> DataTypeDownloadStatus {
        SyncService::get_download_status_for(self, data_type)
    }

    fn data_type_precondition_changed(&mut self, data_type: DataType) {
        SyncService::data_type_precondition_changed(self, data_type);
    }
}

/// `IncomingPasswordSharingInvitationDataTypeController`.
pub struct IncomingPasswordSharingInvitationDataTypeController<S: ControllerSyncService + ?Sized> {
    /// `sync_service_`.
    sync_service: Rc<RefCell<S>>,
    /// `password_sharing_enabled_policy_`.
    password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
}

impl<S: ControllerSyncService + ?Sized> IncomingPasswordSharingInvitationDataTypeController<S> {
    /// The constructor. The embedder calls [`Self::on_state_changed`] for each
    /// `SyncServiceObserver::OnStateChanged` of the sync service, and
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
        DataType::IncomingPasswordSharingInvitation
    }

    /// `GetPreconditionState`. The policy is checked first. Then the controller
    /// stops and clears the data if the passwords had a download error, which
    /// is checked with `GetDownloadStatusFor` and not with the active types,
    /// since those are empty during the configuration at startup.
    pub fn get_precondition_state(&self, _context: &PreconditionContext) -> PreconditionState {
        if !self.password_sharing_enabled_policy.get_value() {
            return PreconditionState::MustStopAndClearData;
        }
        let status = self
            .sync_service
            .borrow()
            .get_download_status_for(DataType::Passwords);
        if status == DataTypeDownloadStatus::Error {
            return PreconditionState::MustStopAndClearData;
        }
        PreconditionState::PreconditionsMet
    }

    /// `SyncServiceObserver::OnStateChanged`: `sync_service_->DataTypePreconditionChanged(type())`.
    pub fn on_state_changed(&self) {
        self.sync_service
            .borrow_mut()
            .data_type_precondition_changed(self.data_type());
    }

    /// `SyncServiceObserver::OnSyncShutdown`. Nothing is done, since the
    /// controller is destroyed right after it.
    pub fn on_sync_shutdown(&self) {}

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

    /// A sync service that reports the download status of the passwords and
    /// records the type of each precondition change.
    struct FakeSync {
        passwords_status: DataTypeDownloadStatus,
        changed: Vec<DataType>,
    }

    impl ControllerSyncService for FakeSync {
        fn get_download_status_for(&self, data_type: DataType) -> DataTypeDownloadStatus {
            assert_eq!(data_type, DataType::Passwords);
            self.passwords_status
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
        passwords_status: DataTypeDownloadStatus,
    ) -> (
        IncomingPasswordSharingInvitationDataTypeController<FakeSync>,
        Rc<RefCell<FakeSync>>,
    ) {
        let sync = Rc::new(RefCell::new(FakeSync {
            passwords_status,
            changed: Vec::new(),
        }));
        let controller = IncomingPasswordSharingInvitationDataTypeController::new(
            Rc::clone(&sync),
            Box::new(FakePolicy(policy)),
        );
        (controller, sync)
    }

    #[test]
    fn data_type_is_incoming_invitation() {
        let (controller, _) = controller(true, DataTypeDownloadStatus::UpToDate);
        assert_eq!(
            controller.data_type(),
            DataType::IncomingPasswordSharingInvitation
        );
    }

    #[test]
    fn precondition_must_stop_and_clear_when_policy_disables_sharing() {
        let (controller, _) = controller(false, DataTypeDownloadStatus::UpToDate);
        assert_eq!(
            controller.get_precondition_state(&context()),
            PreconditionState::MustStopAndClearData
        );
    }

    #[test]
    fn precondition_must_stop_and_clear_on_passwords_download_error() {
        let (controller, _) = controller(true, DataTypeDownloadStatus::Error);
        assert_eq!(
            controller.get_precondition_state(&context()),
            PreconditionState::MustStopAndClearData
        );
    }

    #[test]
    fn precondition_met_when_policy_allows_and_download_is_fine() {
        for status in [
            DataTypeDownloadStatus::WaitingForUpdates,
            DataTypeDownloadStatus::UpToDate,
        ] {
            let (controller, _) = controller(true, status);
            assert_eq!(
                controller.get_precondition_state(&context()),
                PreconditionState::PreconditionsMet
            );
        }
    }

    #[test]
    fn state_changed_and_policy_changed_notify_the_sync_service() {
        let (controller, sync) = controller(true, DataTypeDownloadStatus::UpToDate);
        controller.on_state_changed();
        controller.on_password_sharing_enabled_policy_changed();
        controller.on_sync_shutdown();
        assert_eq!(
            sync.borrow().changed,
            vec![
                DataType::IncomingPasswordSharingInvitation,
                DataType::IncomingPasswordSharingInvitation
            ]
        );
    }
}
