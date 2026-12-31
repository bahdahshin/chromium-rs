// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/fido_user_verification_requirement.{h,cc}`.

use device_fido_s1::fido_types::UserVerificationRequirement;

/// `kUserVerificationRequired`.
pub const USER_VERIFICATION_REQUIRED: &str = "required";
/// `kUserVerificationPreferred`.
pub const USER_VERIFICATION_PREFERRED: &str = "preferred";
/// `kUserVerificationDiscouraged`.
pub const USER_VERIFICATION_DISCOURAGED: &str = "discouraged";

/// `ToString`: the WebAuthn name of the requirement.
pub fn to_string(user_verification_requirement: UserVerificationRequirement) -> &'static str {
    match user_verification_requirement {
        UserVerificationRequirement::Required => USER_VERIFICATION_REQUIRED,
        UserVerificationRequirement::Preferred => USER_VERIFICATION_PREFERRED,
        UserVerificationRequirement::Discouraged => USER_VERIFICATION_DISCOURAGED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_string_gives_webauthn_names() {
        assert_eq!(to_string(UserVerificationRequirement::Required), "required");
        assert_eq!(
            to_string(UserVerificationRequirement::Preferred),
            "preferred"
        );
        assert_eq!(
            to_string(UserVerificationRequirement::Discouraged),
            "discouraged"
        );
    }
}
