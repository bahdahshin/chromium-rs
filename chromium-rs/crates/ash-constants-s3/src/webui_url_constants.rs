// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome://` host names and URLs of `ash/constants/webui_url_constants.h`,
//! and `IsSystemWebUIHost` of `webui_url_constants.cc`.

use crate::chrome_webui_url_constants as chrome_urls;

pub const CHROME_UI_ACCOUNT_MANAGER_ERROR_HOST: &str = "account-manager-error";
pub const CHROME_UI_ACCOUNT_MANAGER_ERROR_URL: &str = "chrome://account-manager-error";
pub const CHROME_UI_ACCOUNT_MIGRATION_WELCOME_HOST: &str = "account-migration-welcome";
pub const CHROME_UI_ACCOUNT_MIGRATION_WELCOME_URL: &str = "chrome://account-migration-welcome";
pub const CHROME_UI_ADD_SUPERVISION_HOST: &str = "add-supervision";
pub const CHROME_UI_ADD_SUPERVISION_URL: &str = "chrome://add-supervision/";
pub const CHROME_UI_APP_DISABLED_HOST: &str = "app-disabled";
pub const CHROME_UI_APP_DISABLED_URL: &str = "chrome://app-disabled";
pub const CHROME_UI_APP_INSTALL_DIALOG_HOST: &str = "app-install-dialog";
pub const CHROME_UI_APP_INSTALL_DIALOG_URL: &str = "chrome://app-install-dialog/";
pub const CHROME_UI_ARC_OVERVIEW_TRACING_HOST: &str = "arc-overview-tracing";
pub const CHROME_UI_ARC_POWER_CONTROL_HOST: &str = "arc-power-control";
pub const CHROME_UI_BLUETOOTH_PAIRING_HOST: &str = "bluetooth-pairing";
pub const CHROME_UI_BLUETOOTH_PAIRING_URL: &str = "chrome://bluetooth-pairing/";
pub const CHROME_UI_BOREALIS_CREDITS_HOST: &str = "borealis-credits";
pub const CHROME_UI_CHROME_OS_ASSET_HOST: &str = "chromeos-asset";
pub const CHROME_UI_CLOUD_UPLOAD_HOST: &str = "cloud-upload";
pub const CHROME_UI_CLOUD_UPLOAD_URL: &str = "chrome://cloud-upload/";
pub const CHROME_UI_CONFIRM_PASSWORD_CHANGE_HOST: &str = "confirm-password-change";
pub const CHROME_UI_CONFIRM_PASSWORD_CHANGE_URL: &str = "chrome://confirm-password-change";
pub const CHROME_UI_CROSTINI_CREDITS_HOST: &str = "crostini-credits";
pub const CHROME_UI_CROSTINI_CREDITS_URL16: &[u16] = &[
    0x0063, 0x0068, 0x0072, 0x006f, 0x006d, 0x0065, 0x003a, 0x002f, 0x002f, 0x0063, 0x0072, 0x006f,
    0x0073, 0x0074, 0x0069, 0x006e, 0x0069, 0x002d, 0x0063, 0x0072, 0x0065, 0x0064, 0x0069, 0x0074,
    0x0073, 0x002f,
];
pub const CHROME_UI_CROSTINI_INSTALLER_HOST: &str = "crostini-installer";
pub const CHROME_UI_CROSTINI_INSTALLER_URL: &str = "chrome://crostini-installer";
pub const CHROME_UI_CRYPTOHOME_HOST: &str = "cryptohome";
pub const CHROME_UI_DLP_INTERNALS_HOST: &str = "dlp-internals";
pub const CHROME_UI_DRIVE_INTERNALS_HOST: &str = "drive-internals";
pub const CHROME_UI_ECHO_LEARN_MORE_URL: &str = "chrome://help-app/help/sub/3399709/id/2703646";
pub const CHROME_UI_EMOJI_PICKER_HOST: &str = "emoji-picker";
pub const CHROME_UI_EMOJI_PICKER_URL: &str = "chrome://emoji-picker/";
pub const CHROME_UI_ENTERPRISE_REPORTING_HOST: &str = "enterprise-reporting";
pub const CHROME_UI_EXTENDED_UPDATES_DIALOG_HOST: &str = "extended-updates-dialog";
pub const CHROME_UI_EXTENDED_UPDATES_DIALOG_URL: &str = "chrome://extended-updates-dialog";
pub const CHROME_UI_FLOATING_WORKSPACE_DIALOG_HOST: &str = "floating-workspace";
pub const CHROME_UI_FLOATING_WORKSPACE_DIALOG_URL: &str = "chrome://floating-workspace";
pub const CHROME_UI_FOCUS_MODE_MEDIA_HOST: &str = "focus-mode-media";
pub const CHROME_UI_FOCUS_MODE_MEDIA_URL: &str = "chrome://focus-mode-media";
pub const CHROME_UI_FOCUS_MODE_PLAYER_HOST: &str = "focus-mode-player";
pub const CHROME_UI_FOCUS_MODE_PLAYER_URL: &str = "chrome-untrusted://focus-mode-player/";
pub const CHROME_UI_HEALTHD_INTERNALS_HOST: &str = "healthd-internals";
pub const CHROME_UI_INTERNET_CONFIG_DIALOG_HOST: &str = "internet-config-dialog";
pub const CHROME_UI_INTERNET_CONFIG_DIALOG_URL: &str = "chrome://internet-config-dialog/";
pub const CHROME_UI_INTERNET_DETAIL_DIALOG_HOST: &str = "internet-detail-dialog";
pub const CHROME_UI_INTERNET_DETAIL_DIALOG_URL: &str = "chrome://internet-detail-dialog/";
pub const CHROME_UI_KERBEROS_IN_BROWSER_HOST: &str = "kerberos-in-browser";
pub const CHROME_UI_KERBEROS_IN_BROWSER_URL: &str = "chrome://kerberos-in-browser";
pub const CHROME_UI_LAUNCHER_INTERNALS_HOST: &str = "launcher-internals";
pub const CHROME_UI_LOCAL_FILES_MIGRATION_HOST: &str = "local-files-migration";
pub const CHROME_UI_LOCAL_FILES_MIGRATION_URL: &str = "chrome://local-files-migration/";
pub const CHROME_UI_LOCK_SCREEN_NETWORK_HOST: &str = "lock-network";
pub const CHROME_UI_LOCK_SCREEN_NETWORK_URL: &str = "chrome://lock-network";
pub const CHROME_UI_LOCK_SCREEN_START_REAUTH_HOST: &str = "lock-reauth";
pub const CHROME_UI_LOCK_SCREEN_START_REAUTH_URL: &str = "chrome://lock-reauth";
pub const CHROME_UI_MOBILE_SETUP_HOST: &str = "mobilesetup";
pub const CHROME_UI_MOBILE_SETUP_URL: &str = "chrome://mobilesetup/";
pub const CHROME_UI_MULTI_DEVICE_INTERNALS_HOST: &str = "multidevice-internals";
pub const CHROME_UI_MULTI_DEVICE_SETUP_HOST: &str = "multidevice-setup";
pub const CHROME_UI_MULTI_DEVICE_SETUP_URL: &str = "chrome://multidevice-setup";
pub const CHROME_UI_NEARBY_SHARE_HOST: &str = "nearby";
pub const CHROME_UI_NEARBY_SHARE_URL: &str = "chrome://nearby/";
pub const CHROME_UI_NETWORK_HOST: &str = "network";
pub const CHROME_UI_NOTIFICATION_TESTER_HOST: &str = "notification-tester";
pub const CHROME_UI_OFFICE_FALLBACK_HOST: &str = "office-fallback";
pub const CHROME_UI_OFFICE_FALLBACK_URL: &str = "chrome://office-fallback/";
pub const CHROME_UI_OOBE_HOST: &str = "oobe";
pub const CHROME_UI_OOBE_URL: &str = "chrome://oobe/";
pub const CHROME_UIOS_CREDITS_HOST: &str = "os-credits";
pub const CHROME_UIOS_CREDITS_URL: &str = "chrome://os-credits/";
pub const CHROME_UIOS_CREDITS_URL16: &[u16] = &[
    0x0063, 0x0068, 0x0072, 0x006f, 0x006d, 0x0065, 0x003a, 0x002f, 0x002f, 0x006f, 0x0073, 0x002d,
    0x0063, 0x0072, 0x0065, 0x0064, 0x0069, 0x0074, 0x0073, 0x002f,
];
pub const CHROME_UIOS_GESTURE_EDUCATION_HELP_URL: &str =
    "chrome://help-app/help/sub/3399710/id/9739838";
