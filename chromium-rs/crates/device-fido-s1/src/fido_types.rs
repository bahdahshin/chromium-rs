// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/public/fido_types.h`: the mojo-mappable enums that
//! are transferred from Blink, and the browser-side authenticator type.
//!
//! The C++ `enum class` values are Rust enum variants. The C++ names drop the
//! leading `k`. `kCtap2_0` and the like are `Ctap20` and so on, because Rust
//! does not allow underscores in variant names.

/// `ProtocolVersion`: the major protocol version of an authenticator device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtocolVersion {
    Ctap2,
    U2f,
    Unknown,
}

/// `Ctap2Version`: the minor versions of the CTAP2 protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ctap2Version {
    Ctap20,
    Ctap21,
    Ctap22,
}

/// `CredentialType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CredentialType {
    PublicKey,
}

/// `AuthenticatorAttachment`: the attachment constraint from the relying
/// party. `Any` is the same as the attachment field not being present.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthenticatorAttachment {
    Any,
    Platform,
    CrossPlatform,
}

/// `ResidentKeyRequirement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ResidentKeyRequirement {
    Discouraged,
    Preferred,
    Required,
}

/// `UserVerificationRequirement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserVerificationRequirement {
    Required,
    Preferred,
    Discouraged,
}

/// `AttestationConveyancePreference`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttestationConveyancePreference {
    None,
    Indirect,
    Direct,
    /// The site asked for enterprise attestation, which is passed on to the
    /// authenticator in case its RP ID list allows it.
    EnterpriseIfRpListedOnAuthenticator,
    /// The browser has authenticated the request, for example by enterprise
    /// policy.
    EnterpriseApprovedByBrowser,
}

/// `LargeBlobSupport`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LargeBlobSupport {
    NotRequested,
    Required,
    Preferred,
}

/// `LargeBlobSupportType`: the ways an authenticator may support large blobs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LargeBlobSupportType {
    /// The `largeBlobKey` extension and the `authenticatorLargeBlobs` command.
    Key,
    /// The `largeBlob` extension, which carries blob data in getAssertion.
    Extension,
    /// An authenticator-specific, non-CTAP way, such as the Windows API.
    Bespoke,
}

/// `AuthenticatorType`: the kinds of authenticator that this code handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthenticatorType {
    /// `webauthn.dll`.
    WinNative,
    /// The Chrome-native Touch ID integration on macOS.
    TouchId,
    /// The u2fd-based platform authenticator on Chrome OS.
    ChromeOs,
    /// The credential can be exercised with hybrid CTAP.
    Phone,
    /// iCloud Keychain on macOS.
    ICloudKeychain,
    /// The cloud enclave service.
    Enclave,
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_order_follows_the_c_plus_plus_declaration() {
        assert!(LargeBlobSupportType::Key < LargeBlobSupportType::Extension);
        assert!(LargeBlobSupportType::Extension < LargeBlobSupportType::Bespoke);
        assert!(
            AttestationConveyancePreference::Direct
                < AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator
        );
    }
}
