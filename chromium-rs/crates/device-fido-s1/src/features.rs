// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/public/features.h` and `features.cc`: the WebAuthn
//! feature flags and their field trial parameters.
//!
//! Each `BASE_FEATURE` is a [`Feature`] constant. When the C++ gives no name
//! string, the feature name is the C++ identifier, as in `base::Feature`. Each
//! `base::FeatureParam` is an [`EnumFeatureParam`] constant. The state of a
//! feature is read from a [`FeatureList`] passed by the caller, not from a
//! global list.
//!
//! The build flags are those of the Linux and ChromeOS builds. The Windows,
//! Apple and Android features are left out. See the crate documentation.

use chromium_base::feature::{EnumFeatureParam, Feature};

/// `PasskeyUnlockErrorUiExperimentArm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PasskeyUnlockErrorUiExperimentArm {
    Unlock,
    Get,
    Verify,
}

/// `LocalGpmPasskeysMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalGpmPasskeysMode {
    /// Only accounts that are not registered with the enclave use the local
    /// authenticator.
    NewUsersOnly,
    /// All accounts use the local authenticator.
    AllUsers,
}

/// `kPasskeyUnlockErrorUi`. Linux and ChromeOS only, as in the C++ block.
pub const PASSKEY_UNLOCK_ERROR_UI: Feature = Feature {
    name: "kPasskeyUnlockErrorUi",
    enabled_by_default: false,
};

/// `kPasskeyUnlockErrorUiExperimentArm`: the experiment arm parameter.
pub const PASSKEY_UNLOCK_ERROR_UI_EXPERIMENT_ARM: EnumFeatureParam<
    PasskeyUnlockErrorUiExperimentArm,
> = EnumFeatureParam {
    feature: &PASSKEY_UNLOCK_ERROR_UI,
    name: "passkey_unlock_ui_experiment_arm",
    default: PasskeyUnlockErrorUiExperimentArm::Verify,
    options: &[
        (
            "text_with_unlock_wording",
            PasskeyUnlockErrorUiExperimentArm::Unlock,
        ),
        (
            "text_with_get_wording",
            PasskeyUnlockErrorUiExperimentArm::Get,
        ),
        (
            "text_with_verify_wording",
            PasskeyUnlockErrorUiExperimentArm::Verify,
        ),
    ],
};

/// `kPasskeyUnlockIdentityErrorUi`. Linux and ChromeOS only.
pub const PASSKEY_UNLOCK_IDENTITY_ERROR_UI: Feature = Feature {
    name: "kPasskeyUnlockIdentityErrorUi",
    enabled_by_default: false,
};

/// `kWebAuthnActorCheck`.
pub const WEBAUTHN_ACTOR_CHECK: Feature = Feature {
    name: "kWebAuthnActorCheck",
    enabled_by_default: true,
};

/// `kWebAuthnICloudKeychainUseDeviceConfiguredForPasskeys`.
pub const WEBAUTHN_ICLOUD_KEYCHAIN_USE_DEVICE_CONFIGURED_FOR_PASSKEYS: Feature = Feature {
    name: "kWebAuthnICloudKeychainUseDeviceConfiguredForPasskeys",
    enabled_by_default: true,
};

/// `kWebAuthnUseInsecureSoftwareUnexportableKeys`.
pub const WEBAUTHN_USE_INSECURE_SOFTWARE_UNEXPORTABLE_KEYS: Feature = Feature {
    name: "WebAuthenticationUseInsecureSoftwareUnexportableKeys",
    enabled_by_default: false,
};

/// `kWebAuthnEnclaveAuthenticatorDelay`.
pub const WEBAUTHN_ENCLAVE_AUTHENTICATOR_DELAY: Feature = Feature {
    name: "kWebAuthnEnclaveAuthenticatorDelay",
    enabled_by_default: false,
};

/// `kWebAuthnAmbientSignin`.
pub const WEBAUTHN_AMBIENT_SIGNIN: Feature = Feature {
    name: "WebAuthenticationAmbientSignin",
    enabled_by_default: true,
};

/// `kWebAuthnAmbientChipOnlyTimeout`.
pub const WEBAUTHN_AMBIENT_CHIP_ONLY_TIMEOUT: Feature = Feature {
    name: "kWebAuthnAmbientChipOnlyTimeout",
    enabled_by_default: true,
};

/// `kWebAuthnHelloSignal`.
pub const WEBAUTHN_HELLO_SIGNAL: Feature = Feature {
    name: "WebAuthenticationHelloSignal",
    enabled_by_default: false,
};

