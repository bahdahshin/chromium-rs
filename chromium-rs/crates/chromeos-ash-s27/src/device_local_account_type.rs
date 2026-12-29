// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/policy/device_local_account/device_local_account_type.cc`.

use ash_constants_s1::ash_features::is_helium_arcvm_kiosk_enabled;
use chromium_base::feature::FeatureList;
use chromium_base::strings::hex_encode;
use google_apis_gaia_s1::gaia_auth_util::{canonicalize_email, extract_domain_name};

/// Account types of device-local accounts. The values match
/// `DeviceLocalAccountInfoProto.AccountType` in `chrome_device_policy.proto`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceLocalAccountType {
    /// A login-less, policy-configured browsing session.
    PublicSession = 0,
    /// An account that serves as a container for a single full-screen
    /// ChromeApp.
    KioskApp = 1,
    // 2 is `kArcKioskApp`, deprecated.
    /// SAML public session account.
    SamlPublicSession = 3,
    /// An account that serves as a container for a single full-screen web app.
    WebKioskApp = 4,
    /// An account that serves as a container for a single full-screen Isolated
    /// Web App (IWA).
    KioskIsolatedWebApp = 5,
    /// An account that serves as a container for a single full-screen Android
    /// app running inside ARCVM.
    ArcvmKioskApp = 6,
}

/// The domain prefix of each account type, `kDomainPrefixMap` in the C++.
const DOMAIN_PREFIX_MAP: [(DeviceLocalAccountType, &str); 6] = [
    (DeviceLocalAccountType::PublicSession, "public-accounts"),
    (DeviceLocalAccountType::KioskApp, "kiosk-apps"),
    (DeviceLocalAccountType::ArcvmKioskApp, "arcvm-kiosk-apps"),
    (
        DeviceLocalAccountType::SamlPublicSession,
        "saml-public-accounts",
    ),
    (DeviceLocalAccountType::WebKioskApp, "web-kiosk-apps"),
    (
        DeviceLocalAccountType::KioskIsolatedWebApp,
        "isolated-kiosk-apps",
    ),
];

const DEVICE_LOCAL_ACCOUNT_DOMAIN_SUFFIX: &str = ".device-local.localhost";

/// Why `get_device_local_account_type` failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GetDeviceLocalAccountTypeError {
    /// The user ID is not a device-local account.
    NoDeviceLocalAccountUser,
    /// The user ID is a device-local account, but its domain prefix is not
    /// known.
    UnknownDomain,
}

/// Returns whether `value` is a valid `DeviceLocalAccountType`. The C++ reads
/// the global feature state; here the caller passes `features`.
pub fn is_valid_device_local_account_type(value: i32, features: &FeatureList) -> bool {
    match value {
        0 | 1 | 3 | 4 | 5 => true,
        6 => is_helium_arcvm_kiosk_enabled(features),
        _ => false,
    }
}

/// Generates the user ID of a device-local account. The account ID is hex
/// encoded, so that any bytes are allowed.
pub fn generate_device_local_account_user_id(
    account_id: &[u8],
    account_type: DeviceLocalAccountType,
) -> String {
    // The map has an entry for every type, so the C++ CHECK never fails.
    let prefix = DOMAIN_PREFIX_MAP
        .iter()
        .find(|(candidate, _)| *candidate == account_type)
        .map(|(_, prefix)| *prefix)
        .unwrap_or("");
    canonicalize_email(&format!(
        "{}@{}{}",
        hex_encode(account_id),
        prefix,
        DEVICE_LOCAL_ACCOUNT_DOMAIN_SUFFIX
    ))
}

