// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/sharing/password_sender_service.h`.

use std::rc::Weak;

use components_feature_engagement_s1::keyed_service::KeyedService;

use crate::browser::password_form::PasswordForm;
use crate::browser::password_store::password_store_interface::DataTypeControllerDelegate;

use super::recipient_info::PublicKey;

/// `password_manager::PasswordRecipient`: the recipient that passwords are sent to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordRecipient {
    /// The user identifier of the recipient (an obfuscated Gaia ID).
    pub user_id: String,
    /// The public key of the recipient, encoded in base64.
    pub public_key: PublicKey,
}

/// `password_manager::PasswordSenderService`: sends passwords to a recipient.
pub trait PasswordSenderService: KeyedService {
    /// Sends `passwords` to `recipient`. All of `passwords` belong to the same
    /// credentials group: they share the username and the password, and all of
    /// their origins are affiliated.
    fn send_passwords(&self, passwords: &[PasswordForm], recipient: &PasswordRecipient);

    /// Returns the controller delegate that wires the sync data type.
    fn get_controller_delegate(&self) -> Weak<dyn DataTypeControllerDelegate>;
}
