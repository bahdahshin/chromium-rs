// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_manager/user_manager_policy_util.{h,cc}`.

use chromeos_ash_s27::device_local_account_type::DeviceLocalAccountType;
use components_user_manager_s1::user_type::UserType;

/// `user_manager::DeviceLocalAccountTypeToUserType`.
///
/// The C++ `NOTREACHED()` for `kSamlPublicSession` is `unreachable!()` here:
/// the value is not used in production, so the case is a programming error.
pub fn device_local_account_type_to_user_type(
    device_local_account_type: DeviceLocalAccountType,
) -> UserType {
    match device_local_account_type {
        DeviceLocalAccountType::PublicSession => UserType::PublicAccount,
        DeviceLocalAccountType::SamlPublicSession => {
            // Unused in the production (b/345700258). Remove the case.
            unreachable!("SAML public session is not used in production")
        }
        DeviceLocalAccountType::KioskApp => UserType::KioskChromeApp,
        DeviceLocalAccountType::WebKioskApp => UserType::KioskWebApp,
        DeviceLocalAccountType::KioskIsolatedWebApp => UserType::KioskIwa,
        DeviceLocalAccountType::ArcvmKioskApp => UserType::KioskArcvmApp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_device_local_account_types() {
        assert_eq!(
            device_local_account_type_to_user_type(DeviceLocalAccountType::PublicSession),
            UserType::PublicAccount
        );
        assert_eq!(
            device_local_account_type_to_user_type(DeviceLocalAccountType::KioskApp),
            UserType::KioskChromeApp
        );
        assert_eq!(
            device_local_account_type_to_user_type(DeviceLocalAccountType::WebKioskApp),
            UserType::KioskWebApp
        );
        assert_eq!(
            device_local_account_type_to_user_type(DeviceLocalAccountType::KioskIsolatedWebApp),
            UserType::KioskIwa
        );
        assert_eq!(
            device_local_account_type_to_user_type(DeviceLocalAccountType::ArcvmKioskApp),
            UserType::KioskArcvmApp
        );
    }
}
