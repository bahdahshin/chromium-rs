//! Command-line switches from `ash/constants/ash_switches.h` and `.cc`.
//!
//! The C++ reads the global process command line. Here the line is passed in.
//! Names are the C++ names without the leading `k`.

use chromium_base::command_line::CommandLine;
use chromium_base::time::TimeDelta;

pub const AGGRESSIVE_CACHE_DISCARD_THRESHOLD: &str = "aggressive-cache-discard";
pub const ALLOW_FAILED_POLICY_FETCH_FOR_TEST: &str = "allow-failed-policy-fetch-for-test";
pub const ALLOW_OS_INSTALL: &str = "allow-os-install";
pub const ALMANAC_API_URL: &str = "almanac-api-url";
pub const ALWAYS_ENABLE_HDCP: &str = "always-enable-hdcp";
pub const APP_AUTO_LAUNCHED: &str = "app-auto-launched";
pub const APP_OEM_MANIFEST_FILE: &str = "app-mode-oem-manifest";
pub const ARC_AVAILABILITY: &str = "arc-availability";
pub const ARC_AVAILABLE: &str = "arc-available";
pub const ARC_BLOCK_KEY_MINT: &str = "arc-block-keymint";
pub const ARC_DATA_CLEANUP_ON_START: &str = "arc-data-cleanup-on-start";
pub const ARC_DISABLE_APP_SYNC: &str = "arc-disable-app-sync";
pub const ARC_DISABLE_DEX_OPT_CACHE: &str = "arc-disable-dexopt-cache";
pub const ARC_DISABLE_DOWNLOAD_PROVIDER: &str = "arc-disable-download-provider";
pub const ARC_DISABLE_GMS_CORE_CACHE: &str = "arc-disable-gms-core-cache";
pub const ARC_DISABLE_LOCALE_SYNC: &str = "arc-disable-locale-sync";
pub const ARC_DISABLE_MEDIA_STORE_MAINTENANCE: &str = "arc-disable-media-store-maintenance";
pub const ARC_DISABLE_PLAY_AUTO_INSTALL: &str = "arc-disable-play-auto-install";
pub const ARC_DISABLE_TTS_CACHE: &str = "arc-disable-tts-cache";
pub const ARC_USE_DEV_CACHES: &str = "arc-use-dev-caches";
pub const ARC_EROFS: &str = "arc-erofs";
pub const ARC_FORCE_MOUNT_ANDROID_VOLUMES_IN_FILES: &str =
    "arc-force-mount-android-volumes-in-files";
pub const ARC_FORCE_SHOW_OPT_IN_UI: &str = "arc-force-show-optin-ui";
pub const ARC_GENERATE_PLAY_AUTO_INSTALL: &str = "arc-generate-play-auto-install";
pub const ARC_HOST_UREADAHEAD_MODE: &str = "arc-host-ureadahead-mode";
pub const ARC_INSTALL_EVENT_CHROME_LOG_FOR_TESTS: &str = "arc-install-event-chrome-log-for-tests";
pub const ARC_PACKAGES_CACHE_MODE: &str = "arc-packages-cache-mode";
pub const ARC_PLAY_STORE_AUTO_UPDATE: &str = "arc-play-store-auto-update";
pub const ARC_SCALE: &str = "arc-scale";
pub const ARC_START_MODE: &str = "arc-start-mode";
pub const ARC_TOS_HOST_FOR_TESTS: &str = "arc-tos-host-for-tests";
pub const ARC_VM_UREADAHEAD_MODE: &str = "arcvm-ureadahead-mode";
pub const ARC_VM_USE_HUGE_PAGES: &str = "arcvm-use-hugepages";
pub const ASH_CONSTRAIN_POINTER_TO_ROOT: &str = "ash-constrain-pointer-to-root";
pub const ASH_CONTEXTUAL_NUDGES_INTERVAL: &str = "ash-contextual-nudges-interval";
pub const ASH_CONTEXTUAL_NUDGES_RESET_SHOWN_COUNT: &str = "ash-contextual-nudges-reset-shown-count";
pub const ASH_DEBUG_SHORTCUTS: &str = "ash-debug-shortcuts";
pub const ASH_DEVELOPER_SHORTCUTS: &str = "ash-dev-shortcuts";
pub const ASH_DISABLE_TOUCH_EXPLORATION_MODE: &str = "ash-disable-touch-exploration-mode";
pub const ASH_ENABLE_MAGNIFIER_KEY_SCROLLER: &str = "ash-enable-magnifier-key-scroller";
pub const ASH_ENABLE_PALETTE_ON_ALL_DISPLAYS: &str = "ash-enable-palette-on-all-displays";
pub const ASH_ENABLE_TABLET_MODE: &str = "enable-touchview";
pub const ASH_ENABLE_WAYLAND_SERVER: &str = "enable-wayland-server";
pub const ASH_FORCE_ENABLE_STYLUS_TOOLS: &str = "force-enable-stylus-tools";
pub const ASH_FORCE_STATUS_AREA_COLLAPSIBLE: &str = "force-status-area-collapsible";
pub const ASH_HIDE_NOTIFICATIONS_FOR_FACTORY: &str = "ash-hide-notifications-for-factory";
pub const ASH_NO_NUDGES: &str = "ash-no-nudges";
pub const ASH_POWER_BUTTON_POSITION: &str = "ash-power-button-position";
pub const ASH_SIDE_VOLUME_BUTTON_POSITION: &str = "ash-side-volume-button-position";
pub const ASH_TOUCH_HUD: &str = "ash-touch-hud";
pub const ASH_UI_MODE: &str = "force-tablet-mode";
pub const ASH_UI_MODE_CLAMSHELL: &str = "clamshell";
pub const ASH_UI_MODE_TABLET: &str = "touch_view";
pub const AURA_LEGACY_POWER_BUTTON: &str = "aura-legacy-power-button";
pub const BIRCH_IS_EVENING: &str = "birch-is-evening";
pub const BIRCH_IS_MORNING: &str = "birch-is-morning";
pub const CELLULAR_FIRST: &str = "cellular-first";
pub const CHILD_WALLPAPER_LARGE: &str = "child-wallpaper-large";
pub const CHILD_WALLPAPER_SMALL: &str = "child-wallpaper-small";
pub const CREATE_BROWSER_ON_STARTUP_FOR_TESTS: &str = "create-browser-on-startup-for-tests";
pub const CROS_REGION: &str = "cros-region";
pub const CROSH_COMMAND: &str = "crosh-command";
pub const CRYPTOHOME_RECOVERY_SERVICE_BASE_URL: &str = "cryptohome-recovery-service-base-url";
pub const CRYPTOHOME_RECOVERY_USE_TEST_ENVIRONMENT: &str = "cryptohome-recovery-use-test-env";
pub const CRYPTOHOME_USE_AUTH_SESSION: &str = "cryptohome-use-authsession";
pub const CRYPTOHOME_USE_OLD_ENCRYPTION_FOR_TESTING: &str =
    "cryptohome-use-old-encryption-for-testing";
