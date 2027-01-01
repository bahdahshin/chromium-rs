// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/gpm_user_verification_policy.h`
//! and `.cc`.

use device_fido_s1::fido_types::UserVerificationRequirement;

/// The build target, which selects the branch of `GpmWillDoUserVerification`
/// for a preferred requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpmPlatform {
    /// Windows, macOS or iOS: the answer is whether the platform has biometrics.
    WindowsMacOrIos,
    /// Linux: a preferred requirement gives `false`.
    Linux,
    /// ChromeOS and the other systems: the C++ default of `true`, which the
    /// unit tests use.
    Other,
}

/// `webauthn::GpmWillDoUserVerification`.
pub fn gpm_will_do_user_verification(
    requirement: UserVerificationRequirement,
    platform_has_biometrics: bool,
    platform: GpmPlatform,
) -> bool {
    match requirement {
        UserVerificationRequirement::Required => true,
        UserVerificationRequirement::Preferred => match platform {
            GpmPlatform::WindowsMacOrIos => platform_has_biometrics,
            GpmPlatform::Linux => false,
            GpmPlatform::Other => true,
        },
        UserVerificationRequirement::Discouraged => false,
    }
}

/// `webauthn::UserVerificationRequirementFromString`: anything that is not
/// "required" or "discouraged" is preferred.
pub fn user_verification_requirement_from_string(
    user_verification: &str,
) -> UserVerificationRequirement {
    if user_verification == "required" {
        return UserVerificationRequirement::Required;
    }
    if user_verification == "discouraged" {
        return UserVerificationRequirement::Discouraged;
    }
    UserVerificationRequirement::Preferred
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_always_does_user_verification() {
        for platform in [
            GpmPlatform::WindowsMacOrIos,
            GpmPlatform::Linux,
            GpmPlatform::Other,
        ] {
            assert!(gpm_will_do_user_verification(
                UserVerificationRequirement::Required,
                false,
                platform
            ));
        }
    }

    #[test]
    fn discouraged_never_does_user_verification() {
        for platform in [
            GpmPlatform::WindowsMacOrIos,
            GpmPlatform::Linux,
            GpmPlatform::Other,
        ] {
            assert!(!gpm_will_do_user_verification(
                UserVerificationRequirement::Discouraged,
                true,
                platform
            ));
        }
    }

    #[test]
    fn preferred_depends_on_platform() {
        assert!(gpm_will_do_user_verification(
            UserVerificationRequirement::Preferred,
            true,
            GpmPlatform::WindowsMacOrIos
        ));
        assert!(!gpm_will_do_user_verification(
            UserVerificationRequirement::Preferred,
            false,
            GpmPlatform::WindowsMacOrIos
        ));
        assert!(!gpm_will_do_user_verification(
            UserVerificationRequirement::Preferred,
            true,
            GpmPlatform::Linux
        ));
        assert!(gpm_will_do_user_verification(
            UserVerificationRequirement::Preferred,
            false,
            GpmPlatform::Other
        ));
    }

    #[test]
    fn from_string_maps_known_values() {
        assert_eq!(
            user_verification_requirement_from_string("required"),
            UserVerificationRequirement::Required
        );
        assert_eq!(
            user_verification_requirement_from_string("preferred"),
            UserVerificationRequirement::Preferred
        );
        assert_eq!(
            user_verification_requirement_from_string("discouraged"),
            UserVerificationRequirement::Discouraged
        );
    }

    #[test]
    fn from_string_maps_invalid_values_to_preferred() {
        assert_eq!(
            user_verification_requirement_from_string(""),
            UserVerificationRequirement::Preferred
        );
        assert_eq!(
            user_verification_requirement_from_string("invalid"),
            UserVerificationRequirement::Preferred
        );
        assert_eq!(
            user_verification_requirement_from_string("Required"),
            UserVerificationRequirement::Preferred
        );
        assert_eq!(
            user_verification_requirement_from_string("discouraged "),
            UserVerificationRequirement::Preferred
        );
    }
}
