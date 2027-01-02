// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/settings/cros_settings_names.h`: the
//! names of the CrosSettings paths and of their keys.

pub const K_CROS_SETTINGS_PREFIX: &str = "cros.";
pub const K_ACCOUNTS_PREF_ALLOW_GUEST: &str = "cros.accounts.allowBWSI";
pub const K_ACCOUNTS_PREF_ALLOW_NEW_USER: &str = "cros.accounts.allowGuest";
pub const K_ACCOUNTS_PREF_SHOW_USER_NAMES_ON_SIGN_IN: &str = "cros.accounts.showUserNamesOnSignIn";
pub const K_ACCOUNTS_PREF_USERS: &str = "cros.accounts.users";
pub const K_ACCOUNTS_PREF_EPHEMERAL_USERS_ENABLED: &str = "cros.accounts.ephemeralUsersEnabled";
pub const K_ACCOUNTS_PREF_DEVICE_MAX_USER_PROFILES: &str = "cros.accounts.deviceMaxUserProfiles";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS: &str = "cros.accounts.deviceLocalAccounts";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_ID: &str = "id";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_TYPE: &str = "type";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_KIOSK_APP_ID: &str = "kiosk_app_id";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_KIOSK_APP_UPDATE_URL: &str =
    "kiosk_app_update_url";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_IWA_KIOSK_BUNDLE_ID: &str =
    "iwa_kiosk_web_bundle_id";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_IWA_KIOSK_UPDATE_URL: &str =
    "iwa_kiosk_update_manifest_url";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_IWA_KIOSK_UPDATE_CHANNEL: &str =
    "iwa_kiosk_update_channel";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_IWA_KIOSK_PINNED_VERSION: &str =
    "iwa_kiosk_pinned_version";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_IWA_KIOSK_ALLOW_DOWNGRADES: &str =
    "iwa_kiosk_allow_downgrades";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_ARCVM_KIOSK_PACKAGE: &str =
    "arcvm_kiosk_package";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_ARCVM_KIOSK_CLASS: &str = "arcvm_kiosk_class";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_ARCVM_KIOSK_ACTION: &str = "arcvm_kiosk_action";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_ARCVM_KIOSK_DISPLAY_NAME: &str =
    "arcvm_kiosk_display_name";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_WEB_KIOSK_URL: &str = "web_kiosk_url";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_WEB_KIOSK_TITLE: &str = "web_kiosk_title";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_WEB_KIOSK_ICON_URL: &str = "web_kiosk_icon_url";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNTS_KEY_EPHEMERAL_MODE: &str = "ephemeral_mode";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNT_AUTO_LOGIN_ID: &str =
    "cros.accounts.deviceLocalAccountAutoLoginId";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNT_AUTO_LOGIN_DELAY: &str =
    "cros.accounts.deviceLocalAccountAutoLoginDelay";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNT_AUTO_LOGIN_BAILOUT_ENABLED: &str =
    "cros.accounts.deviceLocalAccountAutoLoginBailoutEnabled";
pub const K_ACCOUNTS_PREF_DEVICE_LOCAL_ACCOUNT_PROMPT_FOR_NETWORK_WHEN_OFFLINE: &str =
    "cros.accounts.deviceLocalAccountPromptForNetworkWhenOffline";
pub const K_ACCOUNTS_PREF_TRANSFER_SAML_COOKIES: &str = "cros.accounts.transferSAMLCookies";
pub const K_ACCOUNTS_PREF_LOGIN_SCREEN_DOMAIN_AUTO_COMPLETE: &str =
    "cros.accounts.login_screen_domain_auto_complete";
pub const K_ACCOUNTS_PREF_FAMILY_LINK_ACCOUNTS_ALLOWED: &str = "cros.accounts.family_link_allowed";
pub const K_SIGNED_DATA_ROAMING_ENABLED: &str = "cros.signed.data_roaming_enabled";
pub const K_UPDATE_DISABLED: &str = "cros.system.updateDisabled";
pub const K_TARGET_VERSION_PREFIX: &str = "cros.system.targetVersionPrefix";
pub const K_ALLOWED_CONNECTION_TYPES_FOR_UPDATE: &str =
    "cros.system.allowedConnectionTypesForUpdate";