pub const CHROME_UIOS_SETTINGS_HOST: &str = "os-settings";
pub const CHROME_UIOS_SETTINGS_URL: &str = "chrome://os-settings/";
pub const CHROME_UI_PARENT_ACCESS_HOST: &str = "parent-access";
pub const CHROME_UI_PARENT_ACCESS_URL: &str = "chrome://parent-access/";
pub const CHROME_UI_PASSWORD_CHANGE_HOST: &str = "password-change";
pub const CHROME_UI_PASSWORD_CHANGE_URL: &str = "chrome://password-change";
pub const CHROME_UI_POWER_HOST: &str = "power";
pub const CHROME_UI_REMOTE_MANAGEMENT_CURTAIN_HOST: &str = "security-curtain";
pub const CHROME_UI_SANITIZE_APP_HOST: &str = "sanitize";
pub const CHROME_UI_SANITIZE_APP_URL: &str = "chrome://sanitize";
pub const CHROME_UI_SENSOR_INFO_HOST: &str = "sensor-info";
pub const CHROME_UI_SET_TIME_HOST: &str = "set-time";
pub const CHROME_UI_SET_TIME_URL: &str = "chrome://set-time/";
pub const CHROME_UI_SMB_CREDENTIALS_HOST: &str = "smb-credentials-dialog";
pub const CHROME_UI_SMB_CREDENTIALS_URL: &str = "chrome://smb-credentials-dialog/";
pub const CHROME_UI_SMB_SHARE_HOST: &str = "smb-share-dialog";
pub const CHROME_UI_SMB_SHARE_URL: &str = "chrome://smb-share-dialog/";
pub const CHROME_UI_SYS_INTERNALS_HOST: &str = "sys-internals";
pub const CHROME_UI_TERMS_OEM_EULA_URL_PATH: &str = "oem";
pub const CHROME_UI_TERMS_ARC_TERMS_URL_PATH: &str = "arc/terms";
pub const CHROME_UI_TERMS_ARC_PRIVACY_POLICY_URL_PATH: &str = "arc/privacy_policy";
pub const CHROME_UI_UNTRUSTED_CROSH_HOST: &str = "crosh";
pub const CHROME_UI_UNTRUSTED_CROSH_URL: &str = "chrome-untrusted://crosh/";
pub const CHROME_UI_UNTRUSTED_TERMINAL_HOST: &str = "terminal";
pub const CHROME_UI_UNTRUSTED_TERMINAL_URL: &str = "chrome-untrusted://terminal/";
pub const CHROME_UI_URGENT_PASSWORD_EXPIRY_NOTIFICATION_HOST: &str =
    "urgent-password-expiry-notification";
