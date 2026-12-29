// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_server_constants.h` and
//! `.cc`.

/// `kSyncSecurityDomainName`.
pub const SYNC_SECURITY_DOMAIN_NAME: &str = "chromesync";
/// `kPasskeysSecurityDomainName`.
pub const PASSKEYS_SECURITY_DOMAIN_NAME: &str = "hw_protected";

/// `SecurityDomainId`. The values are persisted in disk storage, so they must
/// not be renumbered or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SecurityDomainId {
    ChromeSync = 1,
    Passkeys = 2,
}

/// `SecurityDomainId::kMaxValue`.
pub const SECURITY_DOMAIN_ID_MAX_VALUE: SecurityDomainId = SecurityDomainId::Passkeys;

/// `kAllSecurityDomainIdValues`.
pub const ALL_SECURITY_DOMAIN_ID_VALUES: &[SecurityDomainId] =
    &[SecurityDomainId::ChromeSync, SecurityDomainId::Passkeys];

/// `kSupportedSecurityDomainIdValues`. Passkeys are not supported yet.
pub const SUPPORTED_SECURITY_DOMAIN_ID_VALUES: &[SecurityDomainId] =
    &[SecurityDomainId::ChromeSync];

// The C++ static_assert: the list of all values has one entry per value, and
// the enum values are 1 to kMaxValue.
const _: () = assert!(ALL_SECURITY_DOMAIN_ID_VALUES.len() == SECURITY_DOMAIN_ID_MAX_VALUE as usize);

/// `SupportsConstantKeyPreEnrollment`: whether pre-enrollment with a constant
/// key is supported for `domain`.
pub const fn supports_constant_key_pre_enrollment(domain: SecurityDomainId) -> bool {
    match domain {
        SecurityDomainId::ChromeSync => true,
        SecurityDomainId::Passkeys => false,
    }
}

/// `GetSecurityDomainByName`: the domain with the server name `domain`, or
/// `None` for any other name.
pub fn get_security_domain_by_name(name: &str) -> Option<SecurityDomainId> {
    if name == SYNC_SECURITY_DOMAIN_NAME {
        Some(SecurityDomainId::ChromeSync)
    } else if name == PASSKEYS_SECURITY_DOMAIN_NAME {
        Some(SecurityDomainId::Passkeys)
    } else {
        None
    }
}

/// `GetSecurityDomainName`: the server name of `id`.
pub fn get_security_domain_name(id: SecurityDomainId) -> &'static str {
    match id {
        SecurityDomainId::ChromeSync => SYNC_SECURITY_DOMAIN_NAME,
        SecurityDomainId::Passkeys => PASSKEYS_SECURITY_DOMAIN_NAME,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_security_domain_by_name_test() {
        assert_eq!(
            get_security_domain_by_name("chromesync"),
            Some(SecurityDomainId::ChromeSync)
        );
        assert_eq!(
            get_security_domain_by_name("hw_protected"),
            Some(SecurityDomainId::Passkeys)
        );
        assert_eq!(
            get_security_domain_by_name("users/me/securitydomains/chromesync"),
            None
        );
        assert_eq!(get_security_domain_by_name(""), None);
    }

    #[test]
    fn get_security_domain_name_test() {
        assert_eq!(
            get_security_domain_name(SecurityDomainId::ChromeSync),
            "chromesync"
        );
        assert_eq!(
            get_security_domain_name(SecurityDomainId::Passkeys),
            "hw_protected"
        );
    }
}