pub const K_SYSTEM_TIMEZONE: &str = "cros.system.timezone";
pub const K_SYSTEM_TIMEZONE_POLICY: &str = "cros.system.timezone_policy";
pub const K_SYSTEM_USE24_HOUR_CLOCK: &str = "cros.system.use_24hour_clock";
pub const K_DEVICE_OWNER: &str = "cros.device.owner";
pub const K_STATS_REPORTING_PREF: &str = "cros.metrics.reportingEnabled";
pub const K_RELEASE_CHANNEL: &str = "cros.system.releaseChannel";
pub const K_RELEASE_CHANNEL_DELEGATED: &str = "cros.system.releaseChannelDelegated";
pub const K_RELEASE_LTS_TAG: &str = "cros.system.releaseLtsTag";
pub const K_DEVICE_CHANNEL_DOWNGRADE_BEHAVIOR: &str = "cros.system.channelDowngradeBehavior";
pub const K_DEVICE_EXTENDED_AUTO_UPDATE_ENABLED: &str =
    "cros.system.device_extended_auto_update_enabled";
pub const K_DEVICE_OS_MIGRATION_TARGET_DATE: &str = "cros.system.device_os_migration_target_date";
pub const K_REPORT_DEVICE_VERSION_INFO: &str = "cros.device_status.report_version_info";
pub const K_REPORT_DEVICE_ACTIVITY_TIMES: &str = "cros.device_status.report_activity_times";
pub const K_REPORT_DEVICE_AUDIO_STATUS: &str = "cros.device_status.report_audio_status";
pub const K_REPORT_DEVICE_BOARD_STATUS: &str = "cros.device_status.report_board_status";
pub const K_REPORT_DEVICE_BOOT_MODE: &str = "cros.device_status.report_boot_mode";
pub const K_REPORT_DEVICE_CPU_INFO: &str = "cros.device_status.report_cpu_info";
pub const K_REPORT_DEVICE_TIMEZONE_INFO: &str = "cros.device_status.report_timezone_info";
pub const K_REPORT_DEVICE_MEMORY_INFO: &str = "cros.device_status.report_memory_info";
pub const K_REPORT_DEVICE_BACKLIGHT_INFO: &str = "cros.device_status.report_backlight_info";
pub const K_REPORT_DEVICE_LOCATION: &str = "cros.device_status.report_location";
pub const K_REPORT_DEVICE_NETWORK_CONFIGURATION: &str =
    "cros.device_status.report_network_configuration";
pub const K_REPORT_DEVICE_NETWORK_STATUS: &str = "cros.device_status.report_network_status";
pub const K_REPORT_DEVICE_PERIPHERALS: &str = "cros.device_status.report_peripherals";
pub const K_REPORT_DEVICE_POWER_STATUS: &str = "cros.device_status.report_power_status";
pub const K_REPORT_DEVICE_STORAGE_STATUS: &str = "cros.device_status.report_storage_status";
pub const K_REPORT_DEVICE_SECURITY_STATUS: &str = "cros.device_status.report_security_status";
pub const K_REPORT_DEVICE_USERS: &str = "cros.device_status.report_users";
pub const K_REPORT_DEVICE_SESSION_STATUS: &str = "cros.device_status.report_session_status";
pub const K_REPORT_DEVICE_GRAPHICS_STATUS: &str = "cros.device_status.report_graphics_status";
pub const K_REPORT_DEVICE_CRASH_REPORT_INFO: &str = "cros.device_status.report_crash_report_info";
pub const K_REPORT_OS_UPDATE_STATUS: &str = "cros.device_status.report_os_update_status";
pub const K_REPORT_RUNNING_KIOSK_APP: &str = "cros.device_status.report_running_kiosk_app";
pub const K_REPORT_UPLOAD_FREQUENCY: &str = "cros.device_status.report_upload_frequency";
pub const K_REPORT_DEVICE_APP_INFO: &str = "cros.device_status.report_device_app_info";
pub const K_REPORT_DEVICE_BLUETOOTH_INFO: &str = "cros.device_status.report_device_bluetooth_info";
pub const K_REPORT_DEVICE_FAN_INFO: &str = "cros.device_status.report_device_fan_info";
pub const K_REPORT_DEVICE_VPD_INFO: &str = "cros.device_status.report_device_vpd_info";
pub const K_REPORT_DEVICE_SYSTEM_INFO: &str = "cros.device_status.report_device_system_info";
pub const K_REPORT_DEVICE_PRINT_JOBS: &str = "cros.device_status.report_print_jobs";
pub const K_REPORT_DEVICE_LOGIN_LOGOUT: &str = "cros.reporting.report_login_logout";
pub const K_REPORT_CRD_SESSIONS: &str = "cros.reporting.report_crd_sessions";
pub const K_DEVICE_REPORT_RUNTIME_COUNTERS: &str = "cros.reporting.report_runtime_counters";
pub const K_DEVICE_REPORT_RUNTIME_COUNTERS_CHECKING_RATE_MS: &str =
    "cros.telemetry_reporting.device_report_runtime_counters_checking_rate_ms";
