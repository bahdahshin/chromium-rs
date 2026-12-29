// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/public/authenticator_selection_criteria.h` and `.cc`.

use device_fido_s1::fido_types::{
    AuthenticatorAttachment, ResidentKeyRequirement, UserVerificationRequirement,
};

/// `device::AuthenticatorSelectionCriteria`. Equality compares all fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuthenticatorSelectionCriteria {
    /// `authenticator_attachment`. Defaults to `Any`.
    pub authenticator_attachment: AuthenticatorAttachment,
    /// `resident_key`. Defaults to `Discouraged`.
    pub resident_key: ResidentKeyRequirement,
    /// `user_verification_requirement`. Defaults to `Preferred`.
    pub user_verification_requirement: UserVerificationRequirement,
}

impl AuthenticatorSelectionCriteria {
    /// `AuthenticatorSelectionCriteria(attachment, resident_key,
    /// user_verification_requirement)`.
    pub fn new(
        authenticator_attachment: AuthenticatorAttachment,
        resident_key: ResidentKeyRequirement,
        user_verification_requirement: UserVerificationRequirement,
    ) -> Self {
        Self {
            authenticator_attachment,
            resident_key,
            user_verification_requirement,
        }
    }
}

impl Default for AuthenticatorSelectionCriteria {
    /// `AuthenticatorSelectionCriteria()`: the in-class initializers.
    fn default() -> Self {
        Self::new(
            AuthenticatorAttachment::Any,
            ResidentKeyRequirement::Discouraged,
            UserVerificationRequirement::Preferred,
        )
    }
}
