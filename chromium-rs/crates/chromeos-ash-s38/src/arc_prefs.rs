// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/arc_prefs.h` and `.cc`: the names of the ARC
//! preferences, and their registration.
//!
//! The C++ names `prefs::kFoo` are `FOO` here. The C++ `RegisterEngagementProfilePrefs`
//! is in `components/guest_os`, which this crate does not port, so it is passed in
//! as `register_engagement_profile_prefs`.

use chromium_base::time::{Time, TimeDelta};
use components_metrics_s6::daily_event::DailyEvent;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;

use crate::arc_management_transition::ArcManagementTransition;
use crate::arc_vm_data_migration_status::{ArcVmDataMigrationStatus, ArcVmDataMigrationStrategy};

pub const ALWAYS_ON_VPN_LOCKDOWN: &str = "arc.vpn.always_on.lockdown";
pub const ALWAYS_ON_VPN_PACKAGE: &str = "arc.vpn.always_on.vpn_package";
pub const ARC_ACTIVE_DIRECTORY_PLAY_USER_ID: &str = "arc.active_directory_play_user_id";
pub const ARC_APP_REQUESTED_IN_SESSION: &str = "arc.app_requested_in_session";
pub const ARC_APPS: &str = "arc.apps";
pub const ARC_AUTO_LAUNCH_APPS: &str = "arc.auto_launch_apps";
pub const ARC_BACKUP_RESTORE_ENABLED: &str = "arc.backup_restore.enabled";
pub const ARC_COMPATIBLE_FILESYSTEM_CHOSEN: &str = "arc.compatible_filesystem.chosen";
/// The name has a typo, which is kept because it is the stored pref name.
pub const ARC_DAILY_METRICS_KILLS: &str = "arc.dialy_metrics_kills";
pub const ARC_DAILY_METRICS_SAMPLE: &str = "arc.daily_metrics_sample";
pub const ARC_DATA_REMOVE_REQUESTED: &str = "arc.data.remove_requested";
pub const ARC_ENABLED: &str = "arc.enabled";
pub const ARC_FAST_APP_REINSTALL_PACKAGES: &str = "arc.fast.app.reinstall.packages";
pub const ARC_FAST_APP_REINSTALL_STARTED: &str = "arc.fast.app.reinstall.started";
pub const ARC_FIRST_ACTIVATION_DURING_USER_SESSION_START_UP_HISTORY: &str =
    "arc.first_activation_during_user_session_start_up_history";
pub const ARC_FRAMEWORK_VERSION: &str = "arc.framework.version";
pub const ARC_HAS_ACCESS_TO_REMOVABLE_MEDIA: &str = "arc.has_access_to_removable_media";
pub const ARC_INITIAL_SETTINGS_PENDING: &str = "arc.initial.settings.pending";
pub const ARC_INITIAL_LOCATION_SETTING_SYNC_REQUIRED: &str =
    "arc.initial.location.setting.sync.required";
pub const ARC_IS_MANAGED: &str = "arc.is_managed";
pub const ARC_LAST_SET_APP_LOCALE: &str = "arc.last_set_app_locale";
pub const ARC_LOCATION_SERVICE_ENABLED: &str = "arc.location_service.enabled";
pub const ARC_MANAGEMENT_TRANSITION: &str = "arc.management_transition";
pub const ARC_OPEN_LINKS_IN_BROWSER_BY_DEFAULT: &str = "arc.open_links_in_browser_by_default";
pub const ARC_PACKAGES: &str = "arc.packages";
pub const ARC_PACKAGES_IS_UP_TO_DATE: &str = "arc.packages_is_up_to_date";
pub const ARC_PAI_STARTED: &str = "arc.pai.started";
pub const ARC_PLAY_STORE_LAUNCH_METRIC_CAN_BE_RECORDED: &str = "arc.playstore_launched_by_user";
pub const ARC_POLICY_COMPLIANCE_REPORTED: &str = "arc.policy_compliance_reported";
pub const ARC_PROVISIONING_INITIATED_FROM_OOBE: &str = "arc.provisioning.initiated.from.oobe";
pub const ARC_PUSH_INSTALL_APPS_PENDING: &str = "arc.push_install.pending";
pub const ARC_PUSH_INSTALL_APPS_REQUESTED: &str = "arc.push_install.requested";
pub const ARC_SET_NOTIFICATIONS_ENABLED_DEFERRED: &str = "arc.set_notifications_enabled_deferred";
pub const ARC_SHOW_RESIZE_LOCK_SPLASH_SCREEN_LIMITS: &str =
    "arc.show_resize_lock_splash_screen_limits";