pub const K_REPORT_DEVICE_NETWORK_TELEMETRY_COLLECTION_RATE_MS: &str =
    "cros.telemetry_reporting.report_network_telemetry_collection_rate_ms";
pub const K_REPORT_DEVICE_NETWORK_TELEMETRY_EVENT_CHECKING_RATE_MS: &str =
    "cros.telemetry_reporting.report_network_telemetry_event_checking_rate_ms";
pub const K_REPORT_DEVICE_AUDIO_STATUS_CHECKING_RATE_MS: &str =
    "cros.telemetry_reporting.report_device_audio_status_checking_rate_ms";
pub const K_REPORT_DEVICE_SIGNAL_STRENGTH_EVENT_DRIVEN_TELEMETRY: &str =
    "cros.telemetry_reporting.report_signal_strength_event_driven_telemetry";
pub const K_DEVICE_REPORT_NETWORK_EVENTS: &str = "cros.reporting.report_network_events";
pub const K_DEVICE_ACTIVITY_HEARTBEAT_ENABLED: &str =
    "cros.reporting.device_activity_heartbeat_enabled";
pub const K_DEVICE_ACTIVITY_HEARTBEAT_COLLECTION_RATE_MS: &str =
    "cros.reporting.device_activity_heartbeat_collection_rate_ms";
pub const K_HEARTBEAT_ENABLED: &str = "cros.device_status.heartbeat_enabled";
pub const K_HEARTBEAT_FREQUENCY: &str = "cros.device_status.heartbeat_frequency";
pub const K_SYSTEM_LOG_UPLOAD_ENABLED: &str = "cros.device_status.system_log_upload_enabled";
pub const K_POLICY_MISSING_MITIGATION_MODE: &str = "cros.internal.policy_mitigation_mode";
pub const K_ALLOW_REDEEM_CHROME_OS_REGISTRATION_OFFERS: &str =
    "cros.echo.allow_redeem_chrome_os_registration_offers";
pub const K_FEATURE_FLAGS: &str = "cros.feature_flags";
pub const K_VARIATIONS_RESTRICT_PARAMETER: &str = "cros.variations_restrict_parameter";
pub const K_ATTESTATION_FOR_CONTENT_PROTECTION_ENABLED: &str =
    "cros.device.attestation_for_content_protection_enabled";
pub const K_SERVICE_ACCOUNT_IDENTITY: &str = "cros.service_account_identity";
pub const K_DEVICE_DISABLED: &str = "cros.device_disabled";
pub const K_DEVICE_DISABLED_MESSAGE: &str = "cros.disabled_state.message";
pub const K_DEVICE_DISABLED_LOCATION_TRACKING_ENABLED: &str =
    "cros.disabled_state.location_tracking_enabled";