pub const CHROME_UI_URGENT_PASSWORD_EXPIRY_NOTIFICATION_URL: &str =
    "chrome://urgent-password-expiry-notification/";
pub const CHROME_UI_USER_IMAGE_HOST: &str = "userimage";
/// The hosts that `IsSystemWebUIHost` accepts, in the order of the C++ set.
const SYSTEM_WEB_UI_HOSTS: &[&str] = &[
    CHROME_UI_ACCOUNT_MANAGER_ERROR_HOST,
    CHROME_UI_ACCOUNT_MIGRATION_WELCOME_HOST,
    CHROME_UI_ADD_SUPERVISION_HOST,
    CHROME_UI_APP_INSTALL_DIALOG_HOST,
    CHROME_UI_BLUETOOTH_PAIRING_HOST,
    CHROME_UI_BOREALIS_CREDITS_HOST,
    chrome_urls::CHROME_UI_CERTIFICATE_MANAGER_HOST,
    CHROME_UI_CLOUD_UPLOAD_HOST,
    CHROME_UI_CROSTINI_CREDITS_HOST,
    CHROME_UI_CROSTINI_INSTALLER_HOST,
    CHROME_UI_CRYPTOHOME_HOST,
    CHROME_UI_EMOJI_PICKER_HOST,
    CHROME_UI_EXTENDED_UPDATES_DIALOG_HOST,
    CHROME_UI_INTERNET_CONFIG_DIALOG_HOST,
    CHROME_UI_INTERNET_DETAIL_DIALOG_HOST,
    CHROME_UI_LOCK_SCREEN_NETWORK_HOST,
    CHROME_UI_LOCK_SCREEN_START_REAUTH_HOST,
    CHROME_UI_MOBILE_SETUP_HOST,
    CHROME_UI_MULTI_DEVICE_SETUP_HOST,
    CHROME_UI_NETWORK_HOST,
    CHROME_UI_NOTIFICATION_TESTER_HOST,
    CHROME_UI_OOBE_HOST,
    CHROME_UIOS_CREDITS_HOST,
    CHROME_UIOS_SETTINGS_HOST,
    CHROME_UI_PASSWORD_CHANGE_HOST,
    CHROME_UI_POWER_HOST,
    CHROME_UI_SET_TIME_HOST,
    CHROME_UI_SMB_CREDENTIALS_HOST,
    CHROME_UI_SMB_SHARE_HOST,
];

/// `ash::IsSystemWebUIHost`: whether `host` is the host of a system WebUI page.
pub fn is_system_web_ui_host(host: &str) -> bool {
    SYSTEM_WEB_UI_HOSTS.contains(&host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_hosts_are_accepted() {
        assert!(is_system_web_ui_host("network"));
        assert!(is_system_web_ui_host("oobe"));
        assert!(is_system_web_ui_host("certificate-manager"));
        assert!(is_system_web_ui_host("os-settings"));
        assert!(is_system_web_ui_host("smb-share-dialog"));
    }

    #[test]
    fn other_hosts_are_refused() {
        // The settings page is not in the list.
        assert!(!is_system_web_ui_host("settings"));
        assert!(!is_system_web_ui_host(""));
        assert!(!is_system_web_ui_host("Network"));
        assert!(!is_system_web_ui_host("network/"));
        assert!(!is_system_web_ui_host("chrome://network"));
    }

    #[test]
    fn urls_and_hosts_keep_their_text() {
        assert_eq!(CHROME_UI_OOBE_URL, "chrome://oobe/");
        assert_eq!(CHROME_UI_OOBE_HOST, "oobe");
        assert_eq!(CHROME_UI_UNTRUSTED_CROSH_URL, "chrome-untrusted://crosh/");
        assert_eq!(CHROME_UI_CRYPTOHOME_HOST, "cryptohome");
    }

    #[test]
    fn utf16_constant_has_the_same_units() {
        let units: Vec<u16> = "chrome://os-credits/".encode_utf16().collect();
        assert_eq!(CHROME_UIOS_CREDITS_URL16, units.as_slice());
    }
}
