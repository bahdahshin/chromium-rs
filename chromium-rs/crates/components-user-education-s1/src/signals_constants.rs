// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_signals/core/common/signals_constants.{h,cc}`.

/// Signal names, used as keys in dictionaries.
pub mod names {
    /// `device_signals::names::kAgentId`.
    pub const AGENT_ID: &str = "agentId";
    /// `device_signals::names::kAllowScreenLock`.
    pub const ALLOW_SCREEN_LOCK: &str = "allowScreenLock";
    /// `device_signals::names::kAntivirusState`.
    pub const ANTIVIRUS_STATE: &str = "antivirusState";
    /// `device_signals::names::kAppBoundEncryptionState`.
    pub const APP_BOUND_ENCRYPTION_STATE: &str = "appBoundEncryptionState";
    /// `device_signals::names::kBrowserVersion`.
    pub const BROWSER_VERSION: &str = "browserVersion";
    /// `device_signals::names::kBuiltInDnsClientEnabled`.
    pub const BUILT_IN_DNS_CLIENT_ENABLED: &str = "builtInDnsClientEnabled";
    /// `device_signals::names::kChromeRemoteDesktopAppBlocked`.
    pub const CHROME_REMOTE_DESKTOP_APP_BLOCKED: &str = "chromeRemoteDesktopAppBlocked";
    /// `device_signals::names::kCrowdStrike`.
    pub const CROWD_STRIKE: &str = "crowdStrike";
    /// `device_signals::names::kCustomerId`.
    pub const CUSTOMER_ID: &str = "customerId";
    /// `device_signals::names::kDeviceAffiliationIds`.
    pub const DEVICE_AFFILIATION_IDS: &str = "deviceAffiliationIds";
    /// `device_signals::names::kDeviceHostName`.
    pub const DEVICE_HOST_NAME: &str = "deviceHostName";
    /// `device_signals::names::kDeviceManufacturer`.
    pub const DEVICE_MANUFACTURER: &str = "deviceManufacturer";
    /// `device_signals::names::kDeviceModel`.
    pub const DEVICE_MODEL: &str = "deviceModel";
    /// `device_signals::names::kDiskEncrypted`.
    pub const DISK_ENCRYPTED: &str = "diskEncrypted";
    /// `device_signals::names::kDisplayName`.
    pub const DISPLAY_NAME: &str = "displayName";
    /// `device_signals::names::kDeviceEnrollmentDomain`.
    pub const DEVICE_ENROLLMENT_DOMAIN: &str = "deviceEnrollmentDomain";
    /// `device_signals::names::kOsFirewall`.
    pub const OS_FIREWALL: &str = "osFirewall";
    /// `device_signals::names::kImei`.
    pub const IMEI: &str = "imei";
    /// `device_signals::names::kMacAddresses`.
    pub const MAC_ADDRESSES: &str = "macAddresses";
    /// `device_signals::names::kMeid`.
    pub const MEID: &str = "meid";
    /// `device_signals::names::kOs`.
    pub const OS: &str = "os";
    /// `device_signals::names::kOsVersion`.
    pub const OS_VERSION: &str = "osVersion";
    /// `device_signals::names::kPasswordProtectionWarningTrigger`.
    pub const PASSWORD_PROTECTION_WARNING_TRIGGER: &str = "passwordProtectionWarningTrigger";
    /// `device_signals::names::kProfileAffiliationIds`.
    pub const PROFILE_AFFILIATION_IDS: &str = "profileAffiliationIds";
    /// `device_signals::names::kRealtimeUrlCheckMode`.
    pub const REALTIME_URL_CHECK_MODE: &str = "realtimeUrlCheckMode";
    /// `device_signals::names::kSafeBrowsingProtectionLevel`.
    pub const SAFE_BROWSING_PROTECTION_LEVEL: &str = "safeBrowsingProtectionLevel";
    /// `device_signals::names::kScreenLockSecured`.
    pub const SCREEN_LOCK_SECURED: &str = "screenLockSecured";
    /// `device_signals::names::kSecureBootEnabled`.
    pub const SECURE_BOOT_ENABLED: &str = "secureBootEnabled";
    /// `device_signals::names::kSerialNumber`.
    pub const SERIAL_NUMBER: &str = "serialNumber";
    /// `device_signals::names::kSiteIsolationEnabled`.
    pub const SITE_ISOLATION_ENABLED: &str = "siteIsolationEnabled";
    /// `device_signals::names::kSystemDnsServers`.
    pub const SYSTEM_DNS_SERVERS: &str = "systemDnsServers";
    /// `device_signals::names::kTrigger`.
    pub const TRIGGER: &str = "trigger";
    /// `device_signals::names::kUserEnrollmentDomain`.
    pub const USER_ENROLLMENT_DOMAIN: &str = "userEnrollmentDomain";
    /// `device_signals::names::kVendorId`.
    pub const VENDOR_ID: &str = "vendorId";
    /// `device_signals::names::kWindowsMachineDomain`.
    pub const WINDOWS_MACHINE_DOMAIN: &str = "windowsMachineDomain";
    /// `device_signals::names::kWindowsUserDomain`.
    pub const WINDOWS_USER_DOMAIN: &str = "windowsUserDomain";
}