pub const K_REBOOT_ON_SHUTDOWN: &str = "cros.device.reboot_on_shutdown";
pub const K_EXTENSION_CACHE_SIZE: &str = "cros.device.extension_cache_size";
pub const K_DEVICE_DISPLAY_RESOLUTION: &str = "cros.device_display_resolution";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_EXTERNAL_WIDTH: &str = "external_width";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_EXTERNAL_HEIGHT: &str = "external_height";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_EXTERNAL_SCALE: &str = "external_scale_percentage";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_EXTERNAL_USE_NATIVE: &str = "external_use_native";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_INTERNAL_SCALE: &str = "internal_scale_percentage";
pub const K_DEVICE_DISPLAY_RESOLUTION_KEY_RECOMMENDED: &str = "recommended";
pub const K_DISPLAY_ROTATION_DEFAULT: &str = "cros.display_rotation_default";
pub const K_KIOSK_CRX_MANIFEST_UPDATE_URL_IGNORED: &str =
    "cros.kiosk_crx_manifest_update_url_ignored";
pub const K_LOGIN_AUTHENTICATION_BEHAVIOR: &str = "cros.device.login_authentication_behavior";
pub const K_ALLOW_BLUETOOTH: &str = "cros.device.allow_bluetooth";
pub const K_DEVICE_WI_FI_ALLOWED: &str = "cros.device.wifi_allowed";
pub const K_DEVICE_QUIRKS_DOWNLOAD_ENABLED: &str = "cros.device.quirks_download_enabled";
pub const K_LOGIN_VIDEO_CAPTURE_ALLOWED_URLS: &str = "cros.device.login_video_capture_allowed_urls";
pub const K_DEVICE_LOGIN_SCREEN_LOCALES: &str = "cros.device_login_screen_locales";
pub const K_DEVICE_LOGIN_SCREEN_INPUT_METHODS: &str = "cros.device_login_screen_input_methods";
pub const K_DEVICE_LOGIN_SCREEN_SYSTEM_INFO_ENFORCED: &str =
    "cros.device_login_screen_system_info_enforced";
pub const K_DEVICE_SHOW_NUMERIC_KEYBOARD_FOR_PASSWORD: &str =
    "cros.device_show_numeric_keyboard_for_password";
pub const K_PER_USER_TIMEZONE_ENABLED: &str = "cros.flags.per_user_timezone_enabled";
pub const K_FINE_GRAINED_TIME_ZONE_RESOLVE_ENABLED: &str =
    "cros.flags.fine_grained_time_zone_detection_enabled";
pub const K_DEVICE_OFF_HOURS: &str = "cros.device_off_hours";
pub const K_DEVICE_PRINTERS_ACCESS_MODE: &str = "cros.device.printers_access_mode";
pub const K_DEVICE_PRINTERS_BLOCKLIST: &str = "cros.device.printers_blocklist";
pub const K_DEVICE_PRINTERS_ALLOWLIST: &str = "cros.device.printers_allowlist";
pub const K_TPM_FIRMWARE_UPDATE_SETTINGS: &str = "cros.tpm_firmware_update_settings";
pub const K_DEVICE_MINIMUM_VERSION: &str = "cros.device.min_version";
pub const K_DEVICE_MINIMUM_VERSION_AUE_MESSAGE: &str = "cros.device.min_version_aue_message";
pub const K_CAST_RECEIVER_NAME: &str = "cros.device.cast_receiver.name";
pub const K_UNAFFILIATED_ARC_ALLOWED: &str = "cros.device.unaffiliated_arc_allowed";
pub const K_DEVICE_FLEX_ARC_PRELOAD_ENABLED: &str = "cros.device.device_flex_arc_preload_enabled";
pub const K_DEVICE_HOSTNAME_USER_CONFIGURABLE: &str = "cros.device.hostname_user_configurable";
pub const K_DEVICE_HOSTNAME_TEMPLATE: &str = "cros.network.hostname_template";
pub const K_VIRTUAL_MACHINES_ALLOWED: &str = "cros.device.virtual_machines_allowed";
pub const K_DEVICE_AUTO_UPDATE_TIME_RESTRICTIONS: &str = "cros.system.autoUpdateTimeRestrictions";
pub const K_DEVICE_UNAFFILIATED_CROSTINI_ALLOWED: &str =
    "cros.device.unaffiliated_crostini_allowed";
