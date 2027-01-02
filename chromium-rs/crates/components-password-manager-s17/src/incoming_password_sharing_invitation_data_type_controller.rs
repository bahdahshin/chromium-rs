// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_data_type_controller.{h,cc}`.
//!
//! The controller is a [`DataTypeController`] of `components-sync-s9`. Its
//! delegates are [`ForwardingDelegate`]s to the delegate of the password
//! receiver, as `CreateDelegateFromPasswordReceiverService` builds them. The
//! sync service is the trait [`ControllerSyncService`], and the policy value is
//! the trait [`PasswordSharingEnabledPolicy`], which the embedder implements for
//! the `kPasswordSharingEnabled` preference.
//!
//! The C++ `SyncServiceObserver` and `PrefMember` callbacks are the methods
//! [`IncomingPasswordSharingInvitationDataTypeController::on_state_changed`],
//! [`IncomingPasswordSharingInvitationDataTypeController::on_sync_shutdown`] and
//! [`IncomingPasswordSharingInvitationDataTypeController::on_password_sharing_enabled_policy_changed`],
//! which the embedder calls.
//!
//! The receiver's controller delegate has the activation response `()`, while
//! the base class needs `DataTypeActivationResponse<P>`. The constructor takes a
//! delegate with the real response, and the embedder provides it.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::value::List;
use components_sync_base_2::data_type::DataType;
use components_sync_s1::base::sync_stop_metadata_fate::SyncStopMetadataFate;
use components_sync_s1::model::type_entities_count::TypeEntitiesCount;
use components_sync_s2::model::data_type_activation_request::DataTypeActivationRequest;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;
use components_sync_s6::service::sync_service::{DataTypeDownloadStatus, SyncService};
use components_sync_s9::data_type_controller::{
    DataTypeController, Delegate, DelegateRef, PreconditionContext, PreconditionState,
};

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

/// The delegate that `CreateDelegateFromPasswordReceiverService` and
/// `CreateDelegateFromPasswordSenderService` give to the base class: it forwards
/// every call to the other delegate, which is held weakly. A call to a delegate
/// that is gone does nothing.
///
/// The C++ `ForwardingDataTypeControllerDelegate` of `components-sync-s4` holds a
/// sized delegate, so it cannot hold the trait object that the receiver gives.
pub(crate) struct ForwardingDelegate<A> {
    /// The forwarded-to delegate.
    other: Weak<RefCell<dyn DataTypeControllerDelegate<ActivationResponse = A>>>,
}

impl<A> ForwardingDelegate<A> {
    /// Creates a forwarder to `other`.
    pub(crate) fn new(
        other: Weak<RefCell<dyn DataTypeControllerDelegate<ActivationResponse = A>>>,
    ) -> Self {
        Self { other }
    }

    /// The other delegate, if it is still alive.
    fn other(&self) -> Option<Rc<RefCell<dyn DataTypeControllerDelegate<ActivationResponse = A>>>> {
        self.other.upgrade()
    }
}

impl<A> DataTypeControllerDelegate for ForwardingDelegate<A> {
    type ActivationResponse = A;

    fn on_sync_starting(
        &mut self,
        request: &DataTypeActivationRequest,
        callback: Box<dyn FnOnce(Box<A>)>,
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

/// `IncomingPasswordSharingInvitationDataTypeController`.
pub struct IncomingPasswordSharingInvitationDataTypeController<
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
    IncomingPasswordSharingInvitationDataTypeController<S, P>
{
    /// The constructor. `password_receiver_delegate` is the delegate of the
    /// password receiver: both sync modes forward to it. The embedder calls
    /// [`Self::on_state_changed`] for each `SyncServiceObserver::OnStateChanged`
    /// of the sync service, and [`Self::on_password_sharing_enabled_policy_changed`]
    /// when the policy preference changes.
    pub fn new(
        sync_service: Rc<RefCell<S>>,
        password_receiver_delegate: Weak<RefCell<Delegate<P>>>,
        password_sharing_enabled_policy: Box<dyn PasswordSharingEnabledPolicy>,
    ) -> Self {
        let delegate_for_full_sync_mode: DelegateRef<P> = Rc::new(RefCell::new(
            ForwardingDelegate::new(Weak::clone(&password_receiver_delegate)),
        ));
        let delegate_for_transport_mode: DelegateRef<P> = Rc::new(RefCell::new(
            ForwardingDelegate::new(password_receiver_delegate),
        ));
        Self {
            base: DataTypeController::new(
                DataType::IncomingPasswordSharingInvitation,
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
    use std::cell::Cell;

    use super::*;
    use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
    use components_sync_s1::base::sync_mode::SyncMode;
    use components_sync_s7::engine::data_type_activation_response::DataTypeActivationResponse;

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

    /// The processor type of the activation responses in these tests.
    struct TestProcessor;

    /// A receiver delegate that counts the calls of `clear_metadata_if_stopped`.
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

    /// Builds a controller whose receiver delegate is already gone, so its
    /// forwarded calls do nothing. The forwarding test keeps its own delegate.
    fn controller(
        policy: bool,
        passwords_status: DataTypeDownloadStatus,
    ) -> (
        IncomingPasswordSharingInvitationDataTypeController<FakeSync, TestProcessor>,
        Rc<RefCell<FakeSync>>,
    ) {
        let sync = Rc::new(RefCell::new(FakeSync {
            passwords_status,
            changed: Vec::new(),
        }));
        let receiver: Rc<
            RefCell<
                dyn DataTypeControllerDelegate<
                    ActivationResponse = DataTypeActivationResponse<TestProcessor>,
                >,
            >,
        > = Rc::new(RefCell::new(CountingDelegate {
            clears: Rc::new(Cell::new(0)),
        }));
        let weak = Rc::downgrade(&receiver);
        drop(receiver);
        let controller = IncomingPasswordSharingInvitationDataTypeController::new(
            Rc::clone(&sync),
            weak,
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
    fn both_sync_modes_have_a_delegate_that_forwards_to_the_receiver() {
        let sync = Rc::new(RefCell::new(FakeSync {
            passwords_status: DataTypeDownloadStatus::UpToDate,
            changed: Vec::new(),
        }));
        let clears = Rc::new(Cell::new(0));
        let receiver: Rc<
            RefCell<
                dyn DataTypeControllerDelegate<
                    ActivationResponse = DataTypeActivationResponse<TestProcessor>,
                >,
            >,
        > = Rc::new(RefCell::new(CountingDelegate {
            clears: Rc::clone(&clears),
        }));
        let controller = IncomingPasswordSharingInvitationDataTypeController::new(
            sync,
            Rc::downgrade(&receiver),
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