pub const CRYPTOHOME_IGNORE_CLEANUP_OWNERSHIP_FOR_TESTING: &str =
    "cryptohome-ignore-cleanup-ownership-for-testing";
pub const DEFAULT_WALLPAPER_IS_OEM: &str = "default-wallpaper-is-oem";
pub const DEFAULT_WALLPAPER_LARGE: &str = "default-wallpaper-large";
pub const DEFAULT_WALLPAPER_SMALL: &str = "default-wallpaper-small";
pub const DEFER_EXTERNAL_DISPLAY_TIMEOUT: &str = "defer-external-display-timeout";
pub const DEMO_MODE_ENROLLING_USERNAME: &str = "demo-mode-enrolling-username";
pub const DEMO_MODE_FORCE_ARC_OFFLINE_PROVISION: &str = "demo-mode-force-arc-offline-provision";
pub const DEMO_MODE_HIGHLIGHTS_APP: &str = "demo-mode-highlights-extension";
pub const DEMO_MODE_SERVER_API_KEY: &str = "demo-mode-server-api-key";
pub const DEMO_MODE_SERVER_URL: &str = "demo-mode-server-url";
pub const DEMO_MODE_SCREENSAVER_APP: &str = "demo-mode-screensaver-extension";
pub const DEMO_MODE_SWA_CONTENT_DIRECTORY: &str = "demo-mode-swa-content-directory";
pub const DEMO_MODE_RESOURCE_DIRECTORY: &str = "demo-mode-resource-directory";
pub const DERELICT_DETECTION_TIMEOUT: &str = "derelict-detection-timeout";
pub const DERELICT_IDLE_TIMEOUT: &str = "derelict-idle-timeout";
pub const DISABLE_ARC_CPU_RESTRICTION: &str = "disable-arc-cpu-restriction";
pub const DISABLE_ARC_OPT_IN_VERIFICATION: &str = "disable-arc-opt-in-verification";
pub const DISABLE_BIRCH_WEATHER_API_FOR_TESTING: &str = "disable-birch-weather-api-for-testing";
pub const DISABLE_DEMO_MODE: &str = "disable-demo-mode";
pub const DISABLE_DEVICE_DISABLING: &str = "disable-device-disabling";
pub const DISABLE_DRIVE_FS_FOR_TESTING: &str = "disable-drive-fs-for-testing";
pub const DISABLE_FINE_GRAINED_TIME_ZONE_DETECTION: &str =
    "disable-fine-grained-time-zone-detection";
pub const DISABLE_FIRST_RUN_UI: &str = "disable-first-run-ui";
pub const DISABLE_GAIA_SERVICES: &str = "disable-gaia-services";
pub const DISABLE_HID_DETECTION_ON_OOBE_FOR_TESTING: &str = "disable-hid-detection-on-oobe";
pub const DISABLE_LOGGING_REDIRECT: &str = "disable-logging-redirect";
pub const DISABLE_LOGIN_ANIMATIONS: &str = "disable-login-animations";
pub const DISABLE_LOGIN_SCREEN_APPS: &str = "disable-login-screen-apps";
pub const DISABLE_MACHINE_CERT_REQUEST: &str = "disable-machine-cert-request";
pub const DISABLE_OOBE_CHROME_VOX_HINT_TIMER_FOR_TESTING: &str =
    "disable-oobe-chromevox-hint-timer-for-testing";
