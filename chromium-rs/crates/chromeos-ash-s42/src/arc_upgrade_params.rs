// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/experiences/arc/session/arc_upgrade_params.{h,cc}`.
//!
//! The C++ constructor reads the process-wide command line. Here the command
//! line is an argument of [`UpgradeParams::from_command_line`]. The C++
//! `VLOG_IF` for an invalid packages cache mode is not ported.

use std::path::PathBuf;

use chromeos_ash_s38::arc_management_transition::ArcManagementTransition;
use chromium_base::command_line::CommandLine;

/// Value of the packages cache mode switch for a copy on init.
pub const PACKAGES_CACHE_MODE_COPY: &str = "copy";
/// Value of the packages cache mode switch that skips the setup and copies.
pub const PACKAGES_CACHE_MODE_SKIP_COPY: &str = "skip-copy";

/// Packages cache mode, chosen from the command line by the constructor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PackageCacheMode {
    /// Performs packages cache setup if the pre-generated cache exists.
    #[default]
    Default,
    /// Performs packages cache setup if the pre-generated cache exists and
    /// copies the resulting packages.xml after SystemServer initialized the
    /// package manager.
    CopyOnInit,
    /// Skips packages cache setup and copies the resulting packages.xml after
    /// SystemServer initialized the package manager.
    SkipSetupCopyOnInit,
}

/// Parameters for upgrading (starting) the ARC container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeParams {
    /// Account ID of the user to start ARC for.
    pub account_id: String,
    /// Whether the account is managed.
    pub is_account_managed: bool,
    /// Whether adb sideloading is allowed when the account and/or the device
    /// is managed.
    pub is_managed_adb_sideloading_allowed: bool,
    /// Whether adb sideloading is enabled. Used only for ARCVM.
    pub is_adb_sideloading_enabled: bool,
    /// Mode for packages cache tests, read from the command line.
    pub packages_cache_mode: PackageCacheMode,
    /// Disables the GMS Core cache, read from the command line.
    pub skip_gms_core_cache: bool,
    /// Disables the TTS cache, read from the command line.
    pub skip_tts_cache: bool,
    /// Disables the DexOpt cache, read from the command line.
    pub skip_dexopt_cache: bool,
    /// The supervision transition state for this account.
    pub management_transition: ArcManagementTransition,
    /// Language configuration set during Android container boot.
    pub locale: String,
    /// May be empty.
    pub preferred_languages: Vec<String>,
    /// Whether ARC is being upgraded in a demo session.
    pub is_demo_session: bool,
    /// Image with the demo apps to pre-install. Empty if no demo apps.
    /// Should be empty if `is_demo_session` is not set.
    pub demo_session_apps_path: PathBuf,
    /// Flag to enable ARC Nearby Share support.
    pub enable_arc_nearby_share: bool,
}

impl UpgradeParams {
    /// Creates the parameters, taking the packages cache mode and the cache
    /// skips from `command_line`.
    pub fn from_command_line(command_line: &CommandLine) -> Self {
        Self {
            account_id: String::new(),
            is_account_managed: false,
            is_managed_adb_sideloading_allowed: false,
            is_adb_sideloading_enabled: false,
            packages_cache_mode: packages_cache_mode(command_line),
            skip_gms_core_cache: command_line
                .has_switch(ash_constants_s1::ash_switches::ARC_DISABLE_GMS_CORE_CACHE),
            skip_tts_cache: command_line
                .has_switch(ash_constants_s1::ash_switches::ARC_DISABLE_TTS_CACHE),
            skip_dexopt_cache: command_line
                .has_switch(ash_constants_s1::ash_switches::ARC_DISABLE_DEX_OPT_CACHE),
            management_transition: ArcManagementTransition::NoTransition,
            locale: String::new(),
            preferred_languages: Vec::new(),
            is_demo_session: false,
            demo_session_apps_path: PathBuf::new(),
            enable_arc_nearby_share: true,
        }
    }
}

/// Reads the packages cache mode from the command line.
fn packages_cache_mode(command_line: &CommandLine) -> PackageCacheMode {
    // Set packages cache mode coming from autotests.
    match command_line.switch_value(ash_constants_s1::ash_switches::ARC_PACKAGES_CACHE_MODE) {
        PACKAGES_CACHE_MODE_SKIP_COPY => PackageCacheMode::SkipSetupCopyOnInit,
        PACKAGES_CACHE_MODE_COPY => PackageCacheMode::CopyOnInit,
        _ => PackageCacheMode::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_with_tts_cache_disable_switch() {
        let command_line = CommandLine::from_argv(["chrome", "--arc-disable-tts-cache"]);
        let upgrade_params = UpgradeParams::from_command_line(&command_line);
        assert!(upgrade_params.skip_tts_cache);
    }

    #[test]
    fn constructor_default_tts_state() {
        let upgrade_params = UpgradeParams::from_command_line(&CommandLine::from_argv(["chrome"]));
        assert!(!upgrade_params.skip_tts_cache);
    }

    #[test]
    fn packages_cache_mode_from_switch() {
        let copy = CommandLine::from_argv(["chrome", "--arc-packages-cache-mode=copy"]);
        assert_eq!(
            UpgradeParams::from_command_line(&copy).packages_cache_mode,
            PackageCacheMode::CopyOnInit
        );
        let skip = CommandLine::from_argv(["chrome", "--arc-packages-cache-mode=skip-copy"]);
        assert_eq!(
            UpgradeParams::from_command_line(&skip).packages_cache_mode,
            PackageCacheMode::SkipSetupCopyOnInit
        );
        let other = CommandLine::from_argv(["chrome", "--arc-packages-cache-mode=other"]);
        assert_eq!(
            UpgradeParams::from_command_line(&other).packages_cache_mode,
            PackageCacheMode::Default
        );
    }
}