/// `kDigitalCredentialsHybridLinking`.
pub const DIGITAL_CREDENTIALS_HYBRID_LINKING: Feature = Feature {
    name: "kDigitalCredentialsHybridLinking",
    enabled_by_default: false,
};

/// `kWebAuthnEnclaveAttestation`.
pub const WEBAUTHN_ENCLAVE_ATTESTATION: Feature = Feature {
    name: "WebAuthenticationEnclaveAttestation",
    enabled_by_default: false,
};

/// `kWebAuthnCrossDeviceFallbackUrl`.
pub const WEBAUTHN_CROSS_DEVICE_FALLBACK_URL: Feature = Feature {
    name: "kWebAuthnCrossDeviceFallbackUrl",
    enabled_by_default: false,
};

/// `kWebAuthnRemoteClientDataJson`.
pub const WEBAUTHN_REMOTE_CLIENT_DATA_JSON: Feature = Feature {
    name: "kWebAuthnRemoteClientDataJson",
    enabled_by_default: false,
};

/// `kWebAuthnHybridUseFrameNetworkContext`.
pub const WEBAUTHN_HYBRID_USE_FRAME_NETWORK_CONTEXT: Feature = Feature {
    name: "kWebAuthnHybridUseFrameNetworkContext",
    enabled_by_default: true,
};

/// `kWebAuthnRemoteDesktopAllowedOriginsMachinePolicy`.
pub const WEBAUTHN_REMOTE_DESKTOP_ALLOWED_ORIGINS_MACHINE_POLICY: Feature = Feature {
    name: "kWebAuthnRemoteDesktopAllowedOriginsMachinePolicy",
    enabled_by_default: true,
};

/// `kWebAuthnGpmPasskeyEmbeddedRecoveryUrl`.
pub const WEBAUTHN_GPM_PASSKEY_EMBEDDED_RECOVERY_URL: Feature = Feature {
    name: "kWebAuthnGpmPasskeyEmbeddedRecoveryUrl",
    enabled_by_default: false,
};

/// `kWebAuthnEnclaveUseAuthDataFromEnclave`.
pub const WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE: Feature = Feature {
    name: "kWebAuthnEnclaveUseAuthDataFromEnclave",
    enabled_by_default: true,
};

/// `kWebAuthnSoftwareKeysWhenTpmAbsent`.
pub const WEBAUTHN_SOFTWARE_KEYS_WHEN_TPM_ABSENT: Feature = Feature {
    name: "kWebAuthnSoftwareKeysWhenTpmAbsent",
    enabled_by_default: true,
};

/// `kWebAuthnU2fFallbackRequiresPreferredEs256`.
pub const WEBAUTHN_U2F_FALLBACK_REQUIRES_PREFERRED_ES256: Feature = Feature {
    name: "kWebAuthnU2fFallbackRequiresPreferredEs256",
    enabled_by_default: true,
};

/// `kWebAuthnFilterAlgorithmsForAuthenticator`.
pub const WEBAUTHN_FILTER_ALGORITHMS_FOR_AUTHENTICATOR: Feature = Feature {
    name: "kWebAuthnFilterAlgorithmsForAuthenticator",
    enabled_by_default: true,
};

/// `kWebAuthnLocalGpmPasskeys`.
pub const WEBAUTHN_LOCAL_GPM_PASSKEYS: Feature = Feature {
    name: "kWebAuthnLocalGpmPasskeys",
    enabled_by_default: false,
};

/// `kWebAuthnLocalGpmPasskeysMode`: the `mode` parameter of
/// [`WEBAUTHN_LOCAL_GPM_PASSKEYS`].
pub const WEBAUTHN_LOCAL_GPM_PASSKEYS_MODE: EnumFeatureParam<LocalGpmPasskeysMode> =
    EnumFeatureParam {
        feature: &WEBAUTHN_LOCAL_GPM_PASSKEYS,
        name: "mode",
        default: LocalGpmPasskeysMode::NewUsersOnly,
        options: &[
            ("new_users_only", LocalGpmPasskeysMode::NewUsersOnly),
            ("all_users", LocalGpmPasskeysMode::AllUsers),
        ],
    };

/// `kWebAuthnOmitExtensionsInSilentGetAssertion`.
pub const WEBAUTHN_OMIT_EXTENSIONS_IN_SILENT_GET_ASSERTION: Feature = Feature {
    name: "kWebAuthnOmitExtensionsInSilentGetAssertion",
    enabled_by_default: true,
};