pub const ARC_SIGNED_IN: &str = "arc.signedin";
pub const ARC_SKIPPED_REPORTING_NOTICE: &str = "arc.skipped.reporting.notice";
pub const ARC_TERMS_ACCEPTED: &str = "arc.terms.accepted";
pub const ARC_VISIBLE_EXTERNAL_STORAGES: &str = "arc.visible_external_storages";
pub const ARC_VM_DATA_MIGRATION_AUTO_RESUME_COUNT: &str = "arc.vm_data_migration_auto_resume_count";
pub const ARC_VM_DATA_MIGRATION_NOTIFICATION_FIRST_SHOWN_TIME: &str =
    "arc.vm_data_migration_notification_first_shown_time";
pub const ARC_VM_DATA_MIGRATION_STATUS: &str = "arc.vm_data_migration_status";
pub const ARC_VM_DATA_MIGRATION_STRATEGY: &str = "arc.vm_data_migration_strategy";
pub const ENGAGEMENT_PREFS_PREFIX: &str = "arc.metrics";
pub const UNAFFILIATED_DEVICE_ARC_ALLOWED: &str = "arc.unaffiliated.device.allowed";
pub const ADB_SIDELOADING_DISALLOWED_NOTIFICATION_SHOWN: &str =
    "adb_sideloading_disallowed_notification_shown";
pub const ADB_SIDELOADING_POWERWASH_ON_NEXT_REBOOT_NOTIFICATION_SHOWN: &str =
    "adb_sideloading_powerwash_on_next_reboot_notification_shown";
pub const ADB_SIDELOADING_POWERWASH_PLANNED_NOTIFICATION_SHOWN_TIME: &str =
    "adb_sideloading_powerwash_planned_notification_shown_time";
pub const ANR_PENDING_COUNT: &str = "arc.anr_pending_count";
pub const ANR_PENDING_DURATION: &str = "arc.anr_pending_duration";
pub const ARC_SERIAL_NUMBER_SALT: &str = "arc.serialno_salt";
pub const ARC_SNAPSHOT_INFO: &str = "arc.snapshot";
pub const ENABLE_ADB_SIDELOADING_REQUESTED: &str = "EnableAdbSideloadingRequested";
pub const STABILITY_METRICS: &str = "arc.metrics.stability";
pub const WEB_VIEW_PROCESS_STARTED: &str = "arc.webview.started";

fn register_daily_metrics_prefs(registry: &PrefRegistrySimple) {
    registry.register_dictionary_pref(ARC_DAILY_METRICS_KILLS, NO_REGISTRATION_FLAGS);
    DailyEvent::register_pref(registry, ARC_DAILY_METRICS_SAMPLE);
}