pub const OOBE_SKIP_NETWORK_SETUP_FOR_TESTING: &str = "oobe-skip-network-setup-for-testing";
pub const DISABLE_OOBE_NETWORK_SCREEN_SKIPPING_FOR_TESTING: &str =
    "disable-oobe-network-screen-skipping-for-testing";
pub const DISABLE_PER_USER_TIMEZONE: &str = "disable-per-user-timezone";
pub const DISABLE_POWER_BUTTON_IN_TABLET_MODE: &str = "disable-power-button-in-tablet-mode";
pub const DISABLE_ROLLBACK_OPTION: &str = "disable-rollback-option";
pub const DISABLE_VOLUME_ADJUST_SOUND: &str = "disable-volume-adjust-sound";
pub const DISABLE_ZERO_BROWSERS_OPEN_FOR_TESTS: &str = "disable-zero-browsers-open-for-tests";
pub const DISABLE_WELCOME_RECAP_FOR_FACTORY_TEST: &str =
    "disable-welcome-recap-for-factory-testing";
pub const ENABLE_ARC: &str = "enable-arc";
pub const ENABLE_ARC_VM: &str = "enable-arcvm";
pub const ENABLE_ARC_VM_DLC: &str = "enable-arcvm-dlc";
pub const ARC_VM_DLC_HARDWARE_REQUIREMENT_SATISFIED: &str = "arcvm-dlc-hardware-satisfied";
pub const ENABLE_BIRCH_WEATHER_API_FOR_TESTING_OVERRIDE: &str =
    "enable-birch-weather-api-for-testing-override";
pub const ENABLE_CAST_RECEIVER: &str = "enable-cast-receiver";
pub const ENABLE_DIM_SHELF: &str = "enable-dim-shelf";
pub const ENABLE_EXTENSION_ASSETS_SHARING: &str = "enable-extension-assets-sharing";
pub const ENABLE_HOUDINI: &str = "enable-houdini";
pub const ENABLE_HOUDINI64: &str = "enable-houdini64";
pub const ENABLE_NDK_TRANSLATION: &str = "enable-ndk-translation";
pub const ENABLE_NDK_TRANSLATION64: &str = "enable-ndk-translation64";
pub const ENABLE_OOBE_CHROME_VOX_HINT_FOR_DEV_MODE: &str =
    "enable-oobe-chromevox-hint-timer-for-dev-mode";
pub const ENABLE_OOBE_TEST_API: &str = "enable-oobe-test-api";
pub const ENABLE_REQUISITION_EDITS: &str = "enable-requisition-edits";
pub const ENABLE_TABLET_FORM_FACTOR: &str = "enable-tablet-form-factor";
pub const ENABLE_TOUCH_CALIBRATION_SETTING: &str = "enable-touch-calibration-setting";
pub const ENABLE_TOUCHPAD_THREE_FINGER_CLICK: &str = "enable-touchpad-three-finger-click";
pub const ENTERPRISE_DISABLE_ARC: &str = "enterprise-disable-arc";
pub const ENTERPRISE_FORCE_MANUAL_ENROLLMENT_IN_TEST_BUILDS: &str =
    "enterprise-force-manual-enrollment-in-test-builds";
pub const ENTERPRISE_ENABLE_FORCED_RE_ENROLLMENT_ON_FLEX: &str =
    "enterprise-enable-forced-re-enrollment-on-flex";
pub const ENTERPRISE_ENABLE_UNIFIED_STATE_DETERMINATION: &str =
    "enterprise-enable-state-determination";
pub const DISALLOW_POLICY_BLOCK_DEV_MODE: &str = "disallow-policy-block-dev-mode";
pub const EOL_IGNORE_PROFILE_CREATION_TIME: &str = "eol-ignore-profile-creation-time";
pub const EOL_RESET_DISMISSED_PREFS: &str = "eol-reset-dismissed-prefs";
pub const EXTENSION_INSTALL_EVENT_CHROME_LOG_FOR_TESTS: &str =
    "extension-install-event-chrome-log-for-tests";
