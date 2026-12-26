// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/installer/util/google_update_constants.{h,cc}`. The
//! declared but undefined `kRegProfilesActive` and `kRegProfilesSignedIn` are
//! not ported.

/// `google_update::Tristate`. The values are the C++ enumerators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Tristate {
    /// `TRISTATE_FALSE`.
    TristateFalse = 0,
    /// `TRISTATE_TRUE`.
    TristateTrue = 1,
    /// `TRISTATE_NONE`.
    TristateNone = 2,
}

pub const CHROME_UPGRADE_CODE: &str = "{8A69D345-D564-463C-AFF1-A69D9E530F96}";
pub const GOOGLE_UPDATE_UPGRADE_CODE: &str = "{430FD4D0-B729-4F61-AA34-91526481799D}";
pub const GOOGLE_UPDATE_SETUP_EXE: &str = "GoogleUpdateSetup.exe";
pub const REG_PATH_CLIENTS: &str = "Software\\Google\\Update\\Clients";
pub const REG_PATH_CLIENT_STATE: &str = "Software\\Google\\Update\\ClientState";
pub const REG_PATH_CLIENT_STATE_MEDIUM: &str = "Software\\Google\\Update\\ClientStateMedium";
pub const REG_PATH_GOOGLE_UPDATE: &str = "Software\\Google\\Update";
pub const REG_COMMANDS_KEY: &str = "Commands";
pub const REG_AGGREGATE_METHOD: &str = "aggregate";
pub const REG_AP_FIELD: &str = "ap";
pub const REG_AUTO_RUN_ON_OS_UPGRADE_FIELD: &str = "AutoRunOnOSUpgrade";
pub const REG_BRAND_FIELD: &str = "brand";
pub const REG_BROWSER_FIELD: &str = "browser";
pub const REG_CF_END_TEMP_OPT_OUT_CMD_FIELD: &str = "CFEndTempOptOutCmd";
pub const REG_CF_OPT_IN_CMD_FIELD: &str = "CFOptInCmd";
pub const REG_CF_OPT_OUT_CMD_FIELD: &str = "CFOptOutCmd";
pub const REG_CF_TEMP_OPT_OUT_CMD_FIELD: &str = "CFTempOptOutCmd";
pub const REG_CHANNEL_FIELD: &str = "channel";
pub const REG_CLEAN_INSTALL_REQUIRED_FOR_VERSION_BELOW_FIELD: &str =
    "CleanInstallRequiredForVersionBelow";
pub const REG_CLIENT_FIELD: &str = "client";
pub const REG_COMMAND_LINE_FIELD: &str = "CommandLine";
pub const REG_CRITICAL_VERSION_FIELD: &str = "cpv";
pub const REG_DEFAULT_FIELD: &str = "";
pub const REG_DID_RUN_FIELD: &str = "dr";
pub const REG_DOWNGRADE_CLEANUP_COMMAND_FIELD: &str = "DowngradeCleanupCommand";
pub const REG_EULA_ACEPTED_FIELD: &str = "eulaaccepted";
pub const REG_GOOGLE_UPDATE_VERSION: &str = "version";
pub const REG_INSTALLER_PROGRESS: &str = "InstallerProgress";
pub const REG_LANG_FIELD: &str = "lang";
pub const REG_LAST_STARTED_AU_FIELD: &str = "LastStartedAU";
pub const REG_LAST_CHECKED_FIELD: &str = "LastChecked";
pub const REG_LAST_CHECK_SUCCESS_FIELD: &str = "LastCheckSuccess";
pub const REG_LAST_INSTALLER_RESULT_FIELD: &str = "LastInstallerResult";
pub const REG_LAST_INSTALLER_ERROR_FIELD: &str = "LastInstallerError";
pub const REG_LAST_INSTALLER_EXTRA_FIELD: &str = "LastInstallerExtraCode1";
pub const REG_LAST_RUN_TIME_FIELD: &str = "lastrun";
pub const REG_METRICS_ID: &str = "metricsid";
pub const REG_METRICS_ID_ENABLED_DATE: &str = "metricsid_enableddate";
pub const REG_METRICS_ID_INSTALL_DATE: &str = "metricsid_installdate";
pub const REG_MSI_FIELD: &str = "msi";
pub const REG_NAME_FIELD: &str = "name";
pub const REG_OEM_INSTALL_FIELD: &str = "oeminstall";
pub const REG_OLD_VERSION_FIELD: &str = "opv";
pub const REG_PATH_FIELD: &str = "path";
pub const REG_RLZ_BRAND_FIELD: &str = "brand";
pub const REG_RLZ_REACTIVATION_BRAND_FIELD: &str = "reactivationbrand";
pub const REG_REFERRAL_FIELD: &str = "referral";
pub const REG_UNINSTALL_CMD_LINE: &str = "UninstallCmdLine";
pub const REG_USAGE_STATS_FIELD: &str = "usagestats";
pub const REG_VERSION_FIELD: &str = "pv";
