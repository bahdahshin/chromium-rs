// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/dbus/constants/attestation_constants.h` and
//! `.cc`.

/// `VerifiedAccessType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VerifiedAccessType {
    /// The default Verified Access server.
    DefaultVa,
    /// The test Verified Access server.
    TestVa,
}

/// `AttestationKeyType`: key types supported by the attestation subsystem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttestationKeyType {
    /// The key is associated with the device and is available for any user.
    KeyDevice,
    /// The key is associated with the current user and is available only while
    /// that user is signed in.
    KeyUser,
}

/// `AttestationChallengeOptions`: options for an attestation challenge response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttestationChallengeOptions {
    ChallengeOptionNone = 0,
    /// A SignedPublicKeyAndChallenge is embedded in the challenge response.
    ChallengeIncludeSignedPublicKey = 1,
}

/// `AttestationCertificateProfile`: the certificate profiles. The values match
/// `CertificateProfile` in cryptohome's attestation proto.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttestationCertificateProfile {
    /// Uses the stable id and device state certificate options.
    ProfileEnterpriseMachineCertificate = 0,
    /// Uses the device state certificate option.
    ProfileEnterpriseUserCertificate = 1,
    /// For protected content providers.
    ProfileContentProtectionCertificate = 2,
    /// For enterprise registration.
    ProfileEnterpriseEnrollmentCertificate = 7,
    /// For local authorities that bind software keys.
    ProfileSoftBindCertificate = 10,
    /// For setting up ChromeOS devices using other authenticated devices.
    ProfileDeviceSetupCertificate = 11,
    /// For the Device Trust Connector on unmanaged devices.
    ProfileDeviceTrustUserCertificate = 14,
    /// For authentication and identity on Beam devices.
    ProfileBeamDeviceCertificate = 15,
}

/// `AttestationStatus`: the status of an operation with an attestation server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttestationStatus {
    /// The call was successful.
    Success,
    /// A failure with no specific reason.
    UnspecifiedFailure,
    /// The request sent to an attestation server was bad.
    ServerBadRequestFailure,
    /// Attestation is not supported on this device.
    NotAvailable,
}

/// `PrivacyCAType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PrivacyCaType {
    /// The Google-operated Privacy CA.
    DefaultPca,
    /// The test version of the Google-operated Privacy CA.
    TestPca,
}

/// `kEnterpriseMachineKey`: the Enterprise Machine Key, always a device key.
pub const ENTERPRISE_MACHINE_KEY: &str = "attest-ent-machine";

/// `kEnterpriseEnrollmentKey`: the Enterprise Enrollment Key, always a device key.
pub const ENTERPRISE_ENROLLMENT_KEY: &str = "attest-ent-enrollment";

/// `kEnterpriseUserKey`: the Enterprise User Key, always a user key.
pub const ENTERPRISE_USER_KEY: &str = "attest-ent-user";

/// `kContentProtectionKeyPrefix`: the prefix of content protection key names. An
/// origin-specific identifier is appended to it.
pub const CONTENT_PROTECTION_KEY_PREFIX: &str = "attest-cp-";

/// `kSoftBindKey`: the soft bind key, always a user key.
pub const SOFT_BIND_KEY: &str = "attest-soft-bind-rsa";

/// `kDeviceSetupKey`: the device setup certificate key, always a device key.
pub const DEVICE_SETUP_KEY: &str = "attest-device-setup";

/// `kDeviceTrustConnectorKeyPrefix`: the prefix of the Device Trust Connector key
/// name. A user identifier is appended to it. It is always a device key.
pub const DEVICE_TRUST_CONNECTOR_KEY_PREFIX: &str = "attest-dtc-";

/// `kBeamDeviceKey`: the Beam device key, always a device key.
pub const BEAM_DEVICE_KEY: &str = "attest-beam-device";
