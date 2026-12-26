// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/constants.h` and `chrome/updater/constants_prod.cc`.
//!
//! The values are the ones of the Linux and ChromeOS builds. The
//! preprocessor branches for Windows and Apple are left out, except where a
//! Linux value is the other branch, such as the `#else` values of the policy
//! source names. The C++ `char[]` strings are `&str`, and `kUTF8BOM` is bytes.
//! The `k` prefix is dropped and the names are in SCREAMING_SNAKE_CASE.

use chromium_base::time::TimeDelta;
use components_update_client_s1::update_client_errors::InstallError;

/// `kExecutableSuffix` in `constants_prod.cc`: empty on this platform.
pub const EXECUTABLE_SUFFIX: &str = "";

/// `updater::UninstallPingReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum UninstallPingReason {
    Uninstalled = 0,
    UserNotAnOwner = 1,
    NoAppsRemain = 2,
    NeverHadApps = 3,
}

pub const INSTALLER_VERSION: &str = "installer_version";
pub const EXECUTABLE_NAME: &str = "updater";
pub const UNINSTALL_COMPANION_APP_SWITCH: &str = "uninstall";
pub const NULL_VERSION: &str = "0.0.0.0";
pub const SERVER_SWITCH: &str = "server";
pub const SERVER_SERVICE_SWITCH: &str = "service";
pub const SERVER_UPDATE_SERVICE_INTERNAL_SWITCH_VALUE: &str = "update-internal";
pub const SERVER_UPDATE_SERVICE_SWITCH_VALUE: &str = "update";
pub const WINDOWS_SERVICE_SWITCH: &str = "windows-service";
pub const COM_SERVICE_SWITCH: &str = "com-service";
pub const CRASH_ME_SWITCH: &str = "crash-me";
pub const CRASH_HANDLER_SWITCH: &str = "crash-handler";
pub const UPDATE_SWITCH: &str = "update";
pub const UPDATE_APPS_SWITCH: &str = "update-apps";
pub const PATCH_WORKER_SWITCH: &str = "patch-worker";
pub const UNZIP_WORKER_SWITCH: &str = "unzip-worker";
pub const NET_WORKER_SWITCH: &str = "net-worker";
pub const INSTALL_SWITCH: &str = "install";
pub const EULA_REQUIRED_SWITCH: &str = "eularequired";
pub const OEM_SWITCH: &str = "oem";
pub const INSTALLER_DATA_SWITCH: &str = "installerdata";
pub const UNINSTALL_SWITCH: &str = "uninstall";
pub const UNINSTALL_SELF_SWITCH: &str = "uninstall-self";
pub const UNINSTALL_IF_UNUSED_SWITCH: &str = "uninstall-if-unused";
pub const SKIP_UNINSTALL_SCRIPT_SWITCH: &str = "skip-uninstall-script";
pub const WAKE_SWITCH: &str = "wake";
pub const WAKE_ALL_SWITCH: &str = "wake-all";
pub const SYSTEM_SWITCH: &str = "system";
pub const TEST_SWITCH: &str = "test";
pub const RECOVER_SWITCH: &str = "recover";
pub const FORCE_INSTALL_SWITCH: &str = "force-install";
pub const BROWSER_VERSION_SWITCH: &str = "browser-version";
pub const SESSION_ID_SWITCH: &str = "sessionid";
pub const APP_GUID_SWITCH: &str = "appguid";
pub const MONITOR_SELF_SWITCH: &str = "monitor-self";
pub const MONITOR_SELF_SWITCH_ARGUMENT: &str = "monitor-self-argument";
pub const INIT_DONE_NOTIFIER_SWITCH: &str = "init-done-notifier";
pub const ENABLE_LOGGING_SWITCH: &str = "enable-logging";
pub const LOGGING_MODULE_SWITCH: &str = "vmodule";
pub const LOGGING_MODULE_SWITCH_VALUE: &str =
    "*/components/update_client/*=2,*/chrome/enterprise_companion/*=2,*/chrome/updater/*=2";