pub const K_DEVICE_REBOOT_ON_USER_SIGNOUT: &str = "cros.device.reboot_on_user_signout";
pub const K_DEVICE_DOCK_MAC_ADDRESS_SOURCE: &str = "cros.device.device_dock_mac_address_source";
pub const K_DEVICE_SCHEDULED_UPDATE_CHECK: &str = "cros.device.device_scheduled_update_check";
pub const K_DEVICE_SECOND_FACTOR_AUTHENTICATION_MODE: &str =
    "cros.device.device_second_factor_authentication_mode";
pub const K_DEVICE_POWERWASH_ALLOWED: &str = "cros.device.device_powerwash_allowed";
pub const K_DEVICE_WEB_BASED_ATTESTATION_ALLOWED_URLS: &str =
    "cros.device.device_web_based_attestation_allowed_urls";
pub const K_SYSTEM_PROXY_SETTINGS: &str = "cros.system_proxy_settings";
pub const K_SYSTEM_PROXY_SETTINGS_KEY_ENABLED: &str = "system_proxy_enabled";
pub const K_SYSTEM_PROXY_SETTINGS_KEY_SYSTEM_SERVICES_USERNAME: &str = "system_services_username";
pub const K_SYSTEM_PROXY_SETTINGS_KEY_SYSTEM_SERVICES_PASSWORD: &str = "system_services_password";
pub const K_SYSTEM_PROXY_SETTINGS_KEY_AUTH_SCHEMES: &str = "policy_credentials_auth_schemes";
pub const K_DEVICE_CROSTINI_ARC_ADB_SIDELOADING_ALLOWED: &str =
    "cros.device.crostini_arc_adb_sideloading_allowed";
pub const K_DEVICE_SHOW_LOW_DISK_SPACE_NOTIFICATION: &str =
    "cros.device.show_low_disk_space_notification";
pub const K_USB_DETACHABLE_ALLOWLIST: &str = "cros.device.usb_detachable_allowlist";
pub const K_USB_DETACHABLE_ALLOWLIST_KEY_VID: &str = "vid";
pub const K_USB_DETACHABLE_ALLOWLIST_KEY_PID: &str = "pid";
pub const K_DEVICE_PERIPHERAL_DATA_ACCESS_ENABLED: &str =
    "cros.device.peripheral_data_access_enabled";
pub const K_DEVICE_ALLOWED_BLUETOOTH_SERVICES: &str = "cros.device.allowed_bluetooth_services";
pub const K_DEVICE_BLUETOOTH_JUST_WORKS_PAIRING_ENABLED: &str =
    "cros.device.bluetooth_just_works_pairing_enabled";
pub const K_DEVICE_SCHEDULED_REBOOT: &str = "cros.device.device_scheduled_reboot";
pub const K_DEVICE_RESTRICTED_MANAGED_GUEST_SESSION_ENABLED: &str =
    "cros.device.restricted_managed_guest_session_enabled";
pub const K_REVEN_ENABLE_DEVICE_HW_DATA_USAGE: &str = "cros.reven.enable_hw_data_usage";
pub const K_DEVICE_ENCRYPTED_REPORTING_PIPELINE_ENABLED: &str =
    "cros.device.encrypted_reporting_pipeline_enabled";
pub const K_DEVICE_REPORT_XDR_EVENTS: &str = "cros.device.device_report_xdr_events";
pub const K_DEVICE_PRINTING_CLIENT_NAME_TEMPLATE: &str =
    "cros.device.printing.client_name_template";
pub const K_DEVICE_HINDI_INSCRIPT_LAYOUT_ENABLED: &str =
    "cros.device.hindi_inscript_layout_enabled";
pub const K_DEVICE_USER_INITIATED_FIRMWARE_UPDATES_ENABLED: &str =
    "cros.device.user_initiated_firmware_updates_enabled";
pub const K_DEVICE_USER_INITIATED_FLEX_SYSTEM_FIRMWARE_UPDATES_ENABLED: &str =
    "cros.device.user_initiated_flex_system_firmware_updates_enabled";
pub const K_DEVICE_DLC_PREDOWNLOAD_LIST: &str = "cros.device.device_dlc_predownload_list";
pub const K_DEVICE_EXTENSIONS_SYSTEM_LOG_ENABLED: &str =
    "cros.device.extensions_system_log_enabled";
