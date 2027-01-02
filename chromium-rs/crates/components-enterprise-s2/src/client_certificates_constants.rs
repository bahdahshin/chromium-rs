// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/client_certificates/core/constants.{h,cc}`.

/// `client_certificates::kManagedProfileIdentityName`.
pub const MANAGED_PROFILE_IDENTITY_NAME: &str = "ManagedProfileIdentity";
/// `client_certificates::kManagedBrowserIdentityName`.
pub const MANAGED_BROWSER_IDENTITY_NAME: &str = "ManagedBrowserIdentity";
/// `client_certificates::kTemporaryManagedProfileIdentityName`.
pub const TEMPORARY_MANAGED_PROFILE_IDENTITY_NAME: &str = "TemporaryManagedProfileIdentityName";
/// `client_certificates::kTemporaryManagedBrowserIdentityName`.
pub const TEMPORARY_MANAGED_BROWSER_IDENTITY_NAME: &str = "TemporaryManagedBrowserIdentityName";
/// `client_certificates::kKey`.
pub const KEY: &str = "PrivateKey";
/// `client_certificates::kKeySource`.
pub const KEY_SOURCE: &str = "PrivateKeySource";
/// `client_certificates::kKeyDetails`.
pub const KEY_DETAILS: &str = "KeyDetails";
/// `client_certificates::kCertificate`.
pub const CERTIFICATE: &str = "Certificate";
/// `client_certificates::kDaysBeforeExpiration`.
pub const DAYS_BEFORE_EXPIRATION: i32 = 7;
/// `client_certificates::kCommonNameSourceKey`.
pub const COMMON_NAME_SOURCE_KEY: &str = "common_name_source";
/// `client_certificates::kCommonNameSourceDeviceId`.
pub const COMMON_NAME_SOURCE_DEVICE_ID: &str = "device_id";
/// `client_certificates::kCommonNameSourceProfileId`.
pub const COMMON_NAME_SOURCE_PROFILE_ID: &str = "profile_id";
/// `client_certificates::kCommonNameSourceComputerName`.
pub const COMMON_NAME_SOURCE_COMPUTER_NAME: &str = "computer_name";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!("ManagedProfileIdentity", MANAGED_PROFILE_IDENTITY_NAME);
        assert_eq!("ManagedBrowserIdentity", MANAGED_BROWSER_IDENTITY_NAME);
        assert_eq!(
            "TemporaryManagedProfileIdentityName",
            TEMPORARY_MANAGED_PROFILE_IDENTITY_NAME
        );
        assert_eq!(
            "TemporaryManagedBrowserIdentityName",
            TEMPORARY_MANAGED_BROWSER_IDENTITY_NAME
        );
        assert_eq!("PrivateKey", KEY);
        assert_eq!("PrivateKeySource", KEY_SOURCE);
        assert_eq!("KeyDetails", KEY_DETAILS);
        assert_eq!("Certificate", CERTIFICATE);
        assert_eq!(7, DAYS_BEFORE_EXPIRATION);
        assert_eq!("common_name_source", COMMON_NAME_SOURCE_KEY);
        assert_eq!("device_id", COMMON_NAME_SOURCE_DEVICE_ID);
        assert_eq!("profile_id", COMMON_NAME_SOURCE_PROFILE_ID);
        assert_eq!("computer_name", COMMON_NAME_SOURCE_COMPUTER_NAME);
    }
}