pub const APP_ID_SWITCH: &str = "app-id";
pub const APP_VERSION_SWITCH: &str = "app-version";
pub const HEALTH_CHECK_SWITCH: &str = "healthcheck";
pub const ENTERPRISE_SWITCH: &str = "enterprise";
pub const SILENT_SWITCH: &str = "silent";
pub const SILENT_SWITCH_VALUE_ALLOW_UAC: &str = "allow-uac";
pub const ALWAYS_LAUNCH_CMD_SWITCH: &str = "alwayslaunchcmd";
pub const HANDOFF_SWITCH: &str = "handoff";
pub const OFFLINE_DIR_SWITCH: &str = "offlinedir";
pub const APP_ARGS_SWITCH: &str = "appargs";
pub const CMD_LINE_EXPECT_ELEVATED: &str = "expect-elevated";
pub const CMD_LINE_EXPECT_DE_ELEVATED: &str = "expect-de-elevated";
pub const CMD_LINE_PREFERS_USER: &str = "prefers-user";
pub const INSTALL_SOURCE_SWITCH: &str = "installsource";
pub const WEB_VIEW_UI_SWITCH: &str = "webviewui";
pub const APPS_DIR: &str = "apps";
pub const UNINSTALL_SCRIPT: &str = "uninstall.cmd";
pub const DEV_OVERRIDE_KEY_URL: &str = "url";
pub const DEV_OVERRIDE_KEY_CRASH_UPLOAD_URL: &str = "crash_upload_url";
pub const DEV_OVERRIDE_KEY_APP_LOGO_URL: &str = "app_logo_url";
pub const DEV_OVERRIDE_KEY_EVENT_LOGGING_URL: &str = "event_logging_url";
pub const DEV_OVERRIDE_KEY_USE_CUP: &str = "use_cup";
pub const DEV_OVERRIDE_KEY_INITIAL_DELAY: &str = "initial_delay";
pub const DEV_OVERRIDE_KEY_SERVER_KEEP_ALIVE_SECONDS: &str = "server_keep_alive";
pub const DEV_OVERRIDE_KEY_CRX_VERIFIER_FORMAT: &str = "crx_verifier_format";
pub const DEV_OVERRIDE_KEY_CRX_PUBLIC_KEY_HASH: &str = "crx_public_key_hash";
pub const DEV_OVERRIDE_KEY_MINUMUM_EVENT_LOGGING_COOLDOWN_SECONDS: &str =
    "minimum_event_logging_cooldown_seconds";
pub const DEV_OVERRIDE_KEY_EVENT_LOGGING_PERMISSION_PROVIDER_APP_ID: &str =
    "event_logging_permission_provider_app_id";