pub const EXTERNAL_METRICS_COLLECTION_INTERVAL: &str = "external-metrics-collection-interval";
pub const EXTRA_WEB_APPS_DIR: &str = "extra-web-apps-dir";
pub const FAKE_ARC_RECOMMENDED_APPS_FOR_TESTING: &str = "fake-arc-recommended-apps-for-testing";
pub const FAKE_DRIVE_FS_LAUNCHER_CHROOT_PATH: &str = "fake-drivefs-launcher-chroot-path";
pub const FAKE_DRIVE_FS_LAUNCHER_SOCKET_PATH: &str = "fake-drivefs-launcher-socket-path";
pub const FINGERPRINT_SENSOR_LOCATION: &str = "fingerprint-sensor-location";
pub const FIRST_EXEC_AFTER_BOOT: &str = "first-exec-after-boot";
pub const FORCE_BIRCH_FAKE_CORAL_BACKEND: &str = "force-birch-fake-coral-backend";
pub const FORCE_BIRCH_FAKE_CORAL_GROUP: &str = "force-birch-fake-coral-group";
pub const FORCE_BIRCH_FETCH: &str = "force-birch-fetch";
pub const FORCE_BIRCH_RELEASE_NOTES: &str = "force-birch-release-notes";
pub const FORCE_CRYPTOHOME_RECOVERY_FOR_TESTING: &str = "force-cryptohome-recovery-for-testing";
pub const FORCE_DEV_TOOLS_AVAILABLE: &str = "force-devtools-available";
pub const FORCE_FIRST_RUN_UI: &str = "force-first-run-ui";
pub const FORCE_HWID_CHECK_RESULT_FOR_TEST: &str = "force-hwid-check-result-for-test";
pub const FORCE_HAPPINESS_TRACKING_SYSTEM: &str = "force-happiness-tracking-system";
pub const FORCE_LAUNCH_BROWSER: &str = "force-launch-browser";
pub const FORCE_LOGIN_MANAGER_IN_TESTS: &str = "force-login-manager-in-tests";
pub const FORCE_SHOW_CURSOR: &str = "force-show-cursor";
pub const FORCE_SHOW_RELEASE_TRACK: &str = "force-show-release-track";
pub const FORCE_TABLET_POWER_BUTTON: &str = "force-tablet-power-button";
pub const FORM_FACTOR: &str = "form-factor";
pub const GROWTH_CAMPAIGNS: &str = "growth-campaigns";
pub const GROWTH_CAMPAIGNS_CLEAR_EVENTS_AT_SESSION_START: &str =
    "growth-campaigns-clear-events-at-session-start";
pub const GROWTH_CAMPAIGNS_PATH: &str = "growth-campaigns-path";
pub const GROWTH_CAMPAIGNS_CURRENT_TIME_SECONDS_SINCE_UNIX_EPOCH: &str =
    "growth-campaigns-current-time";
pub const GROWTH_CAMPAIGNS_REGISTERED_TIME_SECONDS_SINCE_UNIX_EPOCH: &str =
    "growth-campaigns-registered-time";
pub const GROWTH_CAMPAIGNS_DELAYED_TRIGGER_TIME_IN_SECS: &str =
    "growth-campaigns-delayed-trigger-time-in-secs";
pub const GUEST_SESSION: &str = "bwsi";
pub const GUEST_WALLPAPER_LARGE: &str = "guest-wallpaper-large";
pub const GUEST_WALLPAPER_SMALL: &str = "guest-wallpaper-small";
pub const HAS_CHROME_OS_KEYBOARD: &str = "has-chromeos-keyboard";
pub const HAS_HPS: &str = "has-hps";
pub const HAS_INTERNAL_STYLUS: &str = "has-internal-stylus";
pub const HAS_NUMBER_PAD: &str = "has-number-pad";
pub const HOMEDIR: &str = "homedir";
pub const IGNORE_ARC_VM_DEV_CONF: &str = "ignore-arcvm-dev-conf";
pub const IGNORE_UNKNOWN_AUTH_FACTORS: &str = "ignore-unknown-auth-factors";
pub const IGNORE_USER_PROFILE_MAPPING_FOR_TESTS: &str = "ignore-user-profile-mapping-for-tests";
pub const INSTALL_LOG_FAST_UPLOAD_FOR_TESTS: &str = "install-log-fast-upload-for-tests";
pub const KIOSK_SPLASH_SCREEN_MIN_TIME_SECONDS: &str = "kiosk-splash-screen-min-time-seconds";
pub const LAUNCH_RMA: &str = "launch-rma";
pub const LOBSTER_FEATURE_KEY: &str = "lobster-feature-key";
pub const LOGIN_MANAGER: &str = "login-manager";
pub const LOGIN_PROFILE: &str = "login-profile";
pub const LOGIN_USER: &str = "login-user";
pub const BROWSER_DATA_MIGRATION_FOR_USER: &str = "browser-data-migration-for-user";
pub const BROWSER_DATA_MIGRATION_MODE: &str = "browser-data-migration-mode";
pub const BROWSER_DATA_BACKWARD_MIGRATION_FOR_USER: &str =
    "browser-data-backward-migration-for-user";
pub const BROWSER_DATA_BACKWARD_MIGRATION_MODE: &str = "browser-data-backward-migration-mode";
pub const FORCE_BROWSER_DATA_BACKWARD_MIGRATION: &str = "force-browser-data-backward-migration";
pub const FORCE_BROWSER_DATA_MIGRATION_FOR_TESTING: &str =
    "force-browser-data-migration-for-testing";