/// `arc::prefs::RegisterLocalStatePrefs`.
pub fn register_local_state_prefs(registry: &PrefRegistrySimple) {
    // Sorted in lexicographical order.
    register_daily_metrics_prefs(registry);
    registry.register_string_pref(ARC_SERIAL_NUMBER_SALT, "", NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(ARC_SNAPSHOT_INFO, NO_REGISTRATION_FLAGS);
    registry.register_dictionary_pref(STABILITY_METRICS, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(ANR_PENDING_COUNT, 0, NO_REGISTRATION_FLAGS);
    registry.register_time_delta_pref(
        ANR_PENDING_DURATION,
        TimeDelta::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(WEB_VIEW_PROCESS_STARTED, false, NO_REGISTRATION_FLAGS);
}

/// `arc::prefs::RegisterProfilePrefs`. `register_engagement_profile_prefs` is
/// `guest_os::prefs::RegisterEngagementProfilePrefs`.
pub fn register_profile_prefs(
    registry: &PrefRegistrySimple,
    register_engagement_profile_prefs: impl Fn(&PrefRegistrySimple, &str),
) {
    // The C++ notes that a mechanism is needed to sync this pref on first boot
    // only. That is not implemented in the C++ either.
    // This is used to delete the Play user ID if ARC is disabled for an
    // Active Directory managed device.
    registry.register_string_pref(ARC_ACTIVE_DIRECTORY_PLAY_USER_ID, "", NO_REGISTRATION_FLAGS);

    // Note that ArcBackupRestoreEnabled and ArcLocationServiceEnabled prefs have
    // to be off by default, until an explicit gesture from the user to enable
    // them is received. This is crucial in the cases when these prefs transition
    // from a previous managed state to the unmanaged.
    registry.register_boolean_pref(ARC_BACKUP_RESTORE_ENABLED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_LOCATION_SERVICE_ENABLED, false, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(
        ARC_MANAGEMENT_TRANSITION,
        ArcManagementTransition::NoTransition as i32,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(ARC_IS_MANAGED, false, NO_REGISTRATION_FLAGS);
    register_engagement_profile_prefs(registry, ENGAGEMENT_PREFS_PREFIX);

    // Sorted in lexicographical order.
    registry.register_boolean_pref(ALWAYS_ON_VPN_LOCKDOWN, false, NO_REGISTRATION_FLAGS);
    registry.register_string_pref(ALWAYS_ON_VPN_PACKAGE, "", NO_REGISTRATION_FLAGS);
    registry.register_list_pref(ARC_AUTO_LAUNCH_APPS, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_DATA_REMOVE_REQUESTED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_ENABLED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        ARC_HAS_ACCESS_TO_REMOVABLE_MEDIA,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(ARC_INITIAL_SETTINGS_PENDING, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        ARC_INITIAL_LOCATION_SETTING_SYNC_REQUIRED,
        true,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_string_pref(ARC_LAST_SET_APP_LOCALE, "", NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        ARC_OPEN_LINKS_IN_BROWSER_BY_DEFAULT,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(ARC_PAI_STARTED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_FAST_APP_REINSTALL_STARTED, false, NO_REGISTRATION_FLAGS);
    registry.register_list_pref(ARC_FAST_APP_REINSTALL_PACKAGES, NO_REGISTRATION_FLAGS);
    registry.register_list_pref(
        ARC_FIRST_ACTIVATION_DURING_USER_SESSION_START_UP_HISTORY,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(ARC_POLICY_COMPLIANCE_REPORTED, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(
        ARC_PROVISIONING_INITIATED_FROM_OOBE,
        false,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(ARC_SIGNED_IN, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_SKIPPED_REPORTING_NOTICE, false, NO_REGISTRATION_FLAGS);
    registry.register_boolean_pref(ARC_TERMS_ACCEPTED, false, NO_REGISTRATION_FLAGS);
    registry.register_list_pref(ARC_VISIBLE_EXTERNAL_STORAGES, NO_REGISTRATION_FLAGS);
    registry.register_integer_pref(
        ARC_VM_DATA_MIGRATION_AUTO_RESUME_COUNT,
        0,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_time_pref(
        ARC_VM_DATA_MIGRATION_NOTIFICATION_FIRST_SHOWN_TIME,
        Time::default(),
        NO_REGISTRATION_FLAGS,
    );
    registry.register_integer_pref(
        ARC_VM_DATA_MIGRATION_STATUS,
        ArcVmDataMigrationStatus::Unnotified as i32,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_integer_pref(
        ARC_VM_DATA_MIGRATION_STRATEGY,
        ArcVmDataMigrationStrategy::DoNotPrompt as i32,
        NO_REGISTRATION_FLAGS,
    );
    registry.register_boolean_pref(UNAFFILIATED_DEVICE_ARC_ALLOWED, true, NO_REGISTRATION_FLAGS);
}