pub const DEV_OVERRIDE_KEY_DICT_POLICIES: &str = "dict_policies";
pub const DEV_OVERRIDE_KEY_OVERINSTALL_TIMEOUT: &str = "overinstall_timeout";
pub const DEV_OVERRIDE_KEY_IDLE_CHECK_PERIOD_SECONDS: &str = "idle_check_period";
pub const DEV_OVERRIDE_KEY_MANAGED_DEVICE: &str = "managed_device";
pub const DEV_OVERRIDE_KEY_ENABLE_DIFF_UPDATES: &str = "enable_diff_updates";
pub const DEV_OVERRIDE_KEY_CECA_CONNECTION_TIMEOUT: &str = "ceca_connection_timeout";
pub const WAIT_FOR_APP_INSTALLER: TimeDelta = TimeDelta::from_minutes(15);
pub const WAIT_FOR_SETUP_LOCK: TimeDelta = TimeDelta::from_secs(5);
pub const DEFAULT_LAST_CHECK_PERIOD: TimeDelta = TimeDelta::from_minutes(270);
pub const MINIMUM_EVENT_LOGGING_COOLDOWN: TimeDelta = TimeDelta::from_minutes(15);
pub const UPDATE_CHECK_MIN_DELAY_FACTOR: f64 = 1.0;
pub const UPDATE_CHECK_MAX_DELAY_FACTOR: f64 = 1.2;
pub const PROBABILITY_OF_INCREASED_DELAY: f64 = 0.1;
pub const CUSTOM_INSTALL_ERROR_BASE: i32 = InstallError::CustomErrorBase as i32 + 74000;
pub const ERROR_APPLICATION_INSTALLER_FAILED: i32 = CUSTOM_INSTALL_ERROR_BASE + 3;
pub const ERROR_MISSING_INSTALL_PARAMS: i32 = CUSTOM_INSTALL_ERROR_BASE + 1;
pub const ERROR_INVALID_FILE_EXTENSION: i32 = CUSTOM_INSTALL_ERROR_BASE + 4;
pub const ERROR_APP_COMMAND_LAUNCH_FAILED: i32 = CUSTOM_INSTALL_ERROR_BASE + 5;
pub const ERROR_APP_COMMAND_TIMED_OUT: i32 = CUSTOM_INSTALL_ERROR_BASE + 6;
pub const UPDATER_ERROR_BASE: i32 = 0;
pub const ERROR_OK: i32 = 0;
pub const ERROR_FAILED_TO_LOCK_PREFS_MUTEX: i32 = UPDATER_ERROR_BASE + 1;
pub const ERROR_FAILED_TO_SWAP: i32 = UPDATER_ERROR_BASE + 2;
pub const ERROR_REGISTRATION_FAILED: i32 = UPDATER_ERROR_BASE + 3;
pub const ERROR_PERMISSION_DENIED: i32 = UPDATER_ERROR_BASE + 4;
pub const ERROR_WAIT_FAILED_UNINSTALL: i32 = UPDATER_ERROR_BASE + 5;
pub const ERROR_WAIT_FAILED_INSTALL: i32 = UPDATER_ERROR_BASE + 6;
pub const ERROR_PATH_SERVICE_FAILED: i32 = UPDATER_ERROR_BASE + 7;
pub const ERROR_COM_INITIALIZATION_FAILED: i32 = UPDATER_ERROR_BASE + 8;
pub const ERROR_UNKNOWN_COMMAND_LINE: i32 = UPDATER_ERROR_BASE + 9;
pub const ERROR_NO_VERSIONED_DIRECTORY: i32 = UPDATER_ERROR_BASE + 11;
pub const ERROR_NO_BASE_DIRECTORY: i32 = UPDATER_ERROR_BASE + 12;
pub const ERROR_PATH_TOO_LONG: i32 = UPDATER_ERROR_BASE + 13;
pub const ERROR_PROCESS_LAUNCH_FAILED: i32 = UPDATER_ERROR_BASE + 14;
pub const ERROR_FAILED_TO_COPY_BUNDLE: i32 = UPDATER_ERROR_BASE + 15;
pub const ERROR_FAILED_TO_DELETE_FOLDER: i32 = UPDATER_ERROR_BASE + 16;
pub const ERROR_FAILED_TO_DELETE_DATA_FOLDER: i32 = UPDATER_ERROR_BASE + 17;
pub const ERROR_FAILED_TO_GET_VERSIONED_INSTALL_DIRECTORY: i32 = UPDATER_ERROR_BASE + 18;
pub const ERROR_FAILED_TO_GET_INSTALL_DIR: i32 = UPDATER_ERROR_BASE + 19;
pub const ERROR_FAILED_TO_REMOVE_ACTIVE_UPDATE_SERVICE_JOB_FROM_LAUNCHD: i32 =
    UPDATER_ERROR_BASE + 20;
pub const ERROR_FAILED_TO_REMOVE_CANDIDATE_UPDATE_SERVICE_JOB_FROM_LAUNCHD: i32 =
    UPDATER_ERROR_BASE + 21;