pub const MARKETING_OPT_IN_URL: &str = "marketing-opt-in-url";
pub const NATURAL_SCROLL_DEFAULT: &str = "enable-natural-scroll-default";
pub const NOTE_TAKING_APP_IDS: &str = "note-taking-app-ids";
pub const OOBE_DISABLE_PRE_CONSENT_METRICS_FOR_TESTING: &str =
    "oobe-disable-pre-consent-metrics-for-testing";
pub const OOBE_EULA_URL_FOR_TESTS: &str = "oobe-eula-url-for-tests";
pub const OOBE_FORCE_TABLET_FIRST_RUN: &str = "oobe-force-tablet-first-run";
pub const OOBE_LARGE_SCREEN_SPECIAL_SCALING: &str = "oobe-large-screen-special-scaling";
pub const OOBE_PRINT_FRONTEND_LOAD_TIMINGS: &str = "oobe-print-frontend-load-timings";
pub const OOBE_SCREENSHOT_DIRECTORY: &str = "oobe-screenshot-dir";
pub const OOBE_SHOW_ACCESSIBILITY_BUTTON_ON_MARKETING_OPT_IN_FOR_TESTING: &str =
    "oobe-show-accessibility-button-on-marketing-opt-in-for-testing";
pub const OOBE_SKIP_NEW_USER_CHECK_FOR_TESTING: &str = "oobe-skip-new-user-check-for-testing";
pub const OOBE_SKIP_POST_LOGIN: &str = "oobe-skip-postlogin";
pub const OOBE_SKIP_SPLIT_MODIFIER_CHECK_FOR_TESTING: &str =
    "oobe-skip-split-modifier-check-for-testing";
pub const OOBE_SKIP_TO_LOGIN: &str = "oobe-skip-to-login";
pub const OOBE_TIMER_INTERVAL: &str = "oobe-timer-interval";
pub const OOBE_TIMEZONE_OVERRIDE_FOR_TESTS: &str = "oobe-timezone-override-for-tests";
pub const OOBE_TRIGGER_SYNC_TIMEOUT_FOR_TESTS: &str = "oobe-trigger-sync-timeout-for-tests";
pub const OVERVIEW_BUTTON_FOR_TESTS: &str = "overview-button-for-tests";
pub const OVERSCAN_INSETS_OVERRIDE: &str = "overscan-insets-override";
pub const HIDDEN_NETWORK_MIGRATION_INTERVAL: &str = "hidden-network-migration-interval";
pub const HIDDEN_NETWORK_MIGRATION_AGE: &str = "hidden-network-migration-age";
pub const PRINTING_PPD_CHANNEL: &str = "printing-ppd-channel";
pub const PRINTING_PPD_CHANNEL_PRODUCTION: &str = "production";
pub const PRINTING_PPD_CHANNEL_STAGING: &str = "staging";
pub const PRINTING_PPD_CHANNEL_DEV: &str = "dev";
pub const PRINTING_PPD_CHANNEL_LOCALHOST: &str = "localhost";
pub const PRIVACY_POLICY_HOST_FOR_TESTS: &str = "privacy-policy-host-for-tests";
pub const PROFILE_REQUIRES_POLICY: &str = "profile-requires-policy";
pub const PUBLIC_ACCOUNTS_SAML_ACL_URL: &str = "public-accounts-saml-acl-url";
pub const QS_ADD_FAKE_BLUETOOTH_DEVICES: &str = "qs-add-fake-bluetooth-devices";
pub const QS_ADD_FAKE_CAST_DEVICES: &str = "qs-add-fake-cast-devices";
pub const QS_SHOW_LOCALE_TILE: &str = "qs-show-locale-tile";
pub const REGULATORY_LABEL_DIR: &str = "regulatory-label-dir";
pub const REMOTE_REBOOT_COMMAND_DELAY_IN_SECONDS_FOR_TESTING: &str =
    "remote-reboot-command-timeout-in-seconds-for-testing";
pub const REVEN_BRANDING: &str = "reven-branding";
pub const RLZ_PING_DELAY: &str = "rlz-ping-delay";
pub const RMA_NOT_ALLOWED: &str = "rma-not-allowed";
pub const SAFE_MODE: &str = "safe-mode";
pub const SAML_PASSWORD_CHANGE_URL: &str = "saml-password-change-url";
pub const SCHEDULED_REBOOT_GRACE_PERIOD_IN_SECONDS_FOR_TESTING: &str =
    "scheduled-reboot-grace-period-in-seconds-for-testing";