/// `kWebAuthnLargeBlobRustCompression`.
pub const WEBAUTHN_LARGE_BLOB_RUST_COMPRESSION: Feature = Feature {
    name: "kWebAuthnLargeBlobRustCompression",
    enabled_by_default: false,
};

/// `kWebAuthnGpmPasskeysP384Create`.
pub const WEBAUTHN_GPM_PASSKEYS_P384_CREATE: Feature = Feature {
    name: "kWebAuthnGpmPasskeysP384Create",
    enabled_by_default: false,
};

/// `kWebAuthnGpmPasskeysP384Assert`.
pub const WEBAUTHN_GPM_PASSKEYS_P384_ASSERT: Feature = Feature {
    name: "kWebAuthnGpmPasskeysP384Assert",
    enabled_by_default: true,
};

/// `kWebAuthnCredentialCleanUpAllowed`.
pub const WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED: Feature = Feature {
    name: "kWebAuthnCredentialCleanUpAllowed",
    enabled_by_default: false,
};

/// `kWebAuthnAllowSkippingPinTouch`.
pub const WEBAUTHN_ALLOW_SKIPPING_PIN_TOUCH: Feature = Feature {
    name: "kWebAuthnAllowSkippingPinTouch",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_of_the_linux_features() {
        let list = FeatureList::default();
        assert!(!list.is_enabled(&PASSKEY_UNLOCK_ERROR_UI));
        assert!(!list.is_enabled(&PASSKEY_UNLOCK_IDENTITY_ERROR_UI));
        assert!(list.is_enabled(&WEBAUTHN_ACTOR_CHECK));
        assert!(list.is_enabled(&WEBAUTHN_AMBIENT_SIGNIN));
        assert!(!list.is_enabled(&WEBAUTHN_LOCAL_GPM_PASSKEYS));
        assert!(list.is_enabled(&WEBAUTHN_GPM_PASSKEYS_P384_ASSERT));
    }

    #[test]
    fn feature_names_follow_the_cpp_strings() {
        assert_eq!(
            WEBAUTHN_AMBIENT_SIGNIN.name,
            "WebAuthenticationAmbientSignin"
        );
        assert_eq!(WEBAUTHN_ACTOR_CHECK.name, "kWebAuthnActorCheck");
        assert_eq!(
            WEBAUTHN_USE_INSECURE_SOFTWARE_UNEXPORTABLE_KEYS.name,
            "WebAuthenticationUseInsecureSoftwareUnexportableKeys"
        );
    }

    #[test]
    fn experiment_arm_defaults_to_verify() {
        let list = FeatureList::default();
        assert_eq!(
            PASSKEY_UNLOCK_ERROR_UI_EXPERIMENT_ARM.get(&list),
            PasskeyUnlockErrorUiExperimentArm::Verify
        );
    }

    #[test]
    fn experiment_arm_reads_its_parameter_when_enabled() {
        let mut list = FeatureList::default();
        list.set_enabled(&PASSKEY_UNLOCK_ERROR_UI, true);
        list.set_param(
            &PASSKEY_UNLOCK_ERROR_UI,
            "passkey_unlock_ui_experiment_arm",
            "text_with_get_wording",
        );
        assert_eq!(
            PASSKEY_UNLOCK_ERROR_UI_EXPERIMENT_ARM.get(&list),
            PasskeyUnlockErrorUiExperimentArm::Get
        );
        list.set_param(
            &PASSKEY_UNLOCK_ERROR_UI,
            "passkey_unlock_ui_experiment_arm",
            "unknown",
        );
        assert_eq!(
            PASSKEY_UNLOCK_ERROR_UI_EXPERIMENT_ARM.get(&list),
            PasskeyUnlockErrorUiExperimentArm::Verify
        );
    }

    #[test]
    fn local_gpm_mode_defaults_and_parses() {
        let mut list = FeatureList::default();
        assert_eq!(
            WEBAUTHN_LOCAL_GPM_PASSKEYS_MODE.get(&list),
            LocalGpmPasskeysMode::NewUsersOnly
        );
        list.set_enabled(&WEBAUTHN_LOCAL_GPM_PASSKEYS, true);
        list.set_param(&WEBAUTHN_LOCAL_GPM_PASSKEYS, "mode", "all_users");
        assert_eq!(
            WEBAUTHN_LOCAL_GPM_PASSKEYS_MODE.get(&list),
            LocalGpmPasskeysMode::AllUsers
        );
    }
}
