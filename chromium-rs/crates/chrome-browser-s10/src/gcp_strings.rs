// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/credential_provider/common/gcp_strings.{h,cc}`.
//!
//! The constants of the Credential Provider for GCP. The C++ `wchar_t` strings
//! are all ASCII, so they are `&str` here.

/// `UiExitCodes`: the exit codes of the UI process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiExitCodes {
    /// The user completed the sign in successfully.
    UiecSuccess = 0,
    /// The sign in was aborted by the user.
    UiecAbort = 1,
    /// The sign in timed out.
    UiecTimeout = 2,
    /// The process was killed by the GCP.
    UiecKilled = 3,
    /// The email is not valid for the given user logging in.
    UiecEMailMissmatch = 4,
    /// The email domain is not an accepted domain.
    UiecInvalidEmailDomain = 5,
    /// Some signin data was missing.
    UiecMissingSigninData = 6,
}

/// `kUiecCount`: the number of exit codes.
pub const UIEC_COUNT: usize = 7;

// Names of keys returned on json data from UI process.
pub const KEY_EMAIL: &str = "email";
pub const KEY_PICTURE: &str = "picture";
pub const KEY_FULLNAME: &str = "full_name";
pub const KEY_ID: &str = "id";
pub const KEY_MDM_URL: &str = "mdm_url";
pub const KEY_MDM_ID_TOKEN: &str = "mdm_id_token";
pub const KEY_PASSWORD: &str = "password";
pub const KEY_REFRESH_TOKEN: &str = "refresh_token";
pub const KEY_ACCESS_TOKEN: &str = "access_token";
pub const KEY_MDM_ACCESS_TOKEN: &str = "mdm_access_token";
pub const KEY_SID: &str = "sid";
pub const KEY_TOKEN_HANDLE: &str = "token_handle";
pub const KEY_USERNAME: &str = "user_name";
pub const KEY_DOMAIN: &str = "domain";
pub const KEY_EXIT_CODE: &str = "exit_code";
/// AD attributes related to the device.
pub const KEY_IS_AD_JOINED_USER: &str = "is_ad_joined_user";

// Name of registry value that holds user properties.
pub const USER_TOKEN_HANDLE: &str = "th";
pub const USER_EMAIL: &str = "email";
pub const USER_ID: &str = "id";
pub const USER_PICTURE_URL: &str = "pic";

// Username, password and sid key for special GAIA account to run GLS.
pub const DEFAULT_GAIA_ACCOUNT_NAME: &str = "gaia";
/// The `L$` prefix means this secret can only be accessed locally.
pub const LSA_KEY_GAIA_USERNAME: &str = "L$GAIA_USERNAME";
pub const LSA_KEY_GAIA_PASSWORD: &str = "L$GAIA_PASSWORD";
pub const LSA_KEY_GAIA_SID: &str = "L$GAIA_SID";

// These two variables need to remain consistent.
pub const DESKTOP_NAME: &str = "Winlogon";
pub const DESKTOP_FULL_NAME: &str = "WinSta0\\Winlogon";

/// GUID used by Google Update client for GCPW application.
pub const GCPW_UPDATE_CLIENT_GUID: &str = "{32987697-A14E-4B89-84D6-630D5431E831}";

// Google Update related registry paths.
pub const REG_UPDATER_CLIENT_STATE_APP_PATH: &str =
    "SOFTWARE\\Google\\Update\\ClientState\\{32987697-A14E-4B89-84D6-630D5431E831}";
pub const REG_UPDATER_CLIENTS_APP_PATH: &str =
    "SOFTWARE\\Google\\Update\\Clients\\{32987697-A14E-4B89-84D6-630D5431E831}";
pub const REG_UNINSTALL_STRING_FIELD: &str = "UninstallString";
pub const REG_UNINSTALL_ARGUMENTS_FIELD: &str = "UninstallArguments";
pub const REG_USAGE_STATS_NAME: &str = "usagestats";
pub const REG_UPDATE_TRACKS_NAME: &str = "ap";
pub const REG_VERSION_NAME: &str = "pv";

// Registry keys to list GCPW in add/remove programs on Windows.
pub const REG_UNINSTALL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
pub const REG_UNINSTALL_PRODUCT: &str = "GCPW";
pub const REG_UNINSTALL_STRING: &str = "UninstallString";
pub const REG_UNINSTALL_DISPLAY_NAME: &str = "DisplayName";
pub const REG_INSTALL_LOCATION: &str = "InstallLocation";
pub const REG_DISPLAY_ICON: &str = "DisplayIcon";
pub const REG_NO_MODIFY: &str = "NoModify";
pub const REG_NO_REPAIR: &str = "NoRepair";
pub const REG_PUBLISHER_NAME: &str = "Publisher";
pub const REG_VERSION: &str = "Version";
pub const REG_DISPLAY_VERSION: &str = "DisplayVersion";
pub const REG_INSTALL_DATE: &str = "InstallDate";
pub const REG_VERSION_MAJOR: &str = "VersionMajor";
pub const REG_VERSION_MINOR: &str = "VersionMinor";
pub const REG_PUBLISHER: &str = "Google LLC";