pub const SCHEDULER_CONFIGURATION_CONSERVATIVE: &str = "conservative";
pub const SCHEDULER_CONFIGURATION_DEFAULT: &str = "scheduler-configuration-default";
pub const SCHEDULER_CONFIGURATION_PERFORMANCE: &str = "performance";
pub const SCHEDULER_CONFIGURATION: &str = "scheduler-configuration";
pub const SHELF_HOTSEAT: &str = "shelf-hotseat";
pub const SHORT_MERGE_SESSION_TIMEOUT_FOR_TEST: &str = "short-merge-session-timeout-for-test";
pub const SHOW_LOGIN_DEV_OVERLAY: &str = "show-login-dev-overlay";
pub const SHOW_OOBE_DEV_OVERLAY: &str = "show-oobe-dev-overlay";
pub const SHOW_TAPS: &str = "show-taps";
pub const SKIP_FORCE_ONLINE_SIGN_IN_FOR_TESTING: &str = "skip-force-online-signin-for-testing";
pub const SKIP_MULTIDEVICE_SCREEN_FOR_TESTING: &str = "skip-multidevice-screen";
pub const SKIP_REORDER_NUDGE_SHOW_THRESHOLD_DURATION_FOR_TEST: &str =
    "skip-reorder-nudge-show-threshold-duration";
pub const STABILIZE_TIME_DEPENDENT_VIEW_FOR_TESTS: &str = "stabilize-time-dependent-view-for-tests";
pub const SUPPORTS_CLAMSHELL_AUTO_ROTATION: &str = "supports-clamshell-auto-rotation";
pub const SUPPRESS_MESSAGE_CENTER_POPUPS: &str = "suppress-message-center-popups";
pub const TELEMETRY_EXTENSION_DIRECTORY: &str = "telemetry-extension-dir";
pub const TEMPORARY_ALLOW_EMPTY_PASSWORDS_IN_TESTS: &str = "allow-empty-passwords-in-tests";
pub const TEST_ENCRYPTION_MIGRATION_UI: &str = "test-encryption-migration-ui";
pub const TEST_NAME: &str = "test-name";
pub const TEST_WALLPAPER_SERVER: &str = "test-wallpaper-server";
pub const TETHER_HOST_SCANS_IGNORE_WIRED_CONNECTIONS: &str =
    "tether-host-scans-ignore-wired-connections";
pub const TETHER_STUB: &str = "tether-stub";
pub const TOUCHSCREEN_USABLE_WHILE_SCREEN_OFF: &str = "touchscreen-usable-while-screen-off";
pub const TPM_IS_DYNAMIC: &str = "tpm-is-dynamic";
pub const UNFILTERED_BLUETOOTH_DEVICES: &str = "unfiltered-bluetooth-devices";
pub const UPDATE_REQUIRED_AUE_FOR_TEST: &str = "aue-reached-for-update-required-test";
pub const USE_FAKE_CRAS_AUDIO_CLIENT_FOR_D_BUS: &str = "use-fake-cras-audio-client-for-dbus";
pub const USE_MY_FILES_IN_USER_DATA_DIR_FOR_TESTING: &str =
    "use-myfiles-in-user-data-dir-for-testing";
pub const WEB_UI_DATA_SOURCE_PATH_FOR_TESTING: &str = "web-ui-data-source-path-for-testing";
pub const GET_ACCESS_TOKEN_FOR_TEST: &str = "get-access-token-for-test";
pub const PREVENT_KIOSK_AUTOLAUNCH_FOR_TESTING: &str = "prevent-kiosk-autolaunch-for-testing";
pub const ALLOW_DEFAULT_SHELF_PIN_LAYOUT_IGNORING_SYNC: &str =
    "ash-allow-default-shelf-pin-layout-ignoring-sync";
pub const FORCE_REFRESH_RATE_THROTTLE: &str = "force-refresh-rate-throttle";
pub const APP_MODE_AUTH_CODE: &str = "app-mode-auth-code";
pub const APP_MODE_O_AUTH2_TOKEN: &str = "app-mode-oauth-token";
pub const MONITORING_DESTINATION_ID: &str = "monitoring-destination-id";
pub const SYSTEM_LOG_UPLOAD_FREQUENCY: &str = "system-log-upload-frequency";
pub const CUSTOM_ANDROID_MESSAGES_DOMAIN: &str = "custom-android-messages-domain";
pub const NEARBY_SHARE_VERBOSE_LOGGING: &str = "nearby-share-verbose-logging";

const CONTEXTUAL_NUDGES_MIN_INTERVAL: TimeDelta = TimeDelta::from_secs(0);
const CONTEXTUAL_NUDGES_MAX_INTERVAL: TimeDelta = TimeDelta::from_secs(60);

/// C++ `ash::switches::IsAuthSessionCryptohomeEnabled()`.
pub fn is_auth_session_cryptohome_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(CRYPTOHOME_USE_AUTH_SESSION)
}

/// C++ `ash::switches::IsCellularFirstDevice()`.
pub fn is_cellular_first_device(command_line: &CommandLine) -> bool {
    command_line.has_switch(CELLULAR_FIRST)
}

/// C++ `ash::switches::IsRevenBranding()`.
pub fn is_reven_branding(command_line: &CommandLine) -> bool {
    command_line.has_switch(REVEN_BRANDING)
}

/// C++ `ash::switches::ShouldTetherHostScansIgnoreWiredConnections()`.
pub fn should_tether_host_scans_ignore_wired_connections(command_line: &CommandLine) -> bool {
    command_line.has_switch(TETHER_HOST_SCANS_IGNORE_WIRED_CONNECTIONS)
}