pub const ERROR_FAILED_TO_REMOVE_UPDATE_SERVICE_INTERNAL_JOB_FROM_LAUNCHD: i32 =
    UPDATER_ERROR_BASE + 22;
pub const ERROR_FAILED_TO_REMOVE_WAKE_JOB_FROM_LAUNCHD: i32 = UPDATER_ERROR_BASE + 23;
pub const ERROR_FAILED_TO_CREATE_UPDATE_SERVICE_LAUNCHD_JOB_PLIST: i32 = UPDATER_ERROR_BASE + 24;
pub const ERROR_FAILED_TO_CREATE_VERSIONED_UPDATE_SERVICE_LAUNCHD_JOB_PLIST: i32 =
    UPDATER_ERROR_BASE + 25;
pub const ERROR_FAILED_TO_CREATE_UPDATE_SERVICE_INTERNAL_LAUNCHD_JOB_PLIST: i32 =
    UPDATER_ERROR_BASE + 26;
pub const ERROR_FAILED_TO_CREATE_WAKE_LAUNCHD_JOB_PLIST: i32 = UPDATER_ERROR_BASE + 27;
pub const ERROR_FAILED_TO_START_LAUNCHD_ACTIVE_SERVICE_JOB: i32 = UPDATER_ERROR_BASE + 28;
pub const ERROR_FAILED_TO_START_LAUNCHD_VERSIONED_SERVICE_JOB: i32 = UPDATER_ERROR_BASE + 29;
pub const ERROR_FAILED_TO_START_LAUNCHD_UPDATE_SERVICE_INTERNAL_JOB: i32 = UPDATER_ERROR_BASE + 30;
pub const ERROR_FAILED_TO_START_LAUNCHD_WAKE_JOB: i32 = UPDATER_ERROR_BASE + 31;
pub const ERROR_FAILED_AWAITING_LAUNCHD_UPDATE_SERVICE_INTERNAL_JOB: i32 = UPDATER_ERROR_BASE + 32;
pub const ERROR_DM_REGISTRATION_FAILED: i32 = UPDATER_ERROR_BASE + 33;
pub const ERROR_FAILED_TO_INSTALL_LEGACY_UPDATER: i32 = UPDATER_ERROR_BASE + 34;
pub const ERROR_IPC_DISCONNECT: i32 = UPDATER_ERROR_BASE + 35;
pub const ERROR_FAILED_TO_COPY_BINARY: i32 = UPDATER_ERROR_BASE + 36;
pub const ERROR_FAILED_TO_DELETE_SOCKET: i32 = UPDATER_ERROR_BASE + 37;
pub const ERROR_FAILED_TO_LINK_CURRENT: i32 = UPDATER_ERROR_BASE + 38;
pub const ERROR_FAILED_TO_RENAME_CURRENT: i32 = UPDATER_ERROR_BASE + 39;
pub const ERROR_FAILED_TO_INSTALL_SYSTEMD_UNIT: i32 = UPDATER_ERROR_BASE + 40;
pub const ERROR_FAILED_TO_REMOVE_SYSTEMD_UNIT: i32 = UPDATER_ERROR_BASE + 41;
pub const ERROR_WRONG_USER: i32 = UPDATER_ERROR_BASE + 42;
pub const ERROR_FAILED_TO_GET_SETUP_FILES: i32 = UPDATER_ERROR_BASE + 43;
pub const ERROR_FAILED_TO_RUN_INSTALL_LIST: i32 = UPDATER_ERROR_BASE + 44;
pub const ERROR_IDLE: i32 = UPDATER_ERROR_BASE + 45;
pub const ERROR_EULA_REQUIRED: i32 = UPDATER_ERROR_BASE + 46;
pub const ERROR_UNSUPPORTED_OPERATING_SYSTEM: i32 = UPDATER_ERROR_BASE + 47;
pub const ERROR_TAG_PARSING: i32 = UPDATER_ERROR_BASE + 50;
pub const ERROR_CREATING_TEMP_DIR: i32 = UPDATER_ERROR_BASE + 60;
pub const ERROR_UNPACKING_RESOURCE: i32 = UPDATER_ERROR_BASE + 61;
pub const ERROR_INITIALIZING_BACKUP_DIR: i32 = UPDATER_ERROR_BASE + 62;
pub const ERROR_GETTING_UPDATER_PATH: i32 = UPDATER_ERROR_BASE + 71;
pub const ERROR_STATTING_PATH: i32 = UPDATER_ERROR_BASE + 72;
pub const ERROR_LAUNCHING_PROCESS: i32 = UPDATER_ERROR_BASE + 73;
pub const ERROR_PATH_OWNERSHIP_MISMATCH: i32 = UPDATER_ERROR_BASE + 74;
pub const ERROR_FAILED_TO_LOCK_SETUP_MUTEX: i32 = UPDATER_ERROR_BASE + 75;
pub const ERROR_MOJO_CONNECTION_FAILURE: i32 = UPDATER_ERROR_BASE + 76;
pub const ERROR_MOJO_REQUEST_REJECTED: i32 = UPDATER_ERROR_BASE + 77;
pub const ERROR_NO_CONSOLE_USER: i32 = UPDATER_ERROR_BASE + 78;
pub const ERROR_POLICY_FETCH_FAILED: i32 = UPDATER_ERROR_BASE + 79;
pub const ERROR_FAILED_TO_UNINSTALL_COMPANION_APP: i32 = UPDATER_ERROR_BASE + 80;
pub const ERROR_FAILED_TO_UNINSTALL_OTHER_VERSION: i32 = UPDATER_ERROR_BASE + 81;
pub const ERROR_NO_OBSERVER_COMPLETION_INFO: i32 = UPDATER_ERROR_BASE + 82;
pub const ERROR_NO_APPS: i32 = UPDATER_ERROR_BASE + 83;
pub const ERROR_PATH_REFERENCES_PARENT: i32 = UPDATER_ERROR_BASE + 84;
pub const ERROR_FAILED_TO_DROP_PRIVILEGES: i32 = UPDATER_ERROR_BASE + 85;
pub const ERROR_FAILED_TO_CREATE_LOCAL_PREFS: i32 = UPDATER_ERROR_BASE + 86;
pub const ERROR_NO_ERROR_CODE: i32 = UPDATER_ERROR_BASE + 87;
pub const MAX_AUTO_UPDATE_CHECK_PERIOD_MINUTES: i32 = 43200;
pub const MAX_UPDATES_SUPPRESSED_DURATION_MINUTES: i32 = 960;
pub const PROXY_MODE_DIRECT: &str = "direct";
pub const PROXY_MODE_AUTO_DETECT: &str = "auto_detect";
pub const PROXY_MODE_PAC_SCRIPT: &str = "pac_script";
pub const PROXY_MODE_FIXED_SERVERS: &str = "fixed_servers";
pub const PROXY_MODE_SYSTEM: &str = "system";
pub const DOWNLOAD_PREFERENCE_CACHEABLE: &str = "cacheable";
pub const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";
pub const POLICY_NOT_SET: i32 = -1;
pub const POLICY_DISABLED: i32 = 0;
pub const POLICY_ENABLED: i32 = 1;
pub const POLICY_ENABLED_MACHINE_ONLY: i32 = 4;
pub const POLICY_MANUAL_UPDATES_ONLY: i32 = 2;
pub const POLICY_AUTOMATIC_UPDATES_ONLY: i32 = 3;
pub const POLICY_FORCE_INSTALL_MACHINE: i32 = 5;
pub const POLICY_FORCE_INSTALL_USER: i32 = 6;
pub const INSTALL_POLICY_DEFAULT: bool = POLICY_ENABLED != 0;
pub const UPDATE_POLICY_DEFAULT: bool = POLICY_ENABLED != 0;
pub const SOURCE_DM_POLICY_MANAGER: &str = "Device Management";
pub const SOURCE_DEFAULT_VALUES_POLICY_MANAGER: &str = "Default";
pub const SOURCE_DICT_VALUES_POLICY_MANAGER: &str = "DictValuePolicy";
pub const PLATFORM_POLICY_MANAGER_DEFINED: bool = false;
pub const SOURCE_PLATFORM_POLICY_MANAGER: &str = "not-defined";
pub const CLOUD_POLICY_OVERRIDES_PLATFORM_POLICY_DEFAULT_VALUE: bool = true;
pub const ERROR_FAILED_TO_MOVE_DOWNLOADED_FILE: i32 = 5;
pub const ERROR_FAILED_TO_WRITE_FILE: i32 = 6;
pub const INITIAL_DELAY: TimeDelta = TimeDelta::from_secs(1);
pub const SERVER_KEEP_ALIVE_TIME: TimeDelta = TimeDelta::from_secs(10);
pub const CECA_CONNECTION_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);
pub const CECA_RPC_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);
pub const MAX_SERVER_STARTS_BEFORE_FIRST_REG: i32 = 24;
pub const NUM_ALREADY_RUNNING_MAX_TRIES: i32 = 4;
pub const ALREADY_RUNNING_RETRY_INITIAL_DELAY: TimeDelta = TimeDelta::from_secs(5);
pub const GOOPDATE_E_NO_UPDATE_RESPONSE: i32 = 0x80040809_u32 as i32;
pub const GOOPDATE_E_OS_NOT_SUPPORTED: i32 = 0x80040811_u32 as i32;
pub const GOOPDATE_E_APP_INSTALL_DISABLED_BY_POLICY: i32 = 0x80040812_u32 as i32;
pub const GOOPDATE_E_APP_UPDATE_DISABLED_BY_POLICY: i32 = 0x80040813_u32 as i32;
pub const GOOPDATE_E_APP_UPDATE_DISABLED_BY_POLICY_MANUAL: i32 = 0x8004081f_u32 as i32;
pub const GOOPDATEINSTALL_E_FILENAME_INVALID: i32 = 0x80040900_u32 as i32;
pub const GOOPDATEINSTALL_E_INSTALLER_FAILED_START: i32 = 0x80040901_u32 as i32;
pub const GOOPDATEINSTALL_E_INSTALLER_FAILED: i32 = 0x80040902_u32 as i32;
pub const GOOPDATEINSTALL_E_INSTALLER_TIMED_OUT: i32 = 0x80040904_u32 as i32;
pub const GOOPDATEINSTALL_E_INSTALL_ALREADY_RUNNING: i32 = 0x80040907_u32 as i32;
pub const INSTALL_SOURCE_TAGGED_METAINSTALLER: &str = "taggedmi";
pub const INSTALL_SOURCE_OFFLINE: &str = "offline";
pub const INSTALL_SOURCE_POLICY: &str = "policy";
pub const INSTALL_SOURCE_ON_DEMAND: &str = "ondemand";
pub const INSTALL_SOURCE_ENTERPRISE_MSI: &str = "enterprisemsi";
pub const REGISTRATION_SUCCESS: i32 = 0;
pub const REGISTRATION_ERROR: i32 = 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_manager_sources_stable() {
        // These strings are persisted to event history logs and included in Mojo
        // responses. They should remain stable.
        assert_eq!(SOURCE_DM_POLICY_MANAGER, "Device Management");
        assert_eq!(SOURCE_DEFAULT_VALUES_POLICY_MANAGER, "Default");
        assert_eq!(SOURCE_DICT_VALUES_POLICY_MANAGER, "DictValuePolicy");
        // Linux has no platform policy manager.
        assert_eq!(SOURCE_PLATFORM_POLICY_MANAGER, "not-defined");
    }
}
