// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_receiver_service.h`.
//!
//! The header is only an interface. The C++ `KeyedService` base is the trait
//! [`KeyedService`]. `SyncService` is not ported in any crate, so the trait
//! takes it as the associated type [`PasswordReceiverService::SyncService`].
//! The C++ `WeakPtr<DataTypeControllerDelegate>` is a `Weak` of the associated
//! type [`PasswordReceiverService::ControllerDelegate`].

use std::rc::Weak;

use chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_sync_s2::model::data_type_controller_delegate::DataTypeControllerDelegate;

/// `PasswordReceiverService`: processes incoming password sharing invitations.
pub trait PasswordReceiverService: KeyedService {
    /// `syncer::SyncService`, which the service receives once it is initialized.
    type SyncService: ?Sized;

    /// `syncer::DataTypeControllerDelegate`, which sync uses to wire the data type.
    type ControllerDelegate: DataTypeControllerDelegate + ?Sized;

    /// `ProcessIncomingSharingInvitation(invitation)`.
    fn process_incoming_sharing_invitation(
        &mut self,
        invitation: IncomingPasswordSharingInvitationSpecifics,
    );

    /// `GetControllerDelegate()`: used to wire the sync data type.
    fn get_controller_delegate(&mut self) -> Weak<Self::ControllerDelegate>;

    /// `OnSyncServiceInitialized(service)`.
    fn on_sync_service_initialized(&mut self, service: &Self::SyncService);
}