/// C++ `ash::switches::ShouldSkipNewUserCheckForTesting()`.
pub fn should_skip_new_user_check_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_SKIP_NEW_USER_CHECK_FOR_TESTING)
}

/// C++ `ash::switches::ShouldSkipSplitModifierCheckForTesting()`.
pub fn should_skip_split_modifier_check_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_SKIP_SPLIT_MODIFIER_CHECK_FOR_TESTING)
}

/// C++ `ash::switches::ShouldSkipOobePostLogin()`.
pub fn should_skip_oobe_post_login(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_SKIP_POST_LOGIN)
}

/// C++ `ash::switches::ShouldDisablePreConsentMetricsForTesting()`.
pub fn should_disable_pre_consent_metrics_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_DISABLE_PRE_CONSENT_METRICS_FOR_TESTING)
}

/// C++ `ash::switches::ShouldShowAccessibilityButtonOnMarketingOptInForTesting()`.
pub fn should_show_accessibility_button_on_marketing_opt_in_for_testing(
    command_line: &CommandLine,
) -> bool {
    command_line.has_switch(OOBE_SHOW_ACCESSIBILITY_BUTTON_ON_MARKETING_OPT_IN_FOR_TESTING)
}

/// C++ `ash::switches::IsTabletFormFactor()`.
pub fn is_tablet_form_factor(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_TABLET_FORM_FACTOR)
}

/// C++ `ash::switches::ShouldMultideviceScreenBeSkippedForTesting()`.
pub fn should_multidevice_screen_be_skipped_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(SKIP_MULTIDEVICE_SCREEN_FOR_TESTING)
}

/// C++ `ash::switches::IsGaiaServicesDisabled()`.
pub fn is_gaia_services_disabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(DISABLE_GAIA_SERVICES)
}

/// C++ `ash::switches::IsArcCpuRestrictionDisabled()`.
pub fn is_arc_cpu_restriction_disabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(DISABLE_ARC_CPU_RESTRICTION)
}

/// C++ `ash::switches::IsTpmDynamic()`.
pub fn is_tpm_dynamic(command_line: &CommandLine) -> bool {
    command_line.has_switch(TPM_IS_DYNAMIC)
}

/// C++ `ash::switches::IsUnfilteredBluetoothDevicesEnabled()`.
pub fn is_unfiltered_bluetooth_devices_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(UNFILTERED_BLUETOOTH_DEVICES)
}

/// C++ `ash::switches::ShouldOobeUseTabletModeFirstRun()`.
pub fn should_oobe_use_tablet_mode_first_run(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_FORCE_TABLET_FIRST_RUN)
}

/// C++ `ash::switches::ShouldScaleOobe()`.
pub fn should_scale_oobe(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_LARGE_SCREEN_SPECIAL_SCALING)
}

/// C++ `ash::switches::IsAueReachedForUpdateRequiredForTest()`.
pub fn is_aue_reached_for_update_required_for_test(command_line: &CommandLine) -> bool {
    command_line.has_switch(UPDATE_REQUIRED_AUE_FOR_TEST)
}

/// C++ `ash::switches::AreEmptyPasswordsAllowedForForTesting()`.
pub fn are_empty_passwords_allowed_for_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(TEMPORARY_ALLOW_EMPTY_PASSWORDS_IN_TESTS)
}

/// C++ `ash::switches::IsOOBEChromeVoxHintTimerDisabledForTesting()`.
pub fn is_oobe_chrome_vox_hint_timer_disabled_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(DISABLE_OOBE_CHROME_VOX_HINT_TIMER_FOR_TESTING)
}

/// C++ `ash::switches::IsOOBENetworkSetupSkippedForTesting()`.
pub fn is_oobe_network_setup_skipped_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(OOBE_SKIP_NETWORK_SETUP_FOR_TESTING)
}

/// C++ `ash::switches::IsOOBENetworkScreenSkippingDisabledForTesting()`.
pub fn is_oobe_network_screen_skipping_disabled_for_testing(command_line: &CommandLine) -> bool {
    command_line.has_switch(DISABLE_OOBE_NETWORK_SCREEN_SKIPPING_FOR_TESTING)
}

/// C++ `ash::switches::IsOOBEChromeVoxHintEnabledForDevMode()`.
pub fn is_oobe_chrome_vox_hint_enabled_for_dev_mode(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_OOBE_CHROME_VOX_HINT_FOR_DEV_MODE)
}

/// C++ `ash::switches::IsOverviewButtonEnabledForTests()`.
pub fn is_overview_button_enabled_for_tests(command_line: &CommandLine) -> bool {
    command_line.has_switch(OVERVIEW_BUTTON_FOR_TESTS)
}

/// C++ `ash::switches::IsDeviceRequisitionConfigurable()`.
pub fn is_device_requisition_configurable(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_REQUISITION_EDITS)
}

/// C++ `ash::switches::IsOsInstallAllowed()`.
pub fn is_os_install_allowed(command_line: &CommandLine) -> bool {
    command_line.has_switch(ALLOW_OS_INSTALL)
}