/// Returns the type of a device-local account.
///
/// The `DUMP_WILL_BE_NOTREACHED` of an unknown domain only reports a crash
/// dump in the C++ and is not ported. The error `UnknownDomain` is returned.
pub fn get_device_local_account_type(
    user_id: &str,
) -> Result<DeviceLocalAccountType, GetDeviceLocalAccountTypeError> {
    // For historical reasons, the guest user ID does not contain an @ symbol,
    // so it cannot be parsed by `extract_domain_name`.
    if !user_id.contains('@') {
        return Err(GetDeviceLocalAccountTypeError::NoDeviceLocalAccountUser);
    }

    let domain = extract_domain_name(user_id);
    let Some(domain_prefix) = domain.strip_suffix(DEVICE_LOCAL_ACCOUNT_DOMAIN_SUFFIX) else {
        return Err(GetDeviceLocalAccountTypeError::NoDeviceLocalAccountUser);
    };

    // Reverse look up from the map.
    for (account_type, candidate) in DOMAIN_PREFIX_MAP {
        if domain_prefix == candidate {
            return Ok(account_type);
        }
    }

    // `user_id` is a device-local account, but its type is not recognized.
    Err(GetDeviceLocalAccountTypeError::UnknownDomain)
}

/// Returns whether `user_id` belongs to a device-local account. This is true
/// unless `get_device_local_account_type` fails with
/// `NoDeviceLocalAccountUser`.
pub fn is_device_local_account_user(user_id: &str) -> bool {
    !matches!(
        get_device_local_account_type(user_id),
        Err(GetDeviceLocalAccountTypeError::NoDeviceLocalAccountUser)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn valid_types_without_arcvm_kiosk_feature() {
        let features = FeatureList::default();
        assert!(is_valid_device_local_account_type(0, &features));
        assert!(is_valid_device_local_account_type(1, &features));
        assert!(!is_valid_device_local_account_type(2, &features));
        assert!(is_valid_device_local_account_type(3, &features));
        assert!(is_valid_device_local_account_type(4, &features));
        assert!(is_valid_device_local_account_type(5, &features));
        assert!(!is_valid_device_local_account_type(-1, &features));
        assert!(!is_valid_device_local_account_type(7, &features));
    }

    #[test]
    fn user_id_round_trip_for_each_type() {
        let types = [
            DeviceLocalAccountType::PublicSession,
            DeviceLocalAccountType::KioskApp,
            DeviceLocalAccountType::SamlPublicSession,
            DeviceLocalAccountType::WebKioskApp,
            DeviceLocalAccountType::KioskIsolatedWebApp,
            DeviceLocalAccountType::ArcvmKioskApp,
        ];
        for account_type in types {
            let user_id = generate_device_local_account_user_id(b"abc", account_type);
            assert_eq!(get_device_local_account_type(&user_id), Ok(account_type));
            assert!(is_device_local_account_user(&user_id));
        }
    }

    #[test]
    fn generated_user_id_is_hex_of_account_id() {
        let user_id =
            generate_device_local_account_user_id(b"ab", DeviceLocalAccountType::KioskApp);
        // "ab" is 0x61 0x62, so the local part is "6162".
        assert_eq!(user_id, "6162@kiosk-apps.device-local.localhost");
    }

    #[test]
    fn guest_user_without_at_sign_is_not_device_local() {
        assert_eq!(
            get_device_local_account_type("guest"),
            Err(GetDeviceLocalAccountTypeError::NoDeviceLocalAccountUser)
        );
        assert!(!is_device_local_account_user("guest"));
    }

    #[test]
    fn other_domain_is_not_device_local() {
        assert_eq!(
            get_device_local_account_type("user@example.com"),
            Err(GetDeviceLocalAccountTypeError::NoDeviceLocalAccountUser)
        );
        assert!(!is_device_local_account_user("user@example.com"));
    }

    #[test]
    fn unknown_prefix_is_device_local_but_unknown_domain() {
        let user_id = "x@unknown-prefix.device-local.localhost";
        assert_eq!(
            get_device_local_account_type(user_id),
            Err(GetDeviceLocalAccountTypeError::UnknownDomain)
        );
        assert!(is_device_local_account_user(user_id));
    }
}