// These are command line switches passed to chrome to start it as a process
// used as a logon stub.
pub const GCPW_SIGNIN_SWITCH: &str = "gcpw-signin";
pub const PREFILL_EMAIL_SWITCH: &str = "prefill-email";
pub const EMAIL_DOMAINS_SWITCH: &str = "email-domains";
pub const GAIA_ID_SWITCH: &str = "gaia-id";
pub const GCPW_ENDPOINT_PATH_SWITCH: &str = "gcpw-endpoint-path";
pub const GCPW_ADDITIONAL_OAUTH_SCOPES: &str = "gcpw-additional-oauth-scopes";
pub const SHOW_TOS_SWITCH: &str = "show_tos";
pub const ENABLE_GCPW_MODAL_DIALOG: &str = "enable-gcpw-modal-dialog";

// Parameter appended to sign in URL to pass valid signin domains to the inline
// login handler. These domains are separated by ','.
pub const EMAIL_DOMAINS_SIGNIN_PROMO_PARAMETER: &str = "emailDomains";
pub const EMAIL_DOMAINS_SEPARATOR: &str = ",";
pub const VALIDATE_GAIA_ID_SIGNIN_PROMO_PARAMETER: &str = "validate_gaia_id";
pub const GCPW_ENDPOINT_PATH_PROMO_PARAMETER: &str = "gcpw_endpoint_path";

// Crashpad related constants.
pub const RUN_AS_CRASHPAD_HANDLER_ENTRY_POINT: &str = "RunAsCrashpadHandler";

/// `rundll32` entry point that performs the post sign in actions.
pub const PERFORM_POST_SIGNIN_ACTIONS_ENTRY_POINT: &str = "PerformPostSigninActions";

// Flags to manipulate behavior of Chrome when importing credentials for the
// account signs in through GCPW.
pub const ALLOW_IMPORT_ONLY_ON_FIRST_RUN: &str = "allow_import_only_on_first_run";
pub const ALLOW_IMPORT_WHEN_PRIMARY_ACCOUNT_EXISTS: &str = "allow_import_when_primary_exists";

/// `kRegHkcuAccountsPath` when the build has Google Chrome branding
/// (`BUILDFLAG(GOOGLE_CHROME_BRANDING)`).
pub const REG_HKCU_ACCOUNTS_PATH_GOOGLE_CHROME_BRANDING: &str = "Software\\Google\\Accounts";
/// `kRegHkcuAccountsPath` in other builds.
pub const REG_HKCU_ACCOUNTS_PATH_OTHER_BRANDING: &str = "Software\\Chromium\\Accounts";

/// `kRegHkcuAccountsPath`, for the branding of the build.
pub fn reg_hkcu_accounts_path(google_chrome_branding: bool) -> &'static str {
    if google_chrome_branding {
        REG_HKCU_ACCOUNTS_PATH_GOOGLE_CHROME_BRANDING
    } else {
        REG_HKCU_ACCOUNTS_PATH_OTHER_BRANDING
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_are_numbered_in_order() {
        assert_eq!(UiExitCodes::UiecSuccess as usize, 0);
        assert_eq!(UiExitCodes::UiecMissingSigninData as usize, UIEC_COUNT - 1);
        assert_eq!(UIEC_COUNT, 7);
    }

    #[test]
    fn update_client_guid_is_in_the_registry_paths() {
        assert!(REG_UPDATER_CLIENT_STATE_APP_PATH.ends_with(GCPW_UPDATE_CLIENT_GUID));
        assert!(REG_UPDATER_CLIENTS_APP_PATH.ends_with(GCPW_UPDATE_CLIENT_GUID));
        assert_eq!(
            REG_UPDATER_CLIENTS_APP_PATH,
            "SOFTWARE\\Google\\Update\\Clients\\{32987697-A14E-4B89-84D6-630D5431E831}"
        );
    }

    #[test]
    fn keys_and_switches() {
        assert_eq!(KEY_IS_AD_JOINED_USER, "is_ad_joined_user");
        assert_eq!(KEY_USERNAME, "user_name");
        assert_eq!(EMAIL_DOMAINS_SEPARATOR, ",");
        assert_eq!(DESKTOP_FULL_NAME, "WinSta0\\Winlogon");
        assert_eq!(LSA_KEY_GAIA_SID, "L$GAIA_SID");
    }

    #[test]
    fn hkcu_accounts_path_depends_on_branding() {
        assert_eq!(reg_hkcu_accounts_path(true), "Software\\Google\\Accounts");
        assert_eq!(
            reg_hkcu_accounts_path(false),
            "Software\\Chromium\\Accounts"
        );
    }
}