/// C++ `ash::switches::ContextualNudgesResetShownCount()`.
pub fn contextual_nudges_reset_shown_count(command_line: &CommandLine) -> bool {
    command_line.has_switch(ASH_CONTEXTUAL_NUDGES_RESET_SHOWN_COUNT)
}

/// C++ `ash::switches::IsUsingShelfAutoDim()`.
pub fn is_using_shelf_auto_dim(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_DIM_SHELF)
}

/// C++ `ash::switches::HasHps()`.
pub fn has_hps(command_line: &CommandLine) -> bool {
    command_line.has_switch(HAS_HPS)
}

/// C++ `ash::switches::IsSkipRecorderNudgeShowThresholdDurationEnabled()`.
pub fn is_skip_recorder_nudge_show_threshold_duration_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(SKIP_REORDER_NUDGE_SHOW_THRESHOLD_DURATION_FOR_TEST)
}

/// C++ `ash::switches::IsStabilizeTimeDependentViewForTestsEnabled()`.
pub fn is_stabilize_time_dependent_view_for_tests_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(STABILIZE_TIME_DEPENDENT_VIEW_FOR_TESTS)
}

/// C++ `ash::switches::UseFakeCrasAudioClientForDBus()`.
pub fn use_fake_cras_audio_client_for_d_bus(command_line: &CommandLine) -> bool {
    command_line.has_switch(USE_FAKE_CRAS_AUDIO_CLIENT_FOR_D_BUS)
}

/// C++ `ash::switches::ShouldAllowDefaultShelfPinLayoutIgnoringSync()`.
pub fn should_allow_default_shelf_pin_layout_ignoring_sync(command_line: &CommandLine) -> bool {
    command_line.has_switch(ALLOW_DEFAULT_SHELF_PIN_LAYOUT_IGNORING_SYNC)
}

/// C++ `ash::switches::IsPerUserTimezoneEnabled()`.
pub fn is_per_user_timezone_enabled(command_line: &CommandLine) -> bool {
    !command_line.has_switch(DISABLE_PER_USER_TIMEZONE)
}

/// C++ `ash::switches::IsFineGrainedTimeZoneDetectionEnabled()`.
pub fn is_fine_grained_time_zone_detection_enabled(command_line: &CommandLine) -> bool {
    !command_line.has_switch(DISABLE_FINE_GRAINED_TIME_ZONE_DETECTION)
}

/// C++ `ash::switches::ContextualNudgesInterval()`: the `--ash-contextual-nudges-interval`
/// value in seconds, clamped to 0 to 60 seconds.
pub fn contextual_nudges_interval(command_line: &CommandLine) -> Option<TimeDelta> {
    if !command_line.has_switch(ASH_CONTEXTUAL_NUDGES_INTERVAL) {
        return None;
    }
    let seconds = crate::ash_features::string_to_i32(
        command_line.switch_value(ASH_CONTEXTUAL_NUDGES_INTERVAL),
    )?;
    let cooldown = TimeDelta::from_secs(i64::from(seconds));
    Some(cooldown.clamp(
        CONTEXTUAL_NUDGES_MIN_INTERVAL,
        CONTEXTUAL_NUDGES_MAX_INTERVAL,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!("cryptohome-use-authsession", CRYPTOHOME_USE_AUTH_SESSION);
        assert_eq!("reven-branding", REVEN_BRANDING);
    }

    #[test]
    fn boolean_switches() {
        let line = CommandLine::from_argv(["chrome", "--enable-tablet-form-factor"]);
        assert!(is_tablet_form_factor(&line));
        assert!(!is_gaia_services_disabled(&line));
        assert!(is_per_user_timezone_enabled(&CommandLine::from_argv([
            "chrome"
        ])));
        let disabled = CommandLine::from_argv(["chrome", "--disable-per-user-timezone"]);
        assert!(!is_per_user_timezone_enabled(&disabled));
    }

    #[test]
    fn contextual_nudges_interval_is_clamped() {
        let none = CommandLine::from_argv(["chrome"]);
        assert_eq!(None, contextual_nudges_interval(&none));
        let long = CommandLine::from_argv(["chrome", "--ash-contextual-nudges-interval=500"]);
        assert_eq!(
            Some(TimeDelta::from_secs(60)),
            contextual_nudges_interval(&long)
        );
        let short = CommandLine::from_argv(["chrome", "--ash-contextual-nudges-interval=-5"]);
        assert_eq!(Some(TimeDelta::ZERO), contextual_nudges_interval(&short));
        let bad = CommandLine::from_argv(["chrome", "--ash-contextual-nudges-interval=soon"]);
        assert_eq!(None, contextual_nudges_interval(&bad));
        let mid = CommandLine::from_argv(["chrome", "--ash-contextual-nudges-interval=20"]);
        assert_eq!(
            Some(TimeDelta::from_secs(20)),
            contextual_nudges_interval(&mid)
        );
    }
}