/// Error strings that say why signal values were not returned.
pub mod errors {
    /// `device_signals::errors::kConsentRequired`.
    pub const CONSENT_REQUIRED: &str = "CONSENT_REQUIRED";
    /// `device_signals::errors::kInvalidUser`.
    pub const INVALID_USER: &str = "INVALID_USER";
    /// `device_signals::errors::kUnaffiliatedUser`.
    pub const UNAFFILIATED_USER: &str = "UNAFFILIATED_USER";
    /// `device_signals::errors::kUnsupported`.
    pub const UNSUPPORTED: &str = "UNSUPPORTED";
    /// `device_signals::errors::kMissingSystemService`.
    pub const MISSING_SYSTEM_SERVICE: &str = "MISSING_SYSTEM_SERVICE";
    /// `device_signals::errors::kMissingBundle`.
    pub const MISSING_BUNDLE: &str = "MISSING_BUNDLE";
    /// `device_signals::errors::kMissingParameters`.
    pub const MISSING_PARAMETERS: &str = "MISSING_PARAMETERS";
    /// `device_signals::errors::kParsingFailed`.
    pub const PARSING_FAILED: &str = "PARSING_FAILED";
    /// `device_signals::errors::kUnexpectedValue`.
    pub const UNEXPECTED_VALUE: &str = "UNEXPECTED_VALUE";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_errors_have_their_strings() {
        assert_eq!(names::AGENT_ID, "agentId");
        assert_eq!(names::CROWD_STRIKE, "crowdStrike");
        assert_eq!(names::WINDOWS_USER_DOMAIN, "windowsUserDomain");
        assert_eq!(errors::CONSENT_REQUIRED, "CONSENT_REQUIRED");
        assert_eq!(errors::UNEXPECTED_VALUE, "UNEXPECTED_VALUE");
    }

    #[test]
    fn all_names_are_distinct() {
        let all = [
            names::AGENT_ID,
            names::ALLOW_SCREEN_LOCK,
            names::ANTIVIRUS_STATE,
            names::APP_BOUND_ENCRYPTION_STATE,
            names::BROWSER_VERSION,
            names::BUILT_IN_DNS_CLIENT_ENABLED,
            names::CHROME_REMOTE_DESKTOP_APP_BLOCKED,
            names::CROWD_STRIKE,
            names::CUSTOMER_ID,
            names::DEVICE_AFFILIATION_IDS,
            names::DEVICE_HOST_NAME,
            names::DEVICE_MANUFACTURER,
            names::DEVICE_MODEL,
            names::DISK_ENCRYPTED,
            names::DISPLAY_NAME,
            names::DEVICE_ENROLLMENT_DOMAIN,
            names::OS_FIREWALL,
            names::IMEI,
            names::MAC_ADDRESSES,
            names::MEID,
            names::OS,
            names::OS_VERSION,
            names::PASSWORD_PROTECTION_WARNING_TRIGGER,
            names::PROFILE_AFFILIATION_IDS,
            names::REALTIME_URL_CHECK_MODE,
            names::SAFE_BROWSING_PROTECTION_LEVEL,
            names::SCREEN_LOCK_SECURED,
            names::SECURE_BOOT_ENABLED,
            names::SERIAL_NUMBER,
            names::SITE_ISOLATION_ENABLED,
            names::SYSTEM_DNS_SERVERS,
            names::TRIGGER,
            names::USER_ENROLLMENT_DOMAIN,
            names::VENDOR_ID,
            names::WINDOWS_MACHINE_DOMAIN,
            names::WINDOWS_USER_DOMAIN,
        ];
        let unique: std::collections::BTreeSet<&str> = all.iter().copied().collect();
        assert_eq!(unique.len(), all.len());
        assert_eq!(all.len(), 36);
    }
}
