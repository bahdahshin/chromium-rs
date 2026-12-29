// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Names of the preferences of the `ash::prefs` namespace
//! (ash/constants/ash_pref_names.h).
//!
//! The C++ names are `k...`. Here they are SCREAMING_SNAKE_CASE, and the
//! values are the same strings. The C++ `inline constexpr` and `const`
//! declarations both become `pub const`.

/// Map of strings to values used for assistive input settings.
pub const ASSISTIVE_INPUT_FEATURE_SETTINGS: &str = "assistive_input_feature_settings";

/// A boolean pref of whether assist personal info is enabled.
pub const ASSIST_PERSONAL_INFO_ENABLED: &str = "assistive_input.personal_info_enabled";

/// A boolean pref of whether assist predictive writing is enabled.
pub const ASSIST_PREDICTIVE_WRITING_ENABLED: &str = "assistive_input.predictive_writing_enabled";

/// A boolean pref of whether Google Calendar Integration is enabled.
/// Disabling this pref disables calendar list and event list fetches from
/// the user's Google Calendar, preventing them from viewing their Google
/// Calendar events in the system tray - Calendar widget.
pub const CALENDAR_INTEGRATION_ENABLED: &str = "ash.calendar_integration_enabled";

/// Pref which stores a list of enabled Google integrations such as Calendar,
/// Classroom, Tasks, etc. Individual integration names should not be changed
/// because they are used in the `ContextualGoogleIntegrationsConfiguration`
/// policy and metrics.
pub const CONTEXTUAL_GOOGLE_INTEGRATIONS_CONFIGURATION: &str =
    "ash.contextual_google_integrations_configuration";

pub const GOOGLE_CALENDAR_INTEGRATION_NAME: &str = "GoogleCalendar";

pub const GOOGLE_CLASSROOM_INTEGRATION_NAME: &str = "GoogleClassroom";

pub const GOOGLE_TASKS_INTEGRATION_NAME: &str = "GoogleTasks";

pub const CHROME_SYNC_INTEGRATION_NAME: &str = "ChromeSync";

pub const GOOGLE_DRIVE_INTEGRATION_NAME: &str = "GoogleDrive";

pub const WEATHER_INTEGRATION_NAME: &str = "Weather";

/// A boolean pref of whether emoji suggestion is enabled.
pub const EMOJI_SUGGESTION_ENABLED: &str = "assistive_input.emoji_suggestion_enabled";

/// A boolean pref of whether emoji suggestion is enabled for managed device.
pub const EMOJI_SUGGESTION_ENTERPRISE_ALLOWED: &str =
    "assistive_input.emoji_suggestion.enterprise_allowed";

/// A boolean pref of whether MagicBoost is enabled.
pub const MAGIC_BOOST_ENABLED: &str = "settings.magic_boost_enabled";

/// An integer pref used by an admin policy to control the settings of Help Me
/// Write (HMW). See the policy at HelpMeWriteSettings.yaml.
pub const HMW_MANAGED_SETTINGS: &str = "settings.managed.help_me_write";

/// A boolean pref of whether orca is enabled.
pub const ORCA_ENABLED: &str = "assistive_input.orca_enabled";

pub const ORCA_FEEDBACK_ENABLED: &str = "assistive_input.orca_feedback_enabled";

pub const MANAGED_ORCA_ENABLED: &str = "assistive_input.managed.orca_enabled";

/// A boolean pref of whether Help Me Read (HMR) is enabled.
pub const HMR_ENABLED: &str = "settings.mahi_enabled";

/// An integer pref used by an admin policy to control the settings of Help Me
/// Read (HMR). See the policy at HelpMeReadSettings.yaml.
pub const HMR_MANAGED_SETTINGS: &str = "settings.managed.help_me_read";

/// An integer pref that stores the times the Mahi nudge has been shown.
pub const MAHI_NUDGE_SHOWN_COUNT: &str = "mahi.nudge_shown_count";

/// A time pref that stores the time the Mahi nudge was last shown.
pub const MAHI_NUDGE_LAST_SHOWN_TIME: &str = "mahi.nudge_last_shown";

/// An integer pref which indicates the HMR (Quick answers and Mahi) consent
/// status from the user.
pub const HMR_CONSENT_STATUS: &str = "settings.hmr.consent_status";

/// An integer pref which indicates the number of times the HMR (Quick answers
/// and Mahi) consent window has been dismissed by the user.
pub const HMR_CONSENT_WINDOW_DISMISS_COUNT: &str = "settings.hmr.consent_window_dismiss_count";

/// An integer pref used by an admin policy to control the settings of
/// Gen AI Photo Editing. See the policy at GenAIPhotoEditingSettings.yaml.
pub const GEN_AI_PHOTO_EDITING_SETTINGS: &str = "ash.gen_ai_photo_editing_settings";

/// A boolean pref of whether Lobster is enabled.
pub const LOBSTER_ENABLED: &str = "settings.lobster_enabled";

/// An integer pref that records whether Lobster is allowed by enterprise
/// policy.
/// This integer has three valid values:
/// - 0: Allowed with model improvement.
/// - 1: Allowed without model improvement.
/// - 2: Disallowed.
///
/// Any other value outside of the range should behave identically to 1.
pub const LOBSTER_ENTERPRISE_POLICY_SETTINGS: &str = "settings.lobster.enterprise_settings";

/// A boolean pref used by an admin policy to enable/disable particular
/// features on the physical keyboard. See the policy at
/// PhysicalKeyboardAutocorrect.yml.
pub const MANAGED_PHYSICAL_KEYBOARD_AUTOCORRECT_ALLOWED: &str =
    "settings.ime.managed.physical_keyboard.autocorrect_enabled";

/// A boolean pref used by an admin policy to enable/disable particular
/// features on the physical keyboard. See the policy at
/// PhysicalKeyboardPredictiveWriting.yml.
pub const MANAGED_PHYSICAL_KEYBOARD_PREDICTIVE_WRITING_ALLOWED: &str =
    "settings.ime.managed.physical_keyboard.predictive_writing_enabled";

/// An integer pref which indicates the orca consent status from the user.
pub const ORCA_CONSENT_STATUS: &str = "ash.orca.consent_status";

/// An integer pref which indicates the number of times the orca consent window
/// has been dismissed by the user.
pub const ORCA_CONSENT_WINDOW_DISMISS_COUNT: &str = "ash.orca.consent_window_dismiss_count";

/// A boolean pref of whether GIF support is enabled in emoji picker.
pub const EMOJI_PICKER_GIF_SUPPORT_ENABLED: &str = "emoji_picker.gif_support_enabled";

/// A dictionary storing the history of emoji picker inputs. The history is keyed
/// by the emoji picker categories, i.e. "emoji", "symbol" and "emoticon". The
/// history value for each category is a list of objects, each should at least
/// contain a "text" field indicating the inputted emoji/symbol/emoticon.
pub const EMOJI_PICKER_HISTORY: &str = "emoji_picker.history";

/// A dictionary storing user preferences for emoji picker.
pub const EMOJI_PICKER_PREFERENCES: &str = "emoji_picker.preferences";

/// An integer pref which indicates the number of times the user selects the caps
/// lock toggle in the picker. The number will be halved together with
/// `caps_lock_displayed_count` whenever `caps_lock_displayed_count` reaches a
/// threshold so that recent usages have more weights when calculating the ratio
/// between them.
pub const QUICK_INSERT_LOCK_SELECTED_COUNT_PREF_NAME: &str = "ash.picker.caps_lock_selected_count";

/// An integer pref which indicates the number of times the caps lock toggle is
/// displayed in the picker zero state view. Only used to calculate the ratio
/// between `caps_lock_selected_count` and itself. It will not grow infinitely
/// but will be halved whenever it reaches a threshold.
pub const QUICK_INSERT_CAPS_LOCK_DISPLAYED_COUNT_PREF_NAME: &str =
    "ash.picker.caps_lock_displayed_count";

/// Pref which stores a list of Embedded Universal Integrated Circuit Card
/// (EUICC) D-Bus paths which have had their installed profiles refreshed from
/// Hermes. Each path is stored as a string.
pub const ESIM_REFRESHED_EUICCS: &str = "cros_esim.refreshed_euiccs";

/// Pref which stores a list of eSIM profiles. Each entry in the list is created
/// by serializing a CellularESimProfile.
pub const ESIM_PROFILES: &str = "cros_esim.esim_profiles";

/// Pref which stores metadata about enterprise managed cellular networks. The
/// metadata includes the name of the network that was provided by policy, the
/// activation code that was used to install an eSIM profile for this network,
/// and the ICCID of the installed profile.
pub const MANAGED_CELLULAR_ESIM_METADATA: &str = "cros_esim.managed_esim_metadata";

/// Pref which stores a dictionary of Integrated Circuit Card IDentifier (ICCID)
/// and Subscription Management - Data Preparation (SMDP+) address pair for each
/// managed cellular network.
pub const MANAGED_CELLULAR_ICCID_SMDP_PAIR: &str = "cros_esim.managed_iccid_smdp_pair";

/// A boolean pref for whether playing charging sounds is enabled.
pub const CHARGING_SOUNDS_ENABLED: &str = "ash.charging_sounds.enabled";

/// A boolean pref indicating whether a user has enabled window snap suggestions.
pub const SNAP_WINDOW_SUGGESTIONS: &str = "ash.snap_window_suggestions.enabled";

/// A boolean pref for whether playing a low battery sound is enabled.
pub const LOW_BATTERY_SOUND_ENABLED: &str = "ash.low_battery_sound.enabled";

/// A dictionary pref to hold the mute setting for all the currently known
/// audio devices.
pub const AUDIO_DEVICES_MUTE: &str = "settings.audio.devices.mute";

/// A dictionary pref storing the gain settings for all the currently known
/// audio input devices.
pub const AUDIO_DEVICES_GAIN_PERCENT: &str = "settings.audio.devices.gain_percent";

/// A dictionary pref storing the volume settings for all the currently known
/// audio output devices.
pub const AUDIO_DEVICES_VOLUME_PERCENT: &str = "settings.audio.devices.volume_percent";

/// An integer pref to initially mute volume if 1. This pref is ignored if
/// |kAudioOutputAllowed| is set to false, but its value is preserved, therefore
/// when the policy is lifted the original mute state is restored.  This setting
/// is here only for migration purposes now. It is being replaced by the
/// |kAudioDevicesMute| setting.
pub const AUDIO_MUTE: &str = "settings.audio.mute";

/// A pref holding the value of the policy used to disable playing audio on
/// ChromeOS devices. This pref overrides |kAudioMute| but does not overwrite
/// it, therefore when the policy is lifted the original mute state is restored.
pub const AUDIO_OUTPUT_ALLOWED: &str = "hardware.audio_output_enabled";

/// A dictionary pref that maps stable device id string to |AudioDeviceState|.
/// Different state values indicate whether or not a device has been selected
/// as the active one for audio I/O, or it's a new plugged device.
pub const AUDIO_DEVICES_STATE: &str = "settings.audio.device_state";

/// A dictionary maps each input device to a unique natural number
/// representing the user preference priority among all.
/// E.g {(0x9a, 1), (0xab, 2), (0xbc, 3), (0xcd, 4)}
pub const AUDIO_INPUT_DEVICES_USER_PRIORITY: &str = "settings.audio.input_user_priority";

/// A dictionary maps each input device to a unique natural number
/// representing the user preference priority among all.
/// E.g {(0x9a, 1), (0xab, 2), (0xbc, 3), (0xcd, 4)}
pub const AUDIO_OUTPUT_DEVICES_USER_PRIORITY: &str = "settings.audio.output_user_priority";

/// A dictionary pref that maps a set of input devices to the user-preferred
/// device among this set. E.g {(0xab,0xbc -> 0xbc), (0xab,0xbc,0xcd -> 0xbc),
/// (0xab,0xbc,0xcd,0xde -> 0xbc)}.
pub const AUDIO_INPUT_DEVICE_PREFERENCE_SET: &str = "settings.audio.input_preference_set";

/// A dictionary pref that maps a set of output devices to the user-preferred
/// device among this set. E.g {(0xab,0xbc -> 0xbc), (0xab,0xbc,0xcd -> 0xbc),
/// (0xab,0xbc,0xcd,0xde -> 0xbc)}.
pub const AUDIO_OUTPUT_DEVICE_PREFERENCE_SET: &str = "settings.audio.output_preference_set";

/// A list pref containing most recently activated input device id list, most
/// recent in the back of the list. E.g {0xab,0xbc,0xcd}.
pub const AUDIO_MOST_RECENT_ACTIVATED_INPUT_DEVICE_IDS: &str =
    "settings.audio.most_recent_activated_input_device_ids";

/// A list pref containing most recently activated output devices id list, most
/// recent in the back of the list. E.g {0xab,0xbc,0xcd}.
pub const AUDIO_MOST_RECENT_ACTIVATED_OUTPUT_DEVICE_IDS: &str =
    "settings.audio.most_recent_activated_output_device_ids";

/// A dictionary pref that maps device id string to the timestamp of the last
/// time the audio device was connected, in
/// `base::Time::InSecondsFSinceUnixEpoch()`'s format.
pub const AUDIO_DEVICES_LAST_SEEN: &str = "settings.audio.last_seen";

/// A string pref storing an identifier that is getting sent with parental
/// consent in EDU account addition flow.
pub const EDU_COEXISTENCE_ID: &str = "account_manager.edu_coexistence_id";

/// A string pref containing valid version of Edu Coexistence Terms of Service.
/// Controlled by EduCoexistenceToSVersion policy.
pub const EDU_COEXISTENCE_TO_S_VERSION: &str = "family_link_user.edu_coexistence_tos_version";

/// A dictionary pref that associates the secondary edu accounts gaia id string
/// with the corresponding accepted Edu Coexistence Terms of Service version
/// number.
pub const EDU_COEXISTENCE_TO_S_ACCEPTED_VERSION: &str =
    "family_link_user.edu_coexistence_tos_accepted_version";

/// A boolean pref indicating if a notification about On Device App Controls
/// has been shown to the user already.
pub const ON_DEVICE_APP_CONTROLS_NOTIFICATION_SHOWN: &str =
    "on_device_app_controls.notification_shown";

/// A string pref that stores the PIN used to unlock parental app controls.
pub const ON_DEVICE_APP_CONTROLS_PIN: &str = "on_device_app_controls.pin";

/// A boolean pref indicating if a PIN has been set up for on-device apps
/// parental controls.
pub const ON_DEVICE_APP_CONTROLS_SETUP_COMPLETED: &str = "on_device_app_controls.setup_completed";

/// A list pref containing details of the apps blocked by on device controls.
pub const ON_DEVICE_APP_CONTROLS_BLOCKED_APPS: &str = "on_device_app_controls.blocked_apps";

/// A boolean pref indicating whether welcome page should be skipped in
/// in-session 'Add account' flow.
pub const SHOULD_SKIP_INLINE_LOGIN_WELCOME_PAGE: &str = "should_skip_inline_login_welcome_page";

/// A dictionary of info for Quirks Client/Server interaction, mostly last server
/// request times, keyed to display product_id's.
pub const QUIRKS_CLIENT_LAST_SERVER_CHECK: &str = "quirks_client.last_server_check";

/// Whether 802.11r Fast BSS Transition is currently enabled.
pub const DEVICE_WI_FI_FAST_TRANSITION_ENABLED: &str = "net.device_wifi_fast_transition_enabled";

/// A boolean pref indicating whether hotspot has been used before.
pub const HAS_HOTSPOT_USED_BEFORE: &str = "ash.hotspot.has_used_before";

/// A boolean pref that controls whether input voice isolation is enabled.
pub const INPUT_VOICE_ISOLATION_ENABLED: &str = "ash.input_voice_isolation_enabled";

/// An integer pref which indicates the preferred mode for voice isolation.
/// This maps to cras::AudioEffectType.
pub const INPUT_VOICE_ISOLATION_PREFERRED_EFFECT: &str =
    "ash.input_voice_isolation_preferred_effect";

/// A boolean pref that controls whether audio focus enforcement (audio ducking)
/// is enabled.
pub const AUDIO_FOCUS_ENFORCEMENT_ENABLED: &str = "ash.audio_focus_enforcement_enabled";

/// A boolean pref that controls whether Krisp noise cancellation is enabled.
pub const INPUT_KRISP_NOISE_CANCELLATION_ENABLED: &str =
    "ash.input_krisp_noise_cancellation_enabled";

/// A boolean pref that controls whether input noise cancellation is enabled.
pub const INPUT_NOISE_CANCELLATION_ENABLED: &str = "ash.input_noise_cancellation_enabled";

/// A boolean pref that controls whether input style transfer is enabled.
pub const INPUT_STYLE_TRANSFER_ENABLED: &str = "ash.input_style_transfer_enabled";

/// The name of an integer pref that counts the number of times we have shown
/// the multitask menu education nudge.
pub const MULTITASK_MENU_NUDGE_CLAMSHELL_SHOWN_COUNT: &str = "ash.wm_nudge.multitask_nudge_count";

pub const MULTITASK_MENU_NUDGE_TABLET_SHOWN_COUNT: &str =
    "cros.wm_nudge.tablet_multitask_nudge_count";

/// The name of a time pref that stores the time we last showed the multitask
/// menu education nudge.
pub const MULTITASK_MENU_NUDGE_CLAMSHELL_LAST_SHOWN: &str =
    "ash.wm_nudge.multitask_menu_nudge_last_shown";

pub const MULTITASK_MENU_NUDGE_TABLET_LAST_SHOWN: &str =
    "cros.wm_nudge.tablet_multitask_nudge_last_shown";

/// A time pref - when the SAML password was last set, according to the SAML IdP.
pub const SAML_PASSWORD_MODIFIED_TIME: &str = "saml.password_modified_time";

/// A time pref - when the SAML password did expire, or will expire, according to
/// the SAML IDP.
pub const SAML_PASSWORD_EXPIRATION_TIME: &str = "saml.password_expiration_time";

/// A string pref - the URL where the user can update their password, according
/// to the SAML IdP.
pub const SAML_PASSWORD_CHANGE_URL: &str = "saml.password_change_url";

/// A dictionary pref that stores custom accelerators that overrides the default
/// system-provided accelerators.
pub const SHORTCUT_CUSTOMIZATION_OVERRIDES: &str = "accelerator.overrides";

/// Boolean pref indicating whether the user has completed (or skipped) the
/// out-of-box experience (OOBE) sync consent screen. Before this pref is set
/// both OS and browser sync will be disabled. After this pref is set it's
/// possible to check sync state to see if the user enabled it.
pub const SYNC_OOBE_COMPLETED: &str = "sync.oobe_completed";

/// Boolean pref controlling whether the OS wallpaper is synced across the
/// user's ChromeOS devices.
pub const SYNC_OS_WALLPAPER: &str = "sync.os_wallpaper";

/// A string representing the last version of Chrome that System Web Apps were
/// updated for.
pub const SYSTEM_WEB_APP_LAST_UPDATE_VERSION: &str = "web_apps.system_web_app_last_update";

/// A string representing the last locale that System Web Apps were installed in.
/// This is used to refresh System Web Apps i18n when the locale is changed.
pub const SYSTEM_WEB_APP_LAST_INSTALLED_LOCALE: &str =
    "web_apps.system_web_app_last_installed_language";

/// An int representing the number of failures to install SWAs for a given
/// version & locale pair. After 3 failures, we'll abandon this version to avoid
/// bootlooping, and wait for a new version to come along.
pub const SYSTEM_WEB_APP_INSTALL_FAILURE_COUNT: &str = "web_apps.system_web_app_failure_count";

/// A string representing the latest Chrome version where an attempt was made
/// to install. In the case of success, this and LastUpdateVersion will be the
/// same. If there is an installation failure, they will diverge until a
/// successful installation is made.
pub const SYSTEM_WEB_APP_LAST_ATTEMPTED_VERSION: &str =
    "web_apps.system_web_app_last_attempted_update";

/// A string representing the most recent locale that was attempted to be
/// installed. In the case of success, this and LastUpdateVersion will be the
/// same. If there is an installation failure, they will diverge until a
/// successful installation is made.
pub const SYSTEM_WEB_APP_LAST_ATTEMPTED_LOCALE: &str =
    "web_apps.system_web_app_last_attempted_language";

/// Boolean pref indicating whether a user has enabled the display password
/// button on the login/lock screen.
pub const LOGIN_DISPLAY_PASSWORD_BUTTON_ENABLED: &str = "login_display_password_button_enabled";

/// A boolean user profile pref which indicates that the current Managed Guest
/// Session is lockable. Set by the chrome.login extension API and read by
/// `UserManager`.
pub const LOGIN_EXTENSION_API_CAN_LOCK_MANAGED_GUEST_SESSION: &str =
    "extensions_api.login.can_lock_managed_guest_session";

/// A string pref stored in local state. Set and read by extensions using the
/// chrome.login API.
pub const LOGIN_EXTENSION_API_DATA_FOR_NEXT_LOGIN_ATTEMPT: &str =
    "extensions_api.login.data_for_next_login_attempt";

/// A dictionary pref of the echo offer check flag. It sets offer info when
/// an offer is checked.
pub const ECHO_CHECKED_OFFERS: &str = "EchoCheckedOffers";

/// Boolean value indicating the user has hidden the launcher continue section
/// (usually because they want more visual space available for apps).
pub const LAUNCHER_CONTINUE_SECTION_HIDDEN: &str = "launcher.continue_section_hidden";

/// Boolean value that indicates that the user has given feedback for removing
/// items from the continue section.
pub const LAUNCHER_FEEDBACK_ON_CONTINUE_SECTION_SENT: &str =
    "ash.launcher.continue_section_removal_feedback_sent";

/// A time pref indicating the last time a request was made to update the
/// Continue section.
pub const LAUNCHER_LAST_CONTINUE_REQUEST_TIME: &str = "launcher.last_continue_request_time";

/// Boolean pref recording whether a search result has ever been launched from
/// the Chrome OS launcher.
pub const LAUNCHER_RESULT_EVER_LAUNCHED: &str = "launcher.result_ever_launched";

/// A dictionary pref that determines if each user-facing category result should
/// show in launcher.
pub const LAUNCHER_SEARCH_CATEGORY_CONTROL_STATUS: &str = "launcher.search_category_control_status";

/// A time pref indicating the last time a local file scan is logged in launcher
/// search.
pub const LAUNCHER_SEARCH_LAST_FILE_SCAN_LOG_TIME: &str = "launcher.search_last_file_scan_log_time";

/// Dictionary pref to store data on the distribution of provider relevance
/// scores for the launcher normalizer.
pub const LAUNCHER_SEARCH_NORMALIZER_PARAMETERS: &str = "launcher.search_normalizer_parameters";

/// Whether or not to use a long delay for Continue section requests.
pub const LAUNCHER_USE_LONG_CONTINUE_DELAY: &str = "launcher.use_long_continue_delay";

/// Boolean pref indicating whether system-wide trace collection using the
/// Perfetto system tracing service is allowed.
pub const DEVICE_SYSTEM_WIDE_TRACING_ENABLED: &str = "device_system_wide_tracing_enabled";

/// A boolean pref which determines whether the large cursor feature is enabled.
pub const ACCESSIBILITY_LARGE_CURSOR_ENABLED: &str = "settings.a11y.large_cursor_enabled";

/// An integer pref that specifies the size of large cursor for accessibility.
pub const ACCESSIBILITY_LARGE_CURSOR_DIP_SIZE: &str = "settings.a11y.large_cursor_dip_size";

/// A boolean pref which determines whether the shake cursor to locate feature
/// is enabled.
pub const ACCESSIBILITY_SHAKE_TO_LOCATE_ENABLED: &str = "settings.a11y.shake_to_locate_enabled";

/// A boolean pref which determines whether the bounce keys feature is enabled.
pub const ACCESSIBILITY_BOUNCE_KEYS_ENABLED: &str = "settings.a11y.bounce_keys_enabled";

/// An integer pref which specifies the delay in milliseconds before accepting
/// subsequent key presses for the bounce keys feature.
pub const ACCESSIBILITY_BOUNCE_KEYS_DELAY_MS: &str = "settings.a11y.bounce_keys_delay_ms";

/// A boolean pref which determines whether the slow keys feature is enabled.
pub const ACCESSIBILITY_SLOW_KEYS_ENABLED: &str = "settings.a11y.slow_keys_enabled";

/// An integer pref which specifies the delay in milliseconds before accepting
/// a held key press for the slow keys feature.
pub const ACCESSIBILITY_SLOW_KEYS_DELAY_MS: &str = "settings.a11y.slow_keys_delay_ms";

/// A boolean pref which determines whether the sticky keys feature is enabled.
pub const ACCESSIBILITY_STICKY_KEYS_ENABLED: &str = "settings.a11y.sticky_keys_enabled";

/// A boolean pref which determines whether spoken feedback is enabled.
pub const ACCESSIBILITY_SPOKEN_FEEDBACK_ENABLED: &str = "settings.accessibility";

/// A boolean pref which determines whether automatic reading for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_AUTO_READ: &str = "settings.a11y.chromevox.auto_read";

/// A boolean pref which determines whether announce download notifications for
/// ChromeVox is enabled.
pub const ACCESSIBILITY_CHROME_VOX_ANNOUNCE_DOWNLOAD_NOTIFICATIONS: &str =
    "settings.a11y.chromevox.announce_download_notifications";

/// A boolean pref which determines whether announce rich text attributes for
/// ChromeVox is enabled.
pub const ACCESSIBILITY_CHROME_VOX_ANNOUNCE_RICH_TEXT_ATTRIBUTES: &str =
    "settings.a11y.chromevox.announce_rich_text_attributes";

/// A string pref which holds the current audio strategy for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_AUDIO_STRATEGY: &str = "settings.a11y.chromevox.audio_strategy";

/// A boolean pref which determines whether braille side by side for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_SIDE_BY_SIDE: &str =
    "settings.a11y.chromevox.braille_side_by_side";

/// A string pref which holds the current braille table for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_TABLE: &str = "settings.a11y.chromevox.braille_table";

/// A string pref which holds the current 6-dot braille for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_TABLE6: &str = "settings.a11y.chromevox.braille_table_6";

/// A string pref which holds the current 8-dot braille for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_TABLE8: &str = "settings.a11y.chromevox.braille_table_8";

/// A string pref which holds the current braille table type for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_TABLE_TYPE: &str =
    "settings.a11y.chromevox.braille_table_type";

/// A boolean pref which determines whether braille word wrap for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_BRAILLE_WORD_WRAP: &str =
    "settings.a11y.chromevox.braille_word_wrap";

/// A string pref which holds the current capital strategy for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_CAPITAL_STRATEGY: &str =
    "settings.a11y.chromevox.capital_strategy";

/// A string pref which holds the current capital strategy backup for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_CAPITAL_STRATEGY_BACKUP: &str =
    "settings.a11y.chromevox.capital_strategy_backup";

/// A boolean pref which determines whether braille logging for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_ENABLE_BRAILLE_LOGGING: &str =
    "settings.a11y.chromevox.enable_braille_logging";

/// A boolean pref which determines whether earcon logging for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_ENABLE_EARCON_LOGGING: &str =
    "settings.a11y.chromevox.enable_earcon_logging";

/// A boolean pref which determines whether event stream logging for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_ENABLE_EVENT_STREAM_LOGGING: &str =
    "settings.a11y.chromevox.enable_event_stream_logging";

/// A boolean pref which determines whether speech logging for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_ENABLE_SPEECH_LOGGING: &str =
    "settings.a11y.chromevox.enable_speech_logging";

/// A dictionary pref that defines which event stream filters in ChromeVox are
/// enabled. (e.g. {clicked: true, focus: false, hover: true})
pub const ACCESSIBILITY_CHROME_VOX_EVENT_STREAM_FILTERS: &str =
    "settings.a11y.chromevox.event_stream_filters";

/// A boolean pref which determines whether language switching for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_LANGUAGE_SWITCHING: &str =
    "settings.a11y.chromevox.language_switching";

/// A boolean pref which determines whether menu braille commands for ChromeVox
/// are enabled.
pub const ACCESSIBILITY_CHROME_VOX_MENU_BRAILLE_COMMANDS: &str =
    "settings.a11y.chromevox.menu_braille_commands";

/// A string pref which holds the current number reading style for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_NUMBER_READING_STYLE: &str =
    "settings.a11y.chromevox.number_reading_style";

/// A string pref which holds the current preferred braille display address for
/// ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_PREFERRED_BRAILLE_DISPLAY_ADDRESS: &str =
    "settings.a11y.chromevox.preferred_braille_display_address";

/// An integer pref which holds the value for the current state of punctuation
/// echo for ChromeVox. (0 = None, 1 = Some, 2 = All)
pub const ACCESSIBILITY_CHROME_VOX_PUNCTUATION_ECHO: &str =
    "settings.a11y.chromevox.punctuation_echo";

/// A boolean pref which determines whether smart sticky mode for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_SMART_STICKY_MODE: &str =
    "settings.a11y.chromevox.smart_sticky_mode";

/// A boolean pref which determines whether speak text under mouse for ChromeVox
/// is enabled.
pub const ACCESSIBILITY_CHROME_VOX_SPEAK_TEXT_UNDER_MOUSE: &str =
    "settings.a11y.chromevox.speak_text_under_mouse";

/// A boolean pref which determines whether use pitch changes for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_USE_PITCH_CHANGES: &str =
    "settings.a11y.chromevox.use_pitch_changes";

/// A boolean pref which determines whether use verbose mode for ChromeVox is
/// enabled.
pub const ACCESSIBILITY_CHROME_VOX_USE_VERBOSE_MODE: &str =
    "settings.a11y.chromevox.use_verbose_mode";

/// An integer pref which holds the value for the number of virtual braille
/// columns for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_VIRTUAL_BRAILLE_COLUMNS: &str =
    "settings.a11y.chromevox.virtual_braille_columns";

/// An integer pref which holds the value for the number of virtual braille rows
/// for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_VIRTUAL_BRAILLE_ROWS: &str =
    "settings.a11y.chromevox.virtual_braille_rows";

/// A string pref which holds the current voice name for ChromeVox.
pub const ACCESSIBILITY_CHROME_VOX_VOICE_NAME: &str = "settings.a11y.chromevox.voice_name";

/// A boolean pref which determines whether the disable touchpad feature is
/// enabled.
/// NOTE: all instances of `trackpad` have been replaced with `touchpad`
/// but since the pref was originally `trackpad` we've left the pref
/// name as such.
pub const ACCESSIBILITY_DISABLE_TRACKPAD_ENABLED: &str = "settings.a11y.disable_trackpad_enabled";

/// An integer pref which determines the mode of the disabled internal
/// touhchpad. Values are from the ash::kDisableTouchpadMode enum.
/// NOTE: all instances of `trackpad` have been replaced with `touchpad`
/// but since the pref was originally `trackpad` we've left the pref
/// name as such.
pub const ACCESSIBILITY_DISABLE_TRACKPAD_MODE: &str = "settings.a11y.disable_trackpad_mode";

/// A boolean pref which determines whether high contrast is enabled.
pub const ACCESSIBILITY_HIGH_CONTRAST_ENABLED: &str = "settings.a11y.high_contrast_enabled";

/// A boolean pref which determines whether screen magnifier is enabled.
/// NOTE: We previously had prefs named settings.a11y.screen_magnifier_type and
/// settings.a11y.screen_magnifier_type2, but we only shipped one type (full).
/// See http://crbug.com/170850 for history.
pub const ACCESSIBILITY_SCREEN_MAGNIFIER_ENABLED: &str = "settings.a11y.screen_magnifier";

/// A boolean pref which determines whether focus following for screen magnifier
/// is enabled.
pub const ACCESSIBILITY_SCREEN_MAGNIFIER_FOCUS_FOLLOWING_ENABLED: &str =
    "settings.a11y.screen_magnifier_focus_following";

/// A boolean pref which determines whether the magnifiers should follow
/// ChromeVox focus changes.
pub const ACCESSIBILITY_MAGNIFIER_FOLLOWS_CHROME_VOX: &str =
    "settings.a11y.screen_magnifier_chromevox_focus_following";

/// A boolean pref which determines whether the magnifiers should follow
/// select to speak focus changes.
pub const ACCESSIBILITY_MAGNIFIER_FOLLOWS_STS: &str =
    "settings.a11y.screen_magnifier_select_to_speak_focus_following";

/// An integer pref which indicates the mouse following mode for screen
/// magnifier. This maps to AccessibilityController::MagnifierMouseFollowingMode.
pub const ACCESSIBILITY_SCREEN_MAGNIFIER_MOUSE_FOLLOWING_MODE: &str =
    "settings.a11y.screen_magnifier_mouse_following_mode";

/// A double pref which determines a zooming scale of the screen magnifier.
pub const ACCESSIBILITY_SCREEN_MAGNIFIER_SCALE: &str = "settings.a11y.screen_magnifier_scale";

/// A boolean pref which determines whether the virtual keyboard is enabled for
/// accessibility.  This feature is separate from displaying an onscreen keyboard
/// due to lack of a physical keyboard.
pub const ACCESSIBILITY_VIRTUAL_KEYBOARD_ENABLED: &str = "settings.a11y.virtual_keyboard";

/// A pref that identifies which kind of features are enabled for the Web Kiosk
/// session.
pub const ACCESSIBILITY_VIRTUAL_KEYBOARD_FEATURES: &str = "settings.a11y.virtual_keyboard_features";

/// A boolean pref which determines whether the mono audio output is enabled for
/// accessibility.
pub const ACCESSIBILITY_MONO_AUDIO_ENABLED: &str = "settings.a11y.mono_audio";

/// A boolean pref which determines if mouse keys are enabled.
pub const ACCESSIBILITY_MOUSE_KEYS_ENABLED: &str = "settings.a11y.mouse_keys.enabled";

/// A double pref which determines the acceleration of mouse keys as a scale
/// factor ranging from 0-1 (0%-100%) inclusive.
pub const ACCESSIBILITY_MOUSE_KEYS_ACCELERATION: &str = "settings.a11y.mouse_keys.acceleration";

/// A double pref which determines the max speed of mouse keys as a factor of the
/// minimum speed.
pub const ACCESSIBILITY_MOUSE_KEYS_MAX_SPEED: &str = "settings.a11y.mouse_keys.max_speed";

/// A boolean pref which determines if you use mouse keys with the primary keys
/// or the num pad.
pub const ACCESSIBILITY_MOUSE_KEYS_USE_PRIMARY_KEYS: &str =
    "settings.a11y.mouse_keys.use_primary_keys";

/// An integer pref which determines if mouse keys uses left or right hand keys.
/// Values are from the ash::MouseKeysDominantHand enum.
pub const ACCESSIBILITY_MOUSE_KEYS_DOMINANT_HAND: &str = "settings.a11y.mouse_keys.dominant_hand";

/// A boolean pref which determines whether autoclick is enabled.
pub const ACCESSIBILITY_AUTOCLICK_ENABLED: &str = "settings.a11y.autoclick";

/// A boolean pref which determines whether the accessibility shortcuts are
/// enabled or not.
pub const ACCESSIBILITY_SHORTCUTS_ENABLED: &str = "settings.a11y.shortcuts_enabled";

/// An integer pref which determines time in ms between when the mouse cursor
/// stops and when an autoclick event is triggered.
pub const ACCESSIBILITY_AUTOCLICK_DELAY_MS: &str = "settings.a11y.autoclick_delay_ms";

/// An integer pref which determines the event type for an autoclick event. This
/// maps to AccessibilityController::AutoclickEventType.
pub const ACCESSIBILITY_AUTOCLICK_EVENT_TYPE: &str = "settings.a11y.autoclick_event_type";

/// Whether Autoclick should immediately return to left click after performing
/// another event type action, or whether it should stay as the other event type.
pub const ACCESSIBILITY_AUTOCLICK_REVERT_TO_LEFT_CLICK: &str =
    "settings.a11y.autoclick_revert_to_left_click";

/// Whether Autoclick should stabilize the cursor movement before a click occurs
/// or not.
pub const ACCESSIBILITY_AUTOCLICK_STABILIZE_POSITION: &str =
    "settings.a11y.autoclick_stabilize_position";

/// The default threshold of mouse movement, measured in DIP, that will initiate
/// a new autoclick.
pub const ACCESSIBILITY_AUTOCLICK_MOVEMENT_THRESHOLD: &str =
    "settings.a11y.autoclick_movement_threshold";

/// The Autoclick menu position on the screen, an AutoclickMenuPosition.
pub const ACCESSIBILITY_AUTOCLICK_MENU_POSITION: &str = "settings.a11y.autoclick_menu_position";

/// Whether to enable color filtering settings.
pub const ACCESSIBILITY_COLOR_CORRECTION_ENABLED: &str = "settings.a11y.color_filtering.enabled";

/// Whether color filtering has been set up yet. It should be set up on first
/// use.
pub const ACCESSIBILITY_COLOR_CORRECTION_HAS_BEEN_SETUP: &str =
    "settings.a11y.color_filtering.setup";

/// The amount of a color vision correction filter to apply.
pub const ACCESSIBILITY_COLOR_VISION_CORRECTION_AMOUNT: &str =
    "settings.a11y.color_filtering.color_vision_correction_amount";

/// The type of color vision correction to apply.
pub const ACCESSIBILITY_COLOR_VISION_CORRECTION_TYPE: &str =
    "settings.a11y.color_filtering.color_vision_deficiency_type";

/// A boolean pref which determines whether caret highlighting is enabled.
pub const ACCESSIBILITY_CARET_HIGHLIGHT_ENABLED: &str = "settings.a11y.caret_highlight";

/// A TimeDelta pref which stores the user's preferred caret blink interval. If
/// 0, the caret will not blink.
pub const ACCESSIBILITY_CARET_BLINK_INTERVAL: &str = "settings.a11y.caret.blink_interval";

/// A boolean pref which determines whether cursor highlighting is enabled.
pub const ACCESSIBILITY_CURSOR_HIGHLIGHT_ENABLED: &str = "settings.a11y.cursor_highlight";

/// A boolean pref which determines whether custom cursor color is enabled.
pub const ACCESSIBILITY_CURSOR_COLOR_ENABLED: &str = "settings.a11y.cursor_color_enabled";

/// An integer pref which determines the custom cursor color.
pub const ACCESSIBILITY_CURSOR_COLOR: &str = "settings.a11y.cursor_color";

/// A boolean pref which determines whether flash screen for notifications is
/// enabled.
pub const ACCESSIBILITY_FLASH_NOTIFICATIONS_ENABLED: &str =
    "settings.a11y.flash_notifications_enabled";

/// An integer pref which determines the flash screen color.
pub const ACCESSIBILITY_FLASH_NOTIFICATIONS_COLOR: &str = "settings.a11y.flash_notifications_color";

/// A boolean pref which determines whether floating accessibility menu is
/// enabled.
pub const ACCESSIBILITY_FLOATING_MENU_ENABLED: &str = "settings.a11y.floating_menu";

/// Floating a11y menu position, a FloatingMenuPosition;
pub const ACCESSIBILITY_FLOATING_MENU_POSITION: &str = "settings.a11y.floating_menu_position";

/// A boolean pref which determines whether focus highlighting is enabled.
pub const ACCESSIBILITY_FOCUS_HIGHLIGHT_ENABLED: &str = "settings.a11y.focus_highlight";

/// A boolean pref which determines whether Select-to-speak is enabled.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_ENABLED: &str = "settings.a11y.select_to_speak";

/// A boolean pref which indicates whether the Select to Speak confirmation
/// dialog has ever been accepted.
pub const SELECT_TO_SPEAK_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.select_to_speak_accelerator_dialog_has_been_accepted";

/// A boolean pref which determines whether Switch Access is enabled.
pub const ACCESSIBILITY_SWITCH_ACCESS_ENABLED: &str = "settings.a11y.switch_access.enabled";

/// A dictionary pref keyed on a key code mapped to a list value of device types
/// for the "select" action.
pub const ACCESSIBILITY_SWITCH_ACCESS_SELECT_DEVICE_KEY_CODES: &str =
    "settings.a11y.switch_access.select.device_key_codes";

/// A dictionary pref keyed on a key code mapped to a list value of device types
/// for the "next" action.
pub const ACCESSIBILITY_SWITCH_ACCESS_NEXT_DEVICE_KEY_CODES: &str =
    "settings.a11y.switch_access.next.device_key_codes";

/// A dictionary pref keyed on a key code mapped to a list value of device types
/// for the "previous" action.
pub const ACCESSIBILITY_SWITCH_ACCESS_PREVIOUS_DEVICE_KEY_CODES: &str =
    "settings.a11y.switch_access.previous.device_key_codes";

/// A boolean pref which determines whether auto-scanning is enabled within
/// Switch Access.
pub const ACCESSIBILITY_SWITCH_ACCESS_AUTO_SCAN_ENABLED: &str =
    "settings.a11y.switch_access.auto_scan.enabled";

/// An integer pref which determines time delay in ms before automatically
/// scanning forward (when auto-scan is enabled).
pub const ACCESSIBILITY_SWITCH_ACCESS_AUTO_SCAN_SPEED_MS: &str =
    "settings.a11y.switch_access.auto_scan.speed_ms";

/// An integer pref which determines time delay in ms before automatically
/// scanning forward while navigating the keyboard (when auto-scan is
/// enabled).
pub const ACCESSIBILITY_SWITCH_ACCESS_AUTO_SCAN_KEYBOARD_SPEED_MS: &str =
    "settings.a11y.switch_access.auto_scan.keyboard.speed_ms";

/// An integer pref which determines speed in dips per second that the gliding
/// point scan cursor in switch access moves across the screen.
pub const ACCESSIBILITY_SWITCH_ACCESS_POINT_SCAN_SPEED_DIPS_PER_SECOND: &str =
    "settings.a11y.switch_access.point_scan.speed_dips_per_second";

/// A boolean pref which, if set, indicates that shelf navigation buttons (home,
/// back and overview button) should be shown in tablet mode. Note that shelf
/// buttons might be shown even if the pref value is false - for example, if
/// spoken feedback, autoclick or switch access are enabled.
pub const ACCESSIBILITY_TABLET_MODE_SHELF_NAVIGATION_BUTTONS_ENABLED: &str =
    "settings.a11y.tablet_mode_shelf_nav_buttons_enabled";

/// A boolean pref which determines whether dictation is enabled.
pub const ACCESSIBILITY_DICTATION_ENABLED: &str = "settings.a11y.dictation";

/// A string pref which determines the locale used for dictation speech
/// recognition. Should be BCP-47 format, e.g. "en-US" or "es-ES".
pub const ACCESSIBILITY_DICTATION_LOCALE: &str = "settings.a11y.dictation_locale";

/// A dictionary pref which keeps track of which locales the user has seen an
/// offline dictation upgrade nudge. A nudge will be shown once whenever a
/// new language becomes available offline in the background, without repeating
/// showing nudges where the language was already available. A locale code will
/// map to a value of true if the nudge has been shown, false if it needs to be
/// shown upon download completion, and will be absent from the map otherwise.
/// Locales match kAccessibilityDictationLocale and are in BCP-47 format.
pub const ACCESSIBILITY_DICTATION_LOCALE_OFFLINE_NUDGE: &str =
    "settings.a11y.dictation_locale_offline_nudge";

/// A boolean pref which determines whether the enhanced network voices feature
/// in Select-to-speak is allowed. This pref can only be set by policy.
pub const ACCESSIBILITY_ENHANCED_NETWORK_VOICES_IN_SELECT_TO_SPEAK_ALLOWED: &str =
    "settings.a11y.enhanced_network_voices_in_select_to_speak_allowed";

/// A boolean pref which determines whether Select-to-speak shades the background
/// contents that aren't being read.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_BACKGROUND_SHADING: &str =
    "settings.a11y.select_to_speak_background_shading";

/// A boolean pref which determines whether enhanced network TTS voices are
/// enabled for Select-to-speak.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_NETWORK_VOICES: &str =
    "settings.a11y.select_to_speak_enhanced_network_voices";

/// A string pref which determines the user's preferred enhanced voice for
/// Select-to-speak.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_VOICE_NAME: &str =
    "settings.a11y.select_to_speak_enhanced_voice_name";

/// A boolean pref which determines whether the initial popup authorizing
/// enhanced network voices for Select-to-speak has been shown to the user.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_ENHANCED_VOICES_DIALOG_SHOWN: &str =
    "settings.a11y.select_to_speak_enhanced_voices_dialog_shown";

/// A string pref which determines the user's word highlighting color preference
/// for Select-to-speak, stored as a hex color string. (e.g. "#ae003f")
pub const ACCESSIBILITY_SELECT_TO_SPEAK_HIGHLIGHT_COLOR: &str =
    "settings.a11y.select_to_speak_highlight_color";

/// A boolean pref which determines whether Select-to-speak shows navigation
/// controls that allow the user to navigate to next/previous sentences,
/// paragraphs, and more.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_NAVIGATION_CONTROLS: &str =
    "settings.a11y.select_to_speak_navigation_controls";

/// A string pref which determines the user's preferred voice for
/// Select-to-speak.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_VOICE_NAME: &str =
    "settings.a11y.select_to_speak_voice_name";

/// A boolean pref which determines whether Select-to-speak enables automatic
/// voice switching between different languages.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_VOICE_SWITCHING: &str =
    "settings.a11y.select_to_speak_voice_switching";

/// A boolean pref which determines whether Select-to-speak highlights each word
/// as it is read.
pub const ACCESSIBILITY_SELECT_TO_SPEAK_WORD_HIGHLIGHT: &str =
    "settings.a11y.select_to_speak_word_highlight";

/// A boolean pref which determines whether ReducedAnimations is enabled.
pub const ACCESSIBILITY_REDUCED_ANIMATIONS_ENABLED: &str =
    "settings.a11y.reduced_animations.enabled";

/// A boolean pref which determines whether the always show scrollbars feature is
/// enabled.
pub const ACCESSIBILITY_ALWAYS_SHOW_SCROLLBARS_ENABLED: &str =
    "settings.a11y.overlay_scrollbar.enabled";

/// A boolean pref which determines whether FaceGaze is enabled.
pub const ACCESSIBILITY_FACE_GAZE_ENABLED: &str = "settings.a11y.face_gaze.enabled";

/// An integer pref which scales the cursor speed when moving up.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_SPEED_UP: &str = "settings.a11y.face_gaze.cursor_speed_up";

/// An integer pref which scales the cursor speed when moving down.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_SPEED_DOWN: &str =
    "settings.a11y.face_gaze.cursor_speed_down";

/// An integer pref which scales the cursor speed when moving left.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_SPEED_LEFT: &str =
    "settings.a11y.face_gaze.cursor_speed_left";

/// An integer pref which scales the cursor speed when moving right.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_SPEED_RIGHT: &str =
    "settings.a11y.face_gaze.cursor_speed_right";

/// A boolean pref which determines whether FaceGaze should use cursor
/// acceleration, which makes the cursor move faster when the tracked point moves
/// quickly.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_USE_ACCELERATION: &str =
    "settings.a11y.face_gaze.cursor_use_acceleration";

/// A dictionary pref which maps facial gestures to key combinations defined by
/// the user. Facial gestures are strings like 'browDownLeft', and key
/// combinations are stringified JSON objects that define the key combination.
pub const ACCESSIBILITY_FACE_GAZE_GESTURES_TO_KEY_COMBOS: &str =
    "settings.a11y.face_gaze.gestures_to_key_combos";

/// A dictionary pref which maps facial gestures to action macros. Facial
/// gestures are strings like 'browDownLeft', and actions are enums from
/// macro_names.
pub const ACCESSIBILITY_FACE_GAZE_GESTURES_TO_MACROS: &str =
    "settings.a11y.face_gaze.gestures_to_macros";

/// A dictionary pref which maps facial gestures to confidence thresholds. Facial
/// gestures are strings like 'browDownLeft', and confidence thresholds are
/// integers between 0 and 100 representing percentages.
pub const ACCESSIBILITY_FACE_GAZE_GESTURES_TO_CONFIDENCE: &str =
    "settings.a11y.face_gaze.gestures_to_confidence";

/// A boolean pref which controls whether FaceGaze controls the cursor position.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_CONTROL_ENABLED: &str =
    "settings.a11y.face_gaze.cursor_control_enabled";

/// A boolean pref which controls whether FaceGaze can execute actions.
pub const ACCESSIBILITY_FACE_GAZE_ACTIONS_ENABLED: &str = "settings.a11y.face_gaze.actions_enabled";

/// A boolean pref which controls whether users can adjust the cursor speed
/// separately or whether speeds in all directions should be adjusted together.
pub const ACCESSIBILITY_FACE_GAZE_ADJUST_SPEED_SEPARATELY: &str =
    "settings.a11y.face_gaze.adjust_speed_separately";

/// A boolean pref which indicates whether the FaceGaze confirmation dialog has
/// ever been accepted.
pub const ACCESSIBILITY_FACE_GAZE_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.face_gaze.accelerator_dialog_has_been_accepted";

/// A boolean pref which indicates whether the FaceGaze DLC success notification
/// has ever been shown.
pub const FACE_GAZE_DLC_SUCCESS_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.face_gaze.dlc_success_notification_has_been_shown";

/// A boolean pref which indicates whether the FaceGaze DLC failure notification
/// has ever been shown.
pub const FACE_GAZE_DLC_FAILURE_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.face_gaze.dlc_failure_notification_has_been_shown";

/// An integer pref which determines the FaceGaze cursor controller movement
/// threshold.
pub const ACCESSIBILITY_FACE_GAZE_VELOCITY_THRESHOLD: &str =
    "settings.a11y.face_gaze.velocity_threshold";

/// A boolean pref which indicates whether or not FaceGaze should perform a
/// precision click.
pub const ACCESSIBILITY_FACE_GAZE_PRECISION_CLICK: &str = "settings.a11y.face_gaze.precision_click";

/// An integer pref which indicates the percentage that the FaceGaze mouse speed
/// should be dampened by during a precision click.
pub const ACCESSIBILITY_FACE_GAZE_PRECISION_CLICK_SPEED_FACTOR: &str =
    "settings.a11y.face_gaze.precision_click_speed_factor";

/// A boolean pref which indicates when a request has been made to change the
/// FaceGaze enabled state. This pref acts a sentinel for the requested state.
/// The feature uses this pref to determine whether FaceGaze should be 1) enabled
/// 2) disabled, or 3) a dialog needs to be shown to confirm whether the user
/// wants to disable the feature. Using a separate sentinel pref to store the
/// requested state here ensures the kAccessibilityFaceGazeEnabled pref always
/// accurately reflects the feature state, specifically in the case where the
/// sentinel pref is set to false and the behavior pref must remain true until
/// the confirmation dialog is accepted or cancelled. This is to ensure the user
/// can interact with the dialog with FaceGaze as expected. In all other
/// scenarios, the behavior pref and sentinel pref are kept in sync.
pub const ACCESSIBILITY_FACE_GAZE_ENABLED_SENTINEL: &str =
    "settings.a11y.face_gaze.enabled_sentinel";

/// A boolean pref which indicates whether the confirmation dialog should be
/// shown when kAccessibilityFaceGazeEnabledSentinel is set to false.
pub const ACCESSIBILITY_FACE_GAZE_ENABLED_SENTINEL_SHOW_DIALOG: &str =
    "settings.a11y.face_gaze.enabled_sentinel_show_dialog";

/// A boolean pref which indicates the requested enabled state for FaceGaze
/// cursor control. This pref acts as a sentinel for the requested cursor control
/// state. The feature uses this pref to determine whether cursor control should
/// be 1) enabled or 2) a dialog needs to be shown to confirm whether the user
/// wants to disable the feature. Using a separate sentinel pref to store the
/// requested state here ensures the kAccessibilityFaceGazeCursorControlEnabled
/// pref always accurately reflects the feature state, specifically in the case
/// where the sentinel pref is set to false and the behavior pref must remain
/// true until the confirmation dialog is accepted or cancelled. This is to
/// ensure the user can interact with the dialog with FaceGaze as expected. In
/// all other scenarios, the behavior pref and sentinel pref are kept in sync.
pub const ACCESSIBILITY_FACE_GAZE_CURSOR_CONTROL_ENABLED_SENTINEL: &str =
    "settings.a11y.face_gaze.cursor_control_enabled_sentinel";

/// A boolean pref which indicates the requested enabled state for FaceGaze
/// actions. This pref acts as a sentinel for the requested actions
/// state. The feature uses this pref to determine whether actions should
/// be 1) enabled or 2) a dialog needs to be shown to confirm whether the user
/// wants to disable the feature. Using a separate sentinel pref to store the
/// requested state here ensures the kAccessibilityFaceGazeActionsEnabled pref
/// always accurately reflects the feature state, specifically in the case where
/// the sentinel pref is set to false and the behavior pref must remain true
/// until the confirmation dialog is accepted or cancelled. This is to ensure the
/// user can interact with the dialog with FaceGaze as expected. In all other
/// scenarios, the behavior pref and sentinel pref are kept in sync.
pub const ACCESSIBILITY_FACE_GAZE_ACTIONS_ENABLED_SENTINEL: &str =
    "settings.a11y.face_gaze.actions_enabled_sentinel";

/// A boolean pref which determines whether Hover Text is enabled.
pub const ACCESSIBILITY_HOVER_TEXT_ENABLED: &str = "settings.a11y.hover_text.enabled";

/// A boolean pref which determines whether Hover Text follows keyboard focus
/// (Tab / arrow key navigation) in addition to pointer and touch hover.
pub const ACCESSIBILITY_HOVER_TEXT_FOLLOW_KEYBOARD_FOCUS: &str =
    "settings.a11y.hover_text.follow_keyboard_focus";

/// A double pref which determines the text magnification scale factor for the
/// Hover Text bubble.
pub const ACCESSIBILITY_HOVER_TEXT_FONT_SCALE: &str = "settings.a11y.hover_text.scale";

/// An integer pref which determines the font style for the Hover Text bubble.
/// Maps to ash::HoverTextFontStyle.
pub const ACCESSIBILITY_HOVER_TEXT_FONT_STYLE: &str = "settings.a11y.hover_text.font_style";

/// A boolean pref which determines whether a highlight focus ring is drawn
/// around the hovered element when Hover Text is active.
pub const ACCESSIBILITY_HOVER_TEXT_FOCUS_RING_ENABLED: &str =
    "settings.a11y.hover_text.highlight_enabled";

/// A boolean pref which determines whether Hover Text speaks hovered text aloud
/// using ChromeOS Text-to-Speech (TTS).
pub const ACCESSIBILITY_HOVER_TEXT_TTS_ENABLED: &str = "settings.a11y.hover_text.tts_enabled";

/// A boolean pref which determines whether the accessibility menu shows
/// regardless of the state of a11y features.
pub const SHOULD_ALWAYS_SHOW_ACCESSIBILITY_MENU: &str = "settings.a11y.enable_menu";

/// A boolean pref which determines whether alt-tab should show only windows in
/// the current desk or all windows.
pub const ALT_TAB_PER_DESK: &str = "ash.alttab.per_desk";

/// A dictionary storing the number of times and most recent time all contextual
/// tooltips have been shown.
pub const CONTEXTUAL_TOOLTIPS: &str = "settings.contextual_tooltip.shown_info";

/// A list containing the stored virtual desks names in the same order of the
/// desks in the overview desks bar. This list will be used to restore the desks,
/// their order, and their names for the primary user on first signin. If a desk
/// hasn't been renamed by the user (i.e. it uses one of the default
/// automatically-assigned desk names such as "Desk 1", "Desk 2", ... etc.), its
/// name will appear in this list as an empty string. The desk names are stored
/// as UTF8 strings.
pub const DESKS_NAMES_LIST: &str = "ash.desks.desks_names_list";

/// A list containing the stored virtual desks guids in the same order of the
/// desks in the overview desks bar. This list will be used to restore desk guids
/// for the primary user on first sign-in. The guids are stored as lowercase
/// strings.
pub const DESKS_GUIDS_LIST: &str = "ash.desks.desks_guids_list";

/// This list stores the metrics of virtual desks. Like |kDesksNamesList|, this
/// list stores entries in the same order of the desks in the overview desks bar.
/// Values are stored as dictionaries.
pub const DESKS_METRICS_LIST: &str = "ash.desks.desks_metrics_list";

/// A dict pref storing the metrics related to the weekly active desks of a user.
pub const DESKS_WEEKLY_ACTIVE_DESKS_METRICS: &str = "ash.desks.weekly_active_desks";

/// An integer index of a user's active desk.
pub const DESKS_ACTIVE_DESK: &str = "ash.desks.active_desk";

/// A boolean pref storing the enabled status of the Docked Magnifier feature.
pub const DOCKED_MAGNIFIER_ENABLED: &str = "ash.docked_magnifier.enabled";

/// A double pref storing the scale value of the Docked Magnifier feature by
/// which the screen is magnified.
pub const DOCKED_MAGNIFIER_SCALE: &str = "ash.docked_magnifier.scale";

/// A double pref storing the screen height divisor value of the Docked Magnifier
/// feature defining what proportion of the screen the docked magnifier viewport
/// occupies.
pub const DOCKED_MAGNIFIER_SCREEN_HEIGHT_DIVISOR: &str =
    "ash.docked_magnifier.screen_height_divisor";

/// A boolean pref which indicates whether the docked magnifier confirmation
/// dialog has ever been shown.
pub const DOCKED_MAGNIFIER_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.docked_magnifier_accelerator_dialog_has_been_accepted";

/// A boolean pref which indicates whether the high contrast magnifier
/// confirmation dialog has ever been shown.
pub const HIGH_CONTRAST_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.high_contrast_accelerator_dialog_has_been_accepted";

/// A boolean pref which indicates whether the screen magnifier confirmation
/// dialog has ever been shown.
pub const SCREEN_MAGNIFIER_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.screen_magnifier_accelerator_dialog_has_been_accepted";

/// A boolean pref which indicates whether the dictation confirmation dialog has
/// ever been shown.
pub const DICTATION_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED: &str =
    "settings.a11y.dictation_accelerator_dialog_has_been_accepted";

/// A boolean pref which indicates whether the Dictation DLC success notification
/// has ever been shown.
pub const DICTATION_DLC_SUCCESS_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.dictation_dlc_success_notification_has_been_shown";

/// A boolean pref which indicates whether the Dictation DLC only Pumpkin
/// downloaded notification has ever been shown.
pub const DICTATION_DLC_ONLY_PUMPKIN_DOWNLOADED_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.dictation_dlc_only_pumpkin_downloaded_notification_has_been_shown";

/// A boolean pref which indicates whether the Dictation DLC only SODA
/// downloaded notification has ever been shown.
pub const DICTATION_DLC_ONLY_SODA_DOWNLOADED_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.dictation_dlc_only_soda_downloaded_notification_has_been_shown";

/// A boolean pref which indicates whether the Dictation No DLCs downloaded
/// notification has ever been shown.
pub const DICTATION_NO_DLCS_DOWNLOADED_NOTIFICATION_HAS_BEEN_SHOWN: &str =
    "settings.a11y.dictation_dlc_no_dlcs_downloaded_notification_has_been_shown";

/// A boolean pref which indicates whether the display rotation confirmation
/// dialog has ever been shown.
/// Renamed 10/2019 to force reset the pref to false.
pub const DISPLAY_ROTATION_ACCELERATOR_DIALOG_HAS_BEEN_ACCEPTED2: &str =
    "settings.a11y.display_rotation_accelerator_dialog_has_been_accepted2";

/// A dictionary pref that stores the mixed mirror mode parameters.
pub const DISPLAY_MIXED_MIRROR_MODE_PARAMS: &str = "settings.display.mixed_mirror_mode_param";

/// Power state of the current displays from the last run.
pub const DISPLAY_POWER_STATE: &str = "settings.display.power_state";

/// A dictionary pref that stores per display preferences.
pub const DISPLAY_PROPERTIES: &str = "settings.display.properties";

/// Boolean controlling whether privacy screen is enabled.
pub const DISPLAY_PRIVACY_SCREEN_ENABLED: &str = "settings.display.privacy_screen_enabled";

/// A dictionary pref that specifies the state of the rotation lock, and the
/// display orientation, for the internal display.
pub const DISPLAY_ROTATION_LOCK: &str = "settings.display.rotation_lock";

/// A dictionary pref that stores the touch associations for the device.
pub const DISPLAY_TOUCH_ASSOCIATIONS: &str = "settings.display.touch_associations";

/// A dictionary pref that stores the port mapping for touch devices.
pub const DISPLAY_TOUCH_PORT_ASSOCIATIONS: &str = "settings.display.port_associations";

/// A list pref that stores the mirror info for each external display.
pub const EXTERNAL_DISPLAY_MIRROR_INFO: &str = "settings.display.external_display_mirror_info";

/// A dictionary pref that specifies per-display layout/offset information.
/// Its key is the ID of the display and its value is a dictionary for the
/// layout/offset information.
pub const SECONDARY_DISPLAYS: &str = "settings.display.secondary_displays";

/// A boolean pref which determines whether the display configuration set by
/// managed guest session should be stored in local state.
pub const ALLOW_MGS_TO_STORE_DISPLAY_PROPERTIES: &str = "settings.display.allow_mgs_to_store";

/// A boolean pref. If set to true, the Unified Desktop feature is made
/// available and turned on by default, which allows applications to span
/// multiple screens. Users may turn the feature off and on in the settings
/// while this is set to true.
pub const UNIFIED_DESKTOP_ENABLED_BY_DEFAULT: &str =
    "settings.display.unified_desktop_enabled_by_default";

/// A boolean pref. If set to true, the Exclude Display in Mirror Mode feature
/// is made available to the user, which allows a display to be excluded in
/// mirror mode. Users may turn the feature off and on in the settings while
/// this is set to true.
pub const ALLOW_EXCLUDE_DISPLAY_IN_MIRROR_MODE: &str =
    "settings.display.allow_exclude_display_in_mirror_mode";

/// A list of all displays used by the user and reported to popularity metrics.
pub const DISPLAY_POPULARITY_USER_REPORTED_DISPLAYS: &str =
    "display_popularity.user_reported_displays";

/// A list of all displays used by the user and reported to popularity metrics.
pub const DISPLAY_POPULARITY_REV_NUMBER: &str = "display_popularity.revision_number";

/// A double pref which stores the current screen brightness of the internal
/// display.
pub const INTERNAL_DISPLAY_SCREEN_BRIGHTNESS_PERCENT: &str =
    "settings.display.internal_screen_brightness_percent";

/// A boolean pref which stores whether the ambient light sensor is enabled for
/// the internal display.
pub const DISPLAY_AMBIENT_LIGHT_SENSOR_ENABLED: &str =
    "settings.display.ambient_light_sensor_enabled";

/// A boolean pref which stores whether the ambient light sensor is enabled for
/// the internal display. This is a synced profile pref that stores the most
/// recent value for a given user.
pub const DISPLAY_AMBIENT_LIGHT_SENSOR_LAST_ENABLED: &str =
    "settings.display.ambient_light_sensor_last_enabled";

/// An integer pref which stores the reason that the ambient light sensor was
/// disabled. This pref can be used if we need to systematically re-enable the
/// ambient light sensor for a subset of users (e.g. those who didn't manually
/// disable the sensor from the Settings app).
/// Values are from `power_manager::AmbientLightSensorChange_Cause`.
pub const AMBIENT_LIGHT_SENSOR_DISABLED_REASON: &str =
    "settings.display.ambient_light_sensor_disabled_reason";

/// A double pref which stores the current keyboard brightness.
pub const KEYBOARD_BRIGHTNESS_PERCENT: &str = "settings.keyboard.brightness_percent";

/// A boolean pref which stores whether the keyboard ambient light sensor is
/// enabled.
pub const KEYBOARD_AMBIENT_LIGHT_SENSOR_ENABLED: &str =
    "settings.keyboard.ambient_light_sensor_enabled";

/// A boolean pref which stores whether the keyboard ambient light sensor is
/// enabled. This is a synced profile pref that stores the most recent value for
/// a given user.
pub const KEYBOARD_AMBIENT_LIGHT_SENSOR_LAST_ENABLED: &str =
    "settings.keyboard.ambient_light_sensor_last_enabled";

/// An integer pref which stores the reason that the keyboard ambient light
/// sensor was disabled. This pref can be used if we need to systematically
/// re-enable the keyboard ambient light sensor for a subset of users (e.g. those
/// who didn't manually disable the sensor from the Settings app). Values are
/// from `power_manager::AmbientLightSensorChange_Cause`.
pub const KEYBOARD_AMBIENT_LIGHT_SENSOR_DISABLED_REASON: &str =
    "settings.keyboard.ambient_light_sensor_disabled_reason";

pub const FULLSCREEN_ALERT_ENABLED: &str = "ash.fullscreen_alert_enabled";

/// A boolean pref which stores whether a stylus has been seen before.
pub const HAS_SEEN_STYLUS: &str = "ash.has_seen_stylus";

/// A boolean pref which stores whether a the palette warm welcome bubble
/// (displayed when a user first uses a stylus) has been shown before.
pub const SHOWN_PALETTE_WELCOME_BUBBLE: &str = "ash.shown_palette_welcome_bubble";

/// A boolean pref that specifies if the stylus tools should be enabled/disabled.
pub const ENABLE_STYLUS_TOOLS: &str = "settings.enable_stylus_tools";

/// A boolean pref that specifies if the ash palette should be launched after an
/// eject input event has been received.
pub const LAUNCH_PALETTE_ON_EJECT_EVENT: &str = "settings.launch_palette_on_eject_event";

/// Boolean pref indicating whether the PCI tunneling is allowed for external
/// Thunderbolt/USB4 peripherals. This pref is only used if the policy
/// "DevicePciPeripheralDataAccessEnabled" is set to "unset".
pub const LOCAL_STATE_DEVICE_PERIPHERAL_DATA_ACCESS_ENABLED: &str =
    "settings.local_state_device_pci_data_access_enabled";

/// The timestamps (in milliseconds since UNIX Epoch, aka JavaTime) of the user
/// pressed the shutdown button from shelf.
pub const LOGIN_SHUTDOWN_TIMESTAMP_PREF_NAME: &str = "ash.shelf.login_shutdown_timestamp";

/// The number of times we have shown the informed restore education nudge.
pub const INFORMED_RESTORE_NUDGE_SHOWN_COUNT: &str = "ash.wm.informed_restore_nudge_shown_count";

/// The last time we showed the informed restore education nudge.
pub const INFORMED_RESTORE_NUDGE_LAST_SHOWN: &str = "ash.wm.informed_restore_nudge_last_shown";

/// A `TimeDelta` pref indicates the length of time for taking the informed
/// restore screenshot on shutdown. Pine is the old name for informed restore.
pub const INFORMED_RESTORE_SCREENSHOT_TAKEN_DURATION: &str = "ash.pine.screenshot_taken_duration";

/// A `TimeDelta` pref indicates the length of time for encoding and writing the
/// informed restore screenshot to the disk. Pine is the old name for informed
/// restore.
pub const INFORMED_RESTORE_SCREENSHOT_ENCODE_AND_SAVE_DURATION: &str =
    "ash.pine.sreenshot_encode_and_save_duration";

/// A boolean pref indicating whether the informed restore onboarding dialog
/// should be shown. Pine is the old name for informed restore.
pub const SHOW_INFORMED_RESTORE_ONBOARDING: &str =
    "ash.pine.should_show_informed_restore_onboarding";

/// A string pref that stores the last software version. Used to notify users if
/// there has been an update.
pub const INFORMED_RESTORE_LAST_VERSION: &str = "ash.wm.informed_restore_last_version";

/// A boolean pref that specifies if the cellular setup notification can be
/// shown or not. This notification should be shown post-OOBE if the user has a
/// cellular-capable device but no available cellular networks. It should only be
/// shown at most once per user.
pub const CAN_CELLULAR_SETUP_NOTIFICATION_BE_SHOWN: &str =
    "ash.cellular_setup.can_setup_notification_be_shown";

/// Boolean pref indicating whether the privacy warning of the managed-guest
/// session on both; the login screen and inside the auto-launched session,
/// should be displayed or not.
pub const MANAGED_GUEST_SESSION_PRIVACY_WARNINGS_ENABLED: &str =
    "managed_session.privacy_warning_enabled";

/// Boolean pref indicating whether the user has enabled detection of snooping
/// over their shoulder, and hiding of notifications when a snooper is detected.
pub const SNOOPING_PROTECTION_ENABLED: &str = "ash.privacy.snooping_protection_enabled";

pub const SNOOPING_PROTECTION_NOTIFICATION_SUPPRESSION_ENABLED: &str =
    "ash.privacy.snooping_protection_notification_suppression_enabled";

/// A string pref storing the type of lock screen notification mode.
/// "show" -> show notifications on the lock screen
/// "hide" -> hide notifications at all on the lock screen (default)
/// "hideSensitive" -> hide sensitive content on the lock screen
/// (other values are treated as "hide")
pub const MESSAGE_CENTER_LOCK_SCREEN_MODE: &str = "ash.message_center.lock_screen_mode";

/// Value of each options of the lock screen notification settings. They are
/// used the pref of ash::prefs::kMessageCenterLockScreenMode.
pub const MESSAGE_CENTER_LOCK_SCREEN_MODE_HIDE: &str = "hide";

/// A boolean pref storing the enabled status of the ambient color feature.
pub const AMBIENT_COLOR_ENABLED: &str = "ash.ambient_color.enabled";

/// A boolean pref that indicates whether dark mode is enabled.
pub const DARK_MODE_ENABLED: &str = "ash.dark_mode.enabled";

/// An integer pref that indicates the color scheme used to calculate the dynamic
/// color palette.
pub const DYNAMIC_COLOR_COLOR_SCHEME: &str = "ash.dynamic_color.color_scheme";

/// A uint64 pref that indicates the seed color used to calculate the dynamic
/// color palette. It is an ARGB 32-bit unsigned integer stored as a uint64.
pub const DYNAMIC_COLOR_SEED_COLOR: &str = "ash.dynamic_color.seed_color";

/// A boolean pref that indicates whether to use the k means color calculation
/// for the seed color. This pref cannot be set by users -- it will be used to
/// slowly migrate existing users to new dynamic colors.
pub const DYNAMIC_COLOR_USE_K_MEANS: &str = "ash.dynamic_color.use_k_means";

/// An integer pref storing the type of automatic scheduling of turning on and
/// off the dark mode feature similar to `kNightLightScheduleType`, but
/// custom scheduling (2) is the same as sunset to sunrise scheduling (1)
/// because dark mode does not support custom scheduling.
pub const DARK_MODE_SCHEDULE_TYPE: &str = "ash.dark_mode.schedule_type";

/// A boolean pref storing the enabled status of the NightLight feature.
pub const NIGHT_LIGHT_ENABLED: &str = "ash.night_light.enabled";

/// A double pref storing the screen color temperature set by the NightLight
/// feature. The expected values are in the range of 0.0 (least warm) and 1.0
/// (most warm).
pub const NIGHT_LIGHT_TEMPERATURE: &str = "ash.night_light.color_temperature";

/// An integer pref storing the type of automatic scheduling of turning on and
/// off the NightLight feature. Valid values are:
/// 0 -> NightLight is never turned on or off automatically.
/// 1 -> NightLight is turned on and off at the sunset and sunrise times
/// respectively.
/// 2 -> NightLight schedule times are explicitly set by the user.
///
/// See ash::ScheduleType.
pub const NIGHT_LIGHT_SCHEDULE_TYPE: &str = "ash.night_light.schedule_type";

/// Integer prefs storing the start and end times of the automatic schedule at
/// which NightLight turns on and off respectively when the schedule type is set
/// to a custom schedule. The times are represented as the number of minutes from
/// 00:00 (12:00 AM) regardless of the date or the timezone.
/// See ash::TimeOfDayTime.
pub const NIGHT_LIGHT_CUSTOM_START_TIME: &str = "ash.night_light.custom_start_time";

pub const NIGHT_LIGHT_CUSTOM_END_TIME: &str = "ash.night_light.custom_end_time";

/// A boolean pref storing whether the AutoNightLight notification has ever been
/// dismissed by the user, which we use to stop showing it again.
pub const AUTO_NIGHT_LIGHT_NOTIFICATION_DISMISSED: &str =
    "ash.auto_night_light.notification_dismissed";

/// Whether the Chrome OS lock screen is allowed.
pub const ALLOW_SCREEN_LOCK: &str = "allow_screen_lock";

/// A boolean pref that turns on automatic screen locking.
pub const ENABLE_AUTO_SCREEN_LOCK: &str = "settings.enable_screen_lock";

/// Screen brightness percent values to be used when running on AC power.
/// Specified by the policy.
pub const POWER_AC_SCREEN_BRIGHTNESS_PERCENT: &str = "power.ac_screen_brightness_percent";

/// Inactivity time in milliseconds while the system is on AC power before
/// the screen should be dimmed, turned off, or locked, before an
/// IdleActionImminent D-Bus signal should be sent, or before
/// kPowerAcIdleAction should be performed.  0 disables the delay (N/A for
/// kPowerAcIdleDelayMs).
pub const POWER_AC_SCREEN_DIM_DELAY_MS: &str = "power.ac_screen_dim_delay_ms";

pub const POWER_AC_SCREEN_OFF_DELAY_MS: &str = "power.ac_screen_off_delay_ms";

pub const POWER_AC_SCREEN_LOCK_DELAY_MS: &str = "power.ac_screen_lock_delay_ms";

pub const POWER_AC_IDLE_WARNING_DELAY_MS: &str = "power.ac_idle_warning_delay_ms";

/// Boolean pref of whether adaptive charging (i.e. holding battery at a sub-100%
/// charge until necessary to extend battery life) is enabled.
pub const POWER_ADAPTIVE_CHARGING_ENABLED: &str = "power.adaptive_charging_enabled";

/// Boolean pref of whether charge limit (i.e. holding battery at 80% charge to
/// extend battery life) is enabled.
pub const POWER_CHARGE_LIMIT_ENABLED: &str = "power.charge_limit_enabled";

/// Boolean pref of whether adaptive charging educational nudge is shown to the
/// user.
pub const POWER_ADAPTIVE_CHARGING_NUDGE_SHOWN: &str = "power.adaptive_charging_nudge_shown";

/// Enum (integer) pref which records the user's selected charging strategy
/// (adaptive charging vs. battery charge limit).
pub const POWER_OPTIMIZED_CHARGING_STRATEGY: &str = "power.optimized_charging_strategy";

/// Boolean pref for if ChromeOS battery saver is active.
pub const POWER_BATTERY_SAVER: &str = "power.cros_battery_saver_active";

/// Pref recording the charge percent while battery saver is enabled, used to
/// detect charging during sleep or when shut down.
pub const POWER_BATTERY_SAVER_PERCENT: &str = "power.cros_battery_saver_percent";

/// Screen brightness percent values to be used when running on battery power.
/// Specified by the policy.
pub const POWER_BATTERY_SCREEN_BRIGHTNESS_PERCENT: &str = "power.battery_screen_brightness_percent";

/// Similar delays while the system is on battery power.
pub const POWER_BATTERY_SCREEN_DIM_DELAY_MS: &str = "power.battery_screen_dim_delay_ms";

pub const POWER_BATTERY_SCREEN_OFF_DELAY_MS: &str = "power.battery_screen_off_delay_ms";

pub const POWER_BATTERY_SCREEN_LOCK_DELAY_MS: &str = "power.battery_screen_lock_delay_ms";

pub const POWER_BATTERY_IDLE_WARNING_DELAY_MS: &str = "power.battery_idle_warning_delay_ms";

pub const POWER_BATTERY_IDLE_DELAY_MS: &str = "power.battery_idle_delay_ms";

pub const POWER_AC_IDLE_DELAY_MS: &str = "power.ac_idle_delay_ms";

/// Inactivity delays used to dim the screen or turn it off while the screen is
/// locked.
pub const POWER_LOCK_SCREEN_DIM_DELAY_MS: &str = "power.lock_screen_dim_delay_ms";

pub const POWER_LOCK_SCREEN_OFF_DELAY_MS: &str = "power.lock_screen_off_delay_ms";

/// Action that should be performed when the idle delay is reached while the
/// system is on AC power or battery power.
/// Values are from the chromeos::PowerPolicyController::Action enum.
pub const POWER_AC_IDLE_ACTION: &str = "power.ac_idle_action";

pub const POWER_BATTERY_IDLE_ACTION: &str = "power.battery_idle_action";

/// Action that should be performed when the lid is closed.
/// Values are from the chromeos::PowerPolicyController::Action enum.
pub const POWER_LID_CLOSED_ACTION: &str = "power.lid_closed_action";

/// Should audio and video activity be used to disable the above delays?
pub const POWER_USE_AUDIO_ACTIVITY: &str = "power.use_audio_activity";

pub const POWER_USE_VIDEO_ACTIVITY: &str = "power.use_video_activity";

/// Should extensions, ARC apps, and other code within Chrome be able to override
/// system power management (preventing automatic actions like sleeping, locking,
/// or screen dimming)?
pub const POWER_ALLOW_WAKE_LOCKS: &str = "power.allow_wake_locks";

/// Should extensions, ARC apps, and other code within Chrome be able to override
/// display-related power management? (Disallowing wake locks in general takes
/// precedence over this.)
pub const POWER_ALLOW_SCREEN_WAKE_LOCKS: &str = "power.allow_screen_wake_locks";

/// Amount by which the screen-dim delay should be scaled while the system
/// is in presentation mode. Values are limited to a minimum of 1.0.
pub const POWER_PRESENTATION_SCREEN_DIM_DELAY_FACTOR: &str =
    "power.presentation_screen_dim_delay_factor";

/// Amount by which the screen-dim delay should be scaled when user activity is
/// observed while the screen is dimmed or soon after the screen has been turned
/// off.  Values are limited to a minimum of 1.0.
pub const POWER_USER_ACTIVITY_SCREEN_DIM_DELAY_FACTOR: &str =
    "power.user_activity_screen_dim_delay_factor";

/// Whether the power management delays should start running only after the first
/// user activity has been observed in a session.
pub const POWER_WAIT_FOR_INITIAL_USER_ACTIVITY: &str = "power.wait_for_initial_user_activity";

/// Boolean controlling whether the panel backlight should be forced to a
/// nonzero level when user activity is observed.
pub const POWER_FORCE_NONZERO_BRIGHTNESS_FOR_USER_ACTIVITY: &str =
    "power.force_nonzero_brightness_for_user_activity";

/// Boolean controlling whether a shorter suspend delay should be used after the
/// user forces the display off by pressing the power button. Provided to allow
/// policy to control this behavior.
pub const POWER_FAST_SUSPEND_WHEN_BACKLIGHTS_FORCED_OFF: &str =
    "power.fast_suspend_when_backlights_forced_off";

/// Boolean controlling whether smart dim model is enabled.
pub const POWER_SMART_DIM_ENABLED: &str = "power.smart_dim_enabled";

/// Boolean controlling whether ALS logging is enabled.
pub const POWER_ALS_LOGGING_ENABLED: &str = "power.als_logging_enabled";

/// Boolean controlling whether quick dim is enabled.
pub const POWER_QUICK_DIM_ENABLED: &str = "power.quick_dim_enabled";

/// Quick lock delay is used inside powerd to control the delay time for a screen
/// lock to happen if the user is detected to be absent.
pub const POWER_QUICK_LOCK_DELAY: &str = "power.quick_lock_delay.ms";

/// A boolean pref indicating whether the device was successfully located via a
/// remote command. Unset by default.
pub const DEVICE_COMMAND_QUERY_GEOLOCATION_REPORTED: &str =
    "ash.device_command.query_geolocation_reported";

/// A `TimeDelta` pref for the duration when the critical notification is
/// displayed to when no outcome has occurred yet. Updates every 15 seconds.
pub const CRITICAL_STATE_DURATION: &str = "ash.power_notification.critical_state_duration";

/// A boolean pref that reflects the value of the policy
/// DeviceEphemeralNetworkPoliciesEnabled.
pub const DEVICE_EPHEMERAL_NETWORK_POLICIES_ENABLED: &str =
    "ash.network.device_ephemeral_network_policies_enabled";

/// Copy of the `proxy_config::prefs::kProxy` definition; available at compile
/// time.
pub const PROXY: &str = "proxy";

/// Boolean controlling whether the settings is enabled. This pref is intended to
/// be set only by policy not by user.
pub const OS_SETTINGS_ENABLED: &str = "os_settings_enabled";

/// |kShelfAlignment| and |kShelfAutoHideBehavior| have a local variant. The
/// local variant is not synced and is used if set. If the local variant is not
/// set its value is set from the synced value (once prefs have been
/// synced). This gives a per-machine setting that is initialized from the last
/// set value.
/// These values are default on the machine but can be overridden by per-display
/// values in kShelfPreferences (unless overridden by managed policy).
/// String value corresponding to ash::ShelfAlignment (e.g. "Bottom").
pub const SHELF_ALIGNMENT: &str = "shelf_alignment";

pub const SHELF_ALIGNMENT_LOCAL: &str = "shelf_alignment_local";

/// String value corresponding to ash::ShelfAutoHideBehavior (e.g. "Never").
pub const SHELF_AUTO_HIDE_BEHAVIOR: &str = "auto_hide_behavior";

pub const SHELF_AUTO_HIDE_BEHAVIOR_LOCAL: &str = "auto_hide_behavior_local";

pub const SHELF_AUTO_HIDE_TABLET_MODE_BEHAVIOR: &str = "auto_hide_tablet_mode_behavior";

pub const SHELF_AUTO_HIDE_TABLET_MODE_BEHAVIOR_LOCAL: &str = "auto_hide_tablet_mode_behavior_local";

/// Dictionary value that determines when the launcher navigation nudge should
/// show to the users.
pub const SHELF_LAUNCHER_NUDGE: &str = "ash.shelf.launcher_nudge";

/// Dictionary value that holds per-display preference of shelf alignment and
/// auto-hide behavior. Key of the dictionary is the id of the display, and
/// its value is a dictionary whose keys are kShelfAlignment and
/// kShelfAutoHideBehavior.
pub const SHELF_PREFERENCES: &str = "shelf_preferences";

/// String pref indicating that the user has manually chosen to show or hide the
/// desk button.
pub const SHOW_DESK_BUTTON_IN_SHELF: &str = "show_desk_button_in_shelf";

/// Boolean pref indicating that a virtual desk (other than the default desk)
/// has been used on this device at any point in time after the addition of this
/// pref.
pub const DEVICE_USES_DESKS: &str = "device_uses_desks";

/// Boolean pref indicating whether to show a logout button in the system tray.
pub const SHOW_LOGOUT_BUTTON_IN_TRAY: &str = "show_logout_button_in_tray";

/// Integer pref indicating the length of time in milliseconds for which a
/// confirmation dialog should be shown when the user presses the logout button.
/// A value of 0 indicates that logout should happen immediately, without showing
/// a confirmation dialog.
pub const LOGOUT_DIALOG_DURATION_MS: &str = "logout_dialog_duration_ms";

/// A boolean pref that when set to true, displays the logout confirmation
/// dialog. If set to false, it prevents showing the dialog and the subsequent
/// logout after closing the last window.
pub const SUGGEST_LOGOUT_AFTER_CLOSING_LAST_WINDOW: &str =
    "suggest_logout_after_closing_last_window";

/// A dictionary pref that maps usernames to wallpaper info.
pub const USER_WALLPAPER_INFO: &str = "user_wallpaper_info";

/// An ordered list of hashed representations of IDs of Google Photos recently
/// used as wallpapers for Daily Refresh.
pub const RECENT_DAILY_GOOGLE_PHOTOS_WALLPAPERS: &str = "recent_daily_google_photos_wallpapers";

/// A dictionary pref that maps usernames to wallpaper info.
/// This is for wallpapers that are syncable across devices.
pub const SYNCABLE_WALLPAPER_INFO: &str = "syncable_wallpaper_info";

/// A dictionary pref that maps wallpaper file paths to their prominent colors.
pub const WALLPAPER_COLORS: &str = "ash.wallpaper.prominent_colors";

/// A dictionary pref that maps wallpaper file paths to their k mean colors.
pub const WALLPAPER_MEAN_COLORS: &str = "ash.wallpaper.k_mean_colors";

/// A dictionary pref that maps wallpaper file paths to their celebi colors.
pub const WALLPAPER_CELEBI_COLORS: &str = "ash.wallpaper.celebi_colors";

/// A boolean pref used to initiate the wallpaper daily refresh scheduled
/// feature. Unlike other scheduled features, the value is unimportant and should
/// NOT be used to determine whether daily refresh mode is enabled. The change in
/// this pref's value is used as a signal to check whether the user's wallpaper
/// should be refreshed. Even though there are 2 changes per day, only one change
/// (0->1) is meant to result in the update of the wallpaper. The other
/// change is meant to be a retry in case this change fails.
pub const WALLPAPER_DAILY_REFRESH_CHECK: &str = "ash.wallpaper_daily_refresh.check";

/// An integer pref storing the type of automatic scheduling of wallpaper daily
/// refresh mode. The value will always be 2, which indicates that this scheduled
/// feature runs on a custom schedule.
pub const WALLPAPER_DAILY_REFRESH_SCHEDULE_TYPE: &str = "ash.wallpaper_daily_refresh.schedule_type";

/// Integer prefs storing the primary and secondary check times of the wallpaper
/// daily refresh mode. The times are represented as the number of minutes from
/// 00:00 (12:00 AM) regardless of the date or the timezone.
pub const WALLPAPER_DAILY_REFRESH_FIRST_CHECK_TIME: &str =
    "ash.wallpaper_daily_refresh.first_check_time";

pub const WALLPAPER_DAILY_REFRESH_SECOND_CHECK_TIME: &str =
    "ash.wallpaper_daily_refresh.second_check_time";

pub const WALLPAPER_TIME_OF_DAY_STATUS: &str = "ash.wallpaper_time_of_day.status";

pub const WALLPAPER_TIME_OF_DAY_SCHEDULE_TYPE: &str = "ash.wallpaper_time_of_day.schedule_type";

/// A string pref storing the path of device wallpaper image file.
pub const DEVICE_WALLPAPER_IMAGE_FILE_PATH: &str = "policy.device_wallpaper_image_file_path";

/// Boolean pref indicating whether a user has enabled the bluetooth adapter.
pub const USER_BLUETOOTH_ADAPTER_ENABLED: &str = "ash.user.bluetooth.adapter_enabled";

/// Boolean pref indicating system-wide setting for bluetooth adapter power.
pub const SYSTEM_BLUETOOTH_ADAPTER_ENABLED: &str = "ash.system.bluetooth.adapter_enabled";

/// An integer pref counting the number of times bluetooth connection toast has
/// been displayed.
pub const BLUETOOTH_CONNECTION_TOAST_SHOWN_COUNT: &str =
    "ash.bluetooth.connection_toast_shown_count";

/// A time pref storing the start time for counting the number of times the
/// bluetooth connection toast has been displayed.
pub const BLUETOOTH_TOAST_COUNT_START_TIME: &str = "ash.bluetooth.toast_count_start_time";

/// A boolean pref indicating whether the camera is allowed to be used.
pub const USER_CAMERA_ALLOWED: &str = "ash.user.camera_allowed";

/// A boolean pref remembering the previous value of `kUserCameraAllowed`.
/// Set to ensure we can restore the previous value (even after a crash) when the
/// preference is temporary changed through the `ForceDisableCameraAccess` API.
pub const USER_CAMERA_ALLOWED_PREVIOUS_VALUE: &str = "ash.user.camera_allowed_previous_value";

/// A boolean pref indicating whether the microphone is allowed to be used.
pub const USER_MICROPHONE_ALLOWED: &str = "ash.user.microphone_allowed";

/// A boolean pref indicating whether a user has enabled the speak-on-mute
/// detection.
pub const USER_SPEAK_ON_MUTE_DETECTION_ENABLED: &str = "ash.user.speak_on_mute_detection_enabled";

/// A boolean pref indicating whether a speak-on-mute detection opt-in nudge
/// should be displayed to the user.
pub const SHOULD_SHOW_SPEAK_ON_MUTE_OPT_IN_NUDGE: &str =
    "ash.user.should_show_speak_on_mute_opt_in_nudge";

/// An integer pref counting the number of times speak-on-mute detection opt-in
/// nudge has been displayed to the user.
pub const SPEAK_ON_MUTE_OPT_IN_NUDGE_SHOWN_COUNT: &str =
    "ash.user.speak_on_mute_opt_in_nudge_shown_count";

/// An enum pref, indicating whether the geolocation is allowed inside user
/// session. Values are from `ash::GeolocationAccessLevel`.
pub const USER_GEOLOCATION_ACCESS_LEVEL: &str = "ash.user.geolocation_access_level";

/// An enum pref indicating whether the geolocation is allowed outside user
/// session. Values are from `ash::GeolocationAccessLevel`.
pub const DEVICE_GEOLOCATION_ALLOWED: &str = "ash.device.geolocation_allowed";

/// A pref that saves the previous geolocation access level.
/// It has to be different value than the current level saved in
/// `kUserGeolocationAccessLevel`.
pub const USER_PREVIOUS_GEOLOCATION_ACCESS_LEVEL: &str =
    "ash.user.previous_geolocation_access_level";

/// A boolean pref indicating whether a user has enabled the improve location
/// toggle.
pub const USER_GEOLOCATION_ACCURACY_ENABLED: &str = "ash.user.geolocation_accuracy_enabled";

/// Double prefs storing the most recent valid geoposition, which is only used
/// when the device lacks connectivity and we're unable to retrieve a valid
/// geoposition to calculate the sunset / sunrise times.
///
/// Note the night light feature will be migrated to use `GeolocationController`
/// eventually, at which time `kNightLightCachedLatitude|Longitude` will be
/// superseded by these prefs.
pub const DEVICE_GEOLOCATION_CACHED_LATITUDE: &str = "ash.device.cached_latitude";

pub const DEVICE_GEOLOCATION_CACHED_LONGITUDE: &str = "ash.device.cached_longitude";

/// A boolean pref which determines whether tap-dragging is enabled.
pub const TAP_DRAGGING_ENABLED: &str = "settings.touchpad.enable_tap_dragging";

/// Boolean prefs for the status of the touchscreen and the touchpad.
pub const TOUCHPAD_ENABLED: &str = "events.touch_pad.enabled";

pub const TOUCHSCREEN_ENABLED: &str = "events.touch_screen.enabled";

/// Boolean value indicating that the ai intro screen should be shown to the
/// user during oobe common or add person flow.
pub const SHOW_AI_INTRO_SCREEN_ENABLED: &str = "ash.ai_intro_screen_oobe_enabled";

/// Boolean value indicating that the gemini intro screen should be shown to the
/// user during oobe common or add person flow.
pub const SHOW_GEMINI_INTRO_SCREEN_ENABLED: &str = "ash.gemini_intro_screen_oobe_enabled";

/// Boolean value indicating that the touchpad scroll direction screen should be
/// shown to the user during oobe.
pub const SHOW_TOUCHPAD_SCROLL_SCREEN_ENABLED: &str = "ash.touchpad_scroll_screen_oobe_enabled";

/// Boolean value indicating that the human presence sesnsor screen should be
/// shown to the user during oobe.
pub const SHOW_HUMAN_PRESENCE_SENSOR_SCREEN_ENABLED: &str =
    "ash.human_presence_sensor_scren_oobe_enabled";

/// Boolean value indicating that the Display size screen should be
/// shown to the user during the first sign-in.
pub const SHOW_DISPLAY_SIZE_SCREEN_ENABLED: &str = "ash.display_size_screen_oobe_enabled";

/// Integer prefs indicating the minimum and maximum lengths of the lock screen
/// pin.
pub const PIN_UNLOCK_MAXIMUM_LENGTH: &str = "pin_unlock_maximum_length";

pub const PIN_UNLOCK_MINIMUM_LENGTH: &str = "pin_unlock_minimum_length";

/// Boolean pref indicating whether users are allowed to set easy pins.
pub const PIN_UNLOCK_WEAK_PINS_ALLOWED: &str = "pin_unlock_weak_pins_allowed";

/// An integer pref. Indicates the number of fingerprint records registered.
pub const QUICK_UNLOCK_FINGERPRINT_RECORD: &str = "quick_unlock.fingerprint.record";

/// A list of allowed quick unlock modes. A quick unlock mode can only be used if
/// its type is on this list, or if type all (all quick unlock modes enabled) is
/// on this list.
pub const QUICK_UNLOCK_MODE_ALLOWLIST: &str = "quick_unlock_mode_allowlist";

/// A list of allowed WebAuthn factors. A WebAuthn factor can only be
/// used if its type is on this list, or if type all (all WebAuthn factors
/// enabled) is on this list.
pub const WEB_AUTHN_FACTORS: &str = "authfactors.restrictions.webauthn";

/// String pref storing the salt for the pin quick unlock mechanism.
pub const QUICK_UNLOCK_PIN_SALT: &str = "quick_unlock.pin.salt";

/// The hash for the pin quick unlock mechanism.
pub const QUICK_UNLOCK_PIN_SECRET: &str = "quick_unlock.pin.secret";

/// Counter of failed pin quick unlock attempts.
pub const QUICK_UNLOCK_PIN_FAILED_ATTEMPTS: &str = "quick_unlock.pin.failed_attempts";

/// Enum that specifies how often a user has to enter their password to continue
/// using quick unlock. These values are the same as the ones in
/// `quick_unlock::PasswordConfirmationFrequency`.
/// 0 - six hours. Users will have to enter their password every six hours.
/// 1 - twelve hours. Users will have to enter their password every twelve hours.
/// 2 - two days. Users will have to enter their password every two days.
/// 3 - week. Users will have to enter their password every week.
pub const QUICK_UNLOCK_TIMEOUT: &str = "quick_unlock_timeout";

/// Enum that specifies the minimum complexity requirements for local
/// authentication factors (PINs and local passwords) set by users. The values
/// are:
/// 1 - None: No complexity requirements apart from the PIN/Password being set.
/// 2 - Low: Basic complexity requirements.
/// 3 - Medium: Stricter length and character-type requirements.
/// 4 - High: Strongest complexity requirements, multiple character types.
pub const LOCAL_AUTH_FACTORS_COMPLEXITY: &str = "ash.local_auth_factors.complexity";

/// A list of allowed local auth factors.
pub const ALLOWED_LOCAL_AUTH_FACTORS: &str = "ash.local_auth_factors.enabled_factors";

/// Tracks the complexity level the user last satisfied for their password.
pub const LOCAL_PASSWORD_VERIFIED_COMPLEXITY: &str =
    "ash.local_auth_factors.password_verified_complexity";

/// Tracks the complexity level the user last satisfied for their PIN.
pub const LOCAL_PIN_VERIFIED_COMPLEXITY: &str = "ash.local_auth_factors.pin_verified_complexity";

/// Dictionary prefs in local state that keeps information about detachable
/// bases - for example the last used base per user.
pub const DETACHABLE_BASE_DEVICES: &str = "ash.detachable_base.devices";

/// Pref storing the number of sessions in which Assistant onboarding was shown.
pub const ASSISTANT_NUM_SESSIONS_WHERE_ONBOARDING_SHOWN: &str =
    "ash.assistant.num_sessions_where_onboarding_shown";

/// Pref storing the time of the last Assistant interaction.
pub const ASSISTANT_TIME_OF_LAST_INTERACTION: &str = "ash.assistant.time_of_last_interaction";

/// Whether the user is allowed to disconnect and configure VPN connections.
pub const VPN_CONFIG_ALLOWED: &str = "vpn_config_allowed";

/// A boolean pref that indicates whether power peak shift is enabled.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const POWER_PEAK_SHIFT_ENABLED: &str = "ash.power.peak_shift_enabled";

/// An integer pref that specifies the power peak shift battery threshold in
/// percent.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const POWER_PEAK_SHIFT_BATTERY_THRESHOLD: &str = "ash.power.peak_shift_battery_threshold";

/// A dictionary pref that specifies the power peak shift day configs.
/// For details see "DevicePowerPeakShiftDayConfig" in policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const POWER_PEAK_SHIFT_DAY_CONFIG: &str = "ash.power.peak_shift_day_config";

/// A boolean pref that indicates whether boot on AC is enabled.
pub const BOOT_ON_AC_ENABLED: &str = "ash.power.boot_on_ac_enabled";

/// A boolean pref that indicates whether advanced battery charge mode is
/// enabled.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const ADVANCED_BATTERY_CHARGE_MODE_ENABLED: &str =
    "ash.power.advanced_battery_charge_mode_enabled";

/// A dictionary pref that specifies the advanced battery charge mode day config.
/// For details see "DeviceAdvancedBatteryChargeModeDayConfig" in
/// policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const ADVANCED_BATTERY_CHARGE_MODE_DAY_CONFIG: &str =
    "ash.power.advanced_battery_charge_mode_day_config";

/// An integer pref that specifies the battery charge mode.
/// For details see "DeviceBatteryChargeMode" in policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const BATTERY_CHARGE_MODE: &str = "ash.power.battery_charge_mode";

/// An integer pref that specifies the battery charge custom start charging in
/// percent.
/// For details see "DeviceBatteryChargeCustomStartCharging" in
/// policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const BATTERY_CHARGE_CUSTOM_START_CHARGING: &str =
    "ash.power.battery_charge_custom_start_charging";

/// An integer pref that specifies the battery charge custom stop charging in
/// percent.
/// For details see "DeviceBatteryChargeCustomStopCharging" in
/// policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const BATTERY_CHARGE_CUSTOM_STOP_CHARGING: &str =
    "ash.power.battery_charge_custom_stop_charging";

/// A boolean pref that indicates whether USB power share is enabled.
/// For details see "DeviceUsbPowerShareEnabled" in policy_templates.json.
/// Ignored unless powerd is configured to honor charging-related prefs.
pub const USB_POWER_SHARE_ENABLED: &str = "ash.power.usb_power_share_enabled";

/// A bool pref to block the USB-C cable limiting device speed notification if it
/// has already been clicked by the user.
pub const USB_PERIPHERAL_CABLE_SPEED_NOTIFICATION_SHOWN: &str =
    "ash.usb_peripheral_cable_speed_notification_shown";

/// A dictionary value that determines whether the reorder nudge in app list
/// should show to the users.
pub const APP_LIST_REORDER_NUDGE: &str = "ash.launcher.app_list_reorder_nudge";

/// A dictionary pref that stores information related to the privacy notice in
/// the continue files section for the launcher.
pub const LAUNCHER_FILES_PRIVACY_NOTICE: &str = "ash.launcher.continue_section_privacy_notice";

/// A boolean pref that indicates whether lock screen media controls are enabled.
/// Controlled by user policy.
pub const LOCK_SCREEN_MEDIA_CONTROLS_ENABLED: &str = "ash.lock_screen_media_controls_enabled";

/// Boolean pref which indicates if long press diacritics is in use
pub const LONG_PRESS_DIACRITICS_ENABLED: &str =
    "settings.language.physical_keyboard_enable_diacritics_on_longpress";

/// Boolean pref which determines whether key repeat is enabled.
pub const XKB_AUTO_REPEAT_ENABLED: &str = "settings.language.xkb_auto_repeat_enabled_r2";

/// Integer pref which determines key repeat delay (in ms).
pub const XKB_AUTO_REPEAT_DELAY: &str = "settings.language.xkb_auto_repeat_delay_r2";

/// Integer pref which determines key repeat interval (in ms).
pub const XKB_AUTO_REPEAT_INTERVAL: &str = "settings.language.xkb_auto_repeat_interval_r2";

/// A boolean pref that causes top-row keys to be interpreted as function keys
/// instead of as media keys.
pub const SEND_FUNCTION_KEYS: &str = "settings.language.send_function_keys";

/// A boolean pref that controls the value of the setting "Use the
/// launcher/search key to change the behavior of function keys".
pub const DEVICE_SWITCH_FUNCTION_KEYS_BEHAVIOR_ENABLED: &str =
    "ash.settings.switch_function_keys_behavior_enabled";

/// An enum pref that controls the value of the setting "How can applications
/// capture and override the ChromeOS system shortcuts".
pub const SYSTEM_SHORTCUT_BEHAVIOR: &str = "ash.settings.system_shortcut_behavior";

/// A string-enum-list pref that controls if the WiFi firmware dump is allowed to
/// be included in user feedback report.
pub const USER_FEEDBACK_WITH_LOW_LEVEL_DEBUG_DATA_ALLOWED: &str =
    "ash.user_feedback_with_low_level_debug_data_allowed";

/// A boolean pref which is true if touchpad reverse scroll is enabled.
pub const NATURAL_SCROLL: &str = "settings.touchpad.natural_scroll";

/// A boolean pref which is true if mouse reverse scroll is enabled.
pub const MOUSE_REVERSE_SCROLL: &str = "settings.mouse.reverse_scroll";

/// A time pref storing the last time the multipaste menu was shown.
pub const MULTIPASTE_MENU_LAST_TIME_SHOWN: &str = "ash.clipboard.multipaste_menu.last_time_shown";

/// An integer pref that indicates whether Clipboard History is enabled by
/// policy. Values correspond to `clipboard_history_util::PolicyValue`.
pub const CLIPBOARD_HISTORY_ENABLED: &str = "ash.clipboard.history_enabled";

/// A dictionary storing the number of times and most recent time the multipaste
/// contextual nudge was shown.
pub const MULTIPASTE_NUDGES: &str = "ash.clipboard.multipaste_nudges";

/// A boolean pref that indicates whether app badging is shown in launcher and
/// shelf.
pub const APP_NOTIFICATION_BADGING_ENABLED: &str = "ash.app_notification_badging_enabled";

/// A boolean pref for whether Isolated Web Apps are enabled by the OS.
pub const ISOLATED_WEB_APPS_ENABLED: &str = "ash.isolated_web_apps_enabled";

/// An integer pref that indicates whether global media controls is pinned to
/// shelf or it's unset and need to be determined by screen size during runtime.
pub const GLOBAL_MEDIA_CONTROLS_PINNED: &str = "ash.system.global_media_controls_pinned";

/// An integer pref that tracks how many times the user is able to click on
/// PciePeripheral-related notifications before hiding new notifications.
pub const PCIE_PERIPHERAL_DISPLAY_NOTIFICATION_REMAINING: &str =
    "ash.pcie_peripheral_display_notification_remaining";

/// Boolean prefs storing whether various IME-related keyboard shortcut reminders
/// have previously been dismissed or not.
pub const LAST_USED_IME_SHORTCUT_REMINDER_DISMISSED: &str =
    "ash.shortcut_reminders.last_used_ime_dismissed";

pub const NEXT_IME_SHORTCUT_REMINDER_DISMISSED: &str = "ash.shortcut_reminders.next_ime_dismissed";

/// Boolean pref to indicate whether to use i18n shortcut mapping and deprecate
/// legacy shortcuts.
pub const DEVICE_I18N_SHORTCUTS_ENABLED: &str = "ash.device_i18n_shortcuts_enabled";

/// A boolean pref which is true if Fast Pair is enabled.
pub const FAST_PAIR_ENABLED: &str = "ash.fast_pair.enabled";

/// A list pref that contains predefined automation configured by policy
/// administrators.
pub const APP_LAUNCH_AUTOMATION: &str = "ash.app_launch_automation";

/// A boolean pref that controls whether the user is allowed to use the Desk
/// Templates feature - including creating Desks templates and using predefined
/// Desks templates.
pub const DESK_TEMPLATES_ENABLED: &str = "ash.desk_templates_enabled";

/// A string pref which contains download URLs and hashes for files containing
/// predefined Desks templates configured by policy administrators.
pub const PRECONFIGURED_DESK_TEMPLATES: &str = "ash.preconfigured_desk_templates";

/// An unsigned integer pref which contains the last used marker color for
/// Projector.
pub const PROJECTOR_ANNOTATOR_LAST_USED_MARKER_COLOR: &str =
    "ash.projector.annotator_last_used_marker_color";

/// A boolean pref that tracks whether the user has enabled Projector creation
/// flow during onboarding.
pub const PROJECTOR_CREATION_FLOW_ENABLED: &str = "ash.projector.creation_flow_enabled";

/// A string pref that tracks the language installed for the Projector creation
/// flow.
pub const PROJECTOR_CREATION_FLOW_LANGUAGE: &str = "ash.projector.creation_flow_language";

/// An integer pref counting the number of times the Onboarding flow has been
/// shown to the user inside the Projector Gallery.
pub const PROJECTOR_GALLERY_ONBOARDING_SHOW_COUNT: &str =
    "ash.projector.gallery_onboarding_show_count";

/// An integer pref counting the number of times the Onboarding flow has been
/// shown to the user inside the Projector Viewer.
pub const PROJECTOR_VIEWER_ONBOARDING_SHOW_COUNT: &str =
    "ash.projector.viewer_onboarding_show_count";

/// A boolean pref that indicates the the exclude-transcript dialog has been
/// shown.
pub const PROJECTOR_EXCLUDE_TRANSCRIPT_DIALOG_SHOWN: &str =
    "ash.projector.exclude_transcript_dialog_shown";

/// A boolean pref that indicates the Projector has been enabled by admin
/// policy.
pub const PROJECTOR_ALLOW_BY_POLICY: &str = "ash.projector.allow_by_policy";

/// A boolean pref that controls Projector dogfood for Family Link users.
/// Set with an enterprise user policy.
pub const PROJECTOR_DOGFOOD_FOR_FAMILY_LINK_ENABLED: &str =
    "ash.projector.dogfood_for_family_link_enabled";

/// A boolean pref to keep track that the shelf-pin preferences have been
/// migrated to the new app id based on chrome-untrusted://projector.
pub const PROJECTOR_SWAUI_PREFS_MIGRATED: &str =
    "ash.projector.swa_ui_prefs_migrated_to_chrome_untrusted";

/// List of Drive Folder Shortcuts in the Files app. Used to sync the shortcuts
/// across devices.
pub const FILES_APP_FOLDER_SHORTCUTS: &str = "ash.filesapp.folder_shortcuts";

/// A boolean pref that indicates if the Files app UI prefs have migrated from
/// the Chrome app to System Web App.
pub const FILES_APP_UI_PREFS_MIGRATED: &str = "ash.filesapp.ui_prefs_migrated";

/// A boolean pref that indicates if files can be trashed (on a supported
/// filesystem) or must be always permanently deleted.
pub const FILES_APP_TRASH_ENABLED: &str = "ash.filesapp.trash_enabled";

/// Boolean value for the DeviceLoginScreenWebUILazyLoading device policy.
pub const LOGIN_SCREEN_WEB_UI_LAZY_LOADING: &str = "ash.login.LoginScreenWebUILazyLoading";

/// Boolean value indicating that post reboot notification should be shown to the
/// user.
pub const SHOW_POST_REBOOT_NOTIFICATION: &str = "ash.show_post_reboot_notification";

/// Boolean value indicating that the USB device detected notification should be
/// shown to the user.
pub const USB_DETECTOR_NOTIFICATION_ENABLED: &str = "ash.usb_detector_notification_enabled";

/// This integer pref indicates which color for the backlight keyboard is
/// currently selected. A pref with this name is registered in two different
/// contexts:
/// - User profile:
///   Indicates the color selected by the user for their profile.
///   Can be "recommended" through device policy DeviceKeyboardBacklightColor.
/// - Local state:
///   Indicates the color used on the sign-in screen.
///   Can be "recommended" through device policy DeviceKeyboardBacklightColor
///   (but as there is no UI to change the color on the sign-in screen,
///   it's effectively policy-mandated then).
pub const PERSONALIZATION_KEYBOARD_BACKLIGHT_COLOR: &str =
    "ash.personalization.keyboard_backlight_color";

/// A dictionary pref storing the color of each zone of the RGB keyboard. The key
/// specifies the zone .e.g. `zone-1`, `zone-2`, whereas the value is a
/// `personalization_app::mojom::BacklightColor`.
pub const PERSONALIZATION_KEYBOARD_BACKLIGHT_ZONE_COLORS: &str =
    "ash.personalization.keyboard_backlight_zone_colors";

/// This integer pref indicates the display type of the keyboard backlight color.
/// The value is one of `KeyboardBacklightColorController::DisplayType`.
pub const PERSONALIZATION_KEYBOARD_BACKLIGHT_COLOR_DISPLAY_TYPE: &str =
    "ash.personalization.keyboard_backlight_color_display_type";

/// An integer pref used by an admin policy to enable/disable GenAI wallpaper
/// feature. See the policy at GenAIWallpaperEnabled.yaml.
pub const GEN_AI_WALLPAPER_SETTINGS: &str =
    "ash.personalization_app.gen_ai_wallpaper_enterprise_policy_settings";

/// An integer pref used by an admin policy to enable/disable GenAI VC Background
/// feature. See the policy at GenAIVcBackgroundSettings.yaml.
pub const GEN_AI_VC_BACKGROUND_SETTINGS: &str =
    "ash.vc_background_ui.gen_ai_vc_background_enterprise_policy_settings";

/// Integer pref corresponding to the autozoom state, the value should be one of
/// cros::mojom::CameraAutoFramingState.
pub const AUTOZOOM_STATE: &str = "ash.camera.autozoom_state";

/// A dictionary storing the number of times and most recent time the autozoom
/// nudge was shown.
pub const AUTOZOOM_NUDGES: &str = "ash.camera.autozoom_nudges";

/// Boolean pref to record if the DevTools should be opened with the camera app
/// by default.
pub const CAMERA_APP_DEV_TOOLS_OPEN: &str = "ash.camera.cca_dev_tools_open";

/// Boolean pref to record if the cancel upload confirmation dialog should be
/// skipped when the user tries to cancel camera file upload to cloud.
pub const CAMERA_APP_SKIP_CANCEL_UPLOAD_DIALOG: &str = "ash.camera.skip_cancel_upload_dialog";

/// A string pref that is set by enterprise policy when admin forces a custom
/// path to save camera photos.
pub const CAMERA_SAVE_LOCATION: &str = "ash.camera.save_location";

/// A boolean pref that specifies the recovery service activation for user.
/// When the pref is set to `true`, the user data recovery is activated. When the
/// pref is set to `false`, the user data recovery is not activated. The default
/// value of the pref is `true`. Controlled by RecoveryFactorBehavior policy.
pub const RECOVERY_FACTOR_BEHAVIOR: &str = "ash.recovery.recovery_factor_behavior";

/// A boolean pref that specifies if the the improved management disclosure
/// should be shown on the login/lock screen. When pref is set to true the
/// improved management disclosure is shown. Otherwise it is the existing
/// disclosure.
pub const IMPROVED_MANAGEMENT_DISCLOSURE: &str = "ash.login.improved_management_disclosure";

/// Pref which stores ICCIDs of cellular networks that have been migrated to the
/// APN Revamp feature.
pub const APN_MIGRATED_ICCIDS: &str = "ash.cellular.apn_migrated_iccids";

/// An integer pref that indicates the background blur level that is applied.
/// -1 means disabled.
pub const BACKGROUND_BLUR: &str = "ash.camera.background_blur";

/// A boolean pref that indicates whether background replacement is applied.
pub const BACKGROUND_REPLACE: &str = "ash.camera.background_replace";

/// An string pref that indicates the image path of the camera background.
pub const BACKGROUND_IMAGE_PATH: &str = "ash.camera.background_image_path";

/// A boolean pref that indicates whether portrait relighting is applied.
pub const PORTRAIT_RELIGHTING: &str = "ash.camera.portrait_relighting";

/// A boolean pref that indicates whether face retouch is applied.
pub const FACE_RETOUCH: &str = "ash.camera.face_retouch";

/// A boolean pref that indicates whether Studio Look is applied.
pub const STUDIO_LOOK: &str = "ash.camera.studio_look";

/// Specifies if ARC app sync metrics should be recorded, i.e. this is the
/// initial session after sync consent screen.
pub const RECORD_ARC_APP_SYNC_METRICS: &str = "ash.should_record_arc_app_sync_metrics";

/// A boolean pref set to true if primary mouse button is the left button.
pub const PRIMARY_MOUSE_BUTTON_RIGHT: &str = "settings.mouse.primary_right";

/// A integer pref for the touchpad sensitivity.
pub const MOUSE_SENSITIVITY: &str = "settings.mouse.sensitivity2";

/// A boolean pref set to true if mouse acceleration is enabled. When disabled
/// only simple linear scaling is applied based on sensitivity.
pub const MOUSE_ACCELERATION: &str = "settings.mouse.acceleration";

/// A integer pref for the touchpad scroll sensitivity, in the range
/// [PointerSensitivity::kLowest, PointerSensitivity::kHighest].
pub const MOUSE_SCROLL_SENSITIVITY: &str = "settings.mouse.scroll_sensitivity";

/// A boolean pref set to true if mouse scroll acceleration is enabled. When
/// disabled, only simple linear scaling is applied based on sensitivity.
pub const MOUSE_SCROLL_ACCELERATION: &str = "settings.mouse.scroll_acceleration";

/// A integer pref for the touchpad sensitivity.
pub const TOUCHPAD_SENSITIVITY: &str = "settings.touchpad.sensitivity2";

/// A boolean pref set to true if touchpad acceleration is enabled. When
/// disabled only simple linear scaling is applied based on sensitivity.
pub const TOUCHPAD_ACCELERATION: &str = "settings.touchpad.acceleration";

/// A boolean pref set to true if touchpad three-finger-click is enabled.
pub const ENABLE_TOUCHPAD_THREE_FINGER_CLICK: &str = "settings.touchpad.enable_three_finger_click";

/// A boolean pref set to true if touchpad tap-to-click is enabled.
pub const TAP_TO_CLICK_ENABLED: &str = "settings.touchpad.enable_tap_to_click";

/// A integer pref for the touchpad scroll sensitivity, in the range
/// [PointerSensitivity::kLowest, PointerSensitivity::kHighest].
pub const TOUCHPAD_SCROLL_SENSITIVITY: &str = "settings.touchpad.scroll_sensitivity";

/// A boolean pref set to true if touchpad scroll acceleration is enabled. When
/// disabled only simple linear scaling is applied based on sensitivity.
pub const TOUCHPAD_SCROLL_ACCELERATION: &str = "settings.touchpad.scroll_acceleration";

/// A boolean pref set to true if touchpad haptic feedback is enabled.
pub const TOUCHPAD_HAPTIC_FEEDBACK: &str = "settings.touchpad.haptic_feedback";

/// A integer pref for the touchpad haptic click sensitivity ranging from Soft
/// feedback to Firm feedback [1, 3, 5].
pub const TOUCHPAD_HAPTIC_CLICK_SENSITIVITY: &str = "settings.touchpad.haptic_click_sensitivity";

/// A integer pref for pointing stick sensitivity.
pub const POINTING_STICK_SENSITIVITY: &str = "settings.pointing_stick.sensitivity";

/// A boolean pref set to true if primary pointing stick button is the left
/// button.
pub const PRIMARY_POINTING_STICK_BUTTON_RIGHT: &str = "settings.pointing_stick.primary_right";

/// A boolean pref set to true if pointing stick acceleration is enabled. When
/// disabled only simple linear scaling is applied based on sensitivity.
pub const POINTING_STICK_ACCELERATION: &str = "settings.pointing_stick.acceleration";

/// A syncable time pref that stores the time of last session activation.
/// Starting in M119, rounded down to the nearest day since Windows epoch to
/// reduce syncs.
pub const TIME_OF_LAST_SESSION_ACTIVATION: &str = "ash.session.time_of_last_activation";

/// Copy of owner swap mouse buttons option to use on login screen.
pub const OWNER_PRIMARY_MOUSE_BUTTON_RIGHT: &str = "owner.mouse.primary_right";

/// Copy of the primary pointing stick buttons option to use on login screen.
pub const OWNER_PRIMARY_POINTING_STICK_BUTTON_RIGHT: &str = "owner.pointing_stick.primary_right";

/// Copy of owner tap-to-click option to use on login screen.
pub const OWNER_TAP_TO_CLICK_ENABLED: &str = "owner.touchpad.enable_tap_to_click";

/// An integer pref that is incremented anytime a user simulates a right click
/// using their keyboard and touchpad with Alt+Click.
pub const ALT_EVENT_REMAPPED_TO_RIGHT_CLICK: &str =
    "ash.settings.alt_event_remapped_to_right_click";

/// An integer pref that is incremented anytime a user simulates a right click
/// using their keyboard and touchpad with Search+Click.
pub const SEARCH_EVENT_REMAPPED_TO_RIGHT_CLICK: &str =
    "ash.settings.search_event_remapped_to_right_click";

/// An integer pref for tracking Alt and Search based key event rewrites for
/// the Delete "six pack" key. The value of this pref will be used to set the
/// default behavior for remapping a key event to Delete.
/// Default setting:
///  Pref contains a positive value: Alt+BackSpace
///  Pref contains a negative value: Search+BackSpace
pub const KEY_EVENT_REMAPPED_TO_SIX_PACK_DELETE: &str =
    "ash.settings.key_event_remapped_to_six_pack_delete";

/// An integer pref for tracking Alt and Search based key event rewrites for
/// the Home "six pack" key. The value of this pref will be used to set the
/// default behavior for remapping a key event to Home.
/// Default setting:
///  Pref contains a positive value: Control+Alt+Up
///  Pref contains a negative value: Search+Left
pub const KEY_EVENT_REMAPPED_TO_SIX_PACK_HOME: &str =
    "ash.settings.key_event_remapped_to_six_pack_home";

/// An integer pref for tracking Alt and Search based key event rewrites for
/// the End "six pack" key. The value of this pref will be used to set the
/// default behavior for remapping a key event to End.
/// Default setting:
///  Pref contains a positive value: Control+Alt+Down
///  Pref contains a negative value: Search+Right
pub const KEY_EVENT_REMAPPED_TO_SIX_PACK_END: &str =
    "ash.settings.key_event_remapped_to_six_pack_end";

/// An integer pref for tracking Alt and Search based key event rewrites for
/// the PageUp "six pack" key. The value of this pref will be used to set the
/// default behavior for remapping a key event to PageUp.
/// Default setting:
///  Pref contains a positive value: Alt+Up
///  Pref contains a negative value: Search+Up
pub const KEY_EVENT_REMAPPED_TO_SIX_PACK_PAGE_UP: &str =
    "ash.settings.key_event_remapped_to_six_pack_page_up";

/// An integer pref for tracking Alt and Search based key event rewrites for
/// the PageDown "six pack" key. The value of this pref will be used to set the
/// default behavior for remapping a key event to PageDown.
/// Default setting:
///  Pref contains a positive value: Alt+Down
///  Pref contains a negative value: Search+Down
pub const KEY_EVENT_REMAPPED_TO_SIX_PACK_PAGE_DOWN: &str =
    "ash.settings.key_event_remapped_to_six_pack_page_down";

/// This pref saves the absolute session start time for UMA.
pub const ASH_LOGIN_SESSION_STARTED_TIME: &str = "ash.Login.SessionStarted.Time";

/// This pref saves the "first user session after user was added to the device"
/// flag for UMA.
pub const ASH_LOGIN_SESSION_STARTED_IS_FIRST_SESSION: &str =
    "ash.Login.SessionStarted.IsFirstSession";

/// A boolean pref that controls whether input force respect ui gains is enabled.
pub const INPUT_FORCE_RESPECT_UI_GAINS_ENABLED: &str = "ash.input_force_respect_ui_gains_enabled";

/// A boolean pref that controls whether spatial audio is enabled.
pub const SPATIAL_AUDIO_ENABLED: &str = "ash.spatial_audio_enabled";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming event would have been remapped to a right
/// click but either the user's setting is inconsistent with the matched
/// modifier key or remapping to right click is disabled before hiding new
/// notifications.
pub const REMAP_TO_RIGHT_CLICK_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.remap_to_right_click_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// Delete "six pack" key but either the user's setting is inconsistent with the
/// matched modifier key or using a key combination to simulate the Delete key
/// action is disabled.
pub const SIX_PACK_KEY_DELETE_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.delete_six_pack_key_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// Home "six pack" key but either the user's setting is inconsistent with the
/// matched modifier key or using a key combination to simulate the Home key
/// action is disabled.
pub const SIX_PACK_KEY_HOME_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.home_six_pack_key_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// End "six pack" key but either the user's setting is inconsistent with the
/// matched modifier key or using a key combination to simulate the End key
/// action is disabled.
pub const SIX_PACK_KEY_END_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.end_six_pack_key_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// Page Up "six pack" key but either the user's setting is inconsistent with the
/// matched modifier key or using a key combination to simulate the Page Up key
/// action is disabled.
pub const SIX_PACK_KEY_PAGE_UP_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.page_up_six_pack_key_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// Page Down "six pack" key but either the user's setting is inconsistent with
/// the the matched modifier key or using a key combination to simulate the Page
/// Down key action is disabled.
pub const SIX_PACK_KEY_PAGE_DOWN_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.page_down_six_pack_key_notifications_remaining";

/// An integer pref that tracks how many times (3) we'll show the user a
/// notification when an incoming key event would have been remapped to the
/// Insert "six pack" key but either the user's setting is inconsistent with the
/// matched modifier key or using a key combination to simulate the Insert key
/// action is disabled.
pub const SIX_PACK_KEY_INSERT_NOTIFICATIONS_REMAINING: &str =
    "ash.settings.insert_six_pack_key_notifications_remaining";

/// A boolean pref that controls whether hands-free profile input super
/// resolution is enabled.
pub const HANDS_FREE_PROFILE_INPUT_SUPER_RESOLUTION: &str =
    "ash.hands_free_profile_input_super_resolution";

/// A boolean pref used by an admin policy to allow/disallow user to customize
/// system shortcut. See the policy at ShortcutCustomizationAllowed.yaml.
pub const SHORTCUT_CUSTOMIZATION_ALLOWED: &str = "ash.shortcut_customization_allowed";

/// A dictionary pref used to record the number of times each deprecated
/// accelerator notification has shown.
pub const DEPRECATED_ACCELERATOR_NOTIFICATIONS_SHOWN_COUNTS: &str =
    "ash.deprecated_accelerator_notifications_shown_counts";

/// A dictionary pref used to record the timestamp each deprecated accelerator
/// notification last shown.
pub const DEPRECATED_ACCELERATOR_NOTIFICATIONS_LAST_SHOWN: &str =
    "ash.deprecated_accelerator_notifications_last_shown";

/// A `TimeDelta` pref for the session duration Focus Mode should default to.
/// Based off of the last session, if any.
pub const FOCUS_MODE_SESSION_DURATION: &str = "ash.focus_mode.session_duration";

/// A boolean pref of whether Focus Mode should default to turning on DND. Based
/// off of the last session, if any.
pub const FOCUS_MODE_DO_NOT_DISTURB: &str = "ash.focus_mode.do_not_disturb";

/// A dictionary pref containing the data pertaining to the task selected by the
/// user for a focus session.
pub const FOCUS_MODE_SELECTED_TASK: &str = "ash.focus_mode.selected_task";

/// A dictionary pref containing the set of sound section settings for the user.
/// This is synced for all user devices.
pub const FOCUS_MODE_SOUND_SECTION: &str = "ash.focus_mode.sound_section";

/// An identifier for focus mode clients that is stable across reboot for use
/// with the YMC API.
pub const FOCUS_MODE_DEVICE_ID: &str = "ash.focus_mode.device_id";

/// An string enum pref containing the enabled sound types.
pub const FOCUS_MODE_SOUNDS_ENABLED: &str = "ash.focus_mode.sounds_enabled";

/// A boolean pref of whether the focus panel shows the OAuth consent screen for
/// YouTube Music.
pub const FOCUS_MODE_YTM_DISPLAY_O_AUTH_CONSENT: &str = "ash.focus_mode.youtube_music.oauth";

/// A boolean pref of whether the focus panel shows the view to let the user know
/// a 3 months free trial for YouTube Music.
pub const FOCUS_MODE_YTM_DISPLAY_FREE_TRIAL: &str = "ash.focus_mode.youtube_music.free_trial";

/// A string pref holding the value of the demo account obfuscated gaia id for
/// current session. The account will be clean up at the beginning of next
/// session.
pub const DEMO_ACCOUNT_GAIA_ID: &str = "demo_mode.obfuscated_gaia_id";

/// An integer pref that holds enum value of current demo mode configuration.
/// Values are defined by DemoSession::DemoModeConfig enum.
pub const DEMO_MODE_CONFIG: &str = "demo_mode.config";

/// A string pref holding the value of the current country for demo sessions.
pub const DEMO_MODE_COUNTRY: &str = "demo_mode.country";

/// A string pref holding the value of the demo account session identifier for
/// current session. If will be used for demo account clean up at the beginning
/// of next session.
pub const DEMO_MODE_SESSION_IDENTIFIER: &str = "demo_mode.session_identifier";

/// A string pref holding the value of the retailer name input for demo sessions.
/// This is now mostly called "retailer_name" in code other than in this pref and
/// in Omaha request attributes
pub const DEMO_MODE_RETAILER_ID: &str = "demo_mode.retailer_id";

/// A string pref holding the value of the store number input for demo sessions.
/// This is now mostly called "store_number" in code other than in this pref and
/// in Omaha request attributes
pub const DEMO_MODE_STORE_ID: &str = "demo_mode.store_id";

/// A string pref holding the value of the default locale for demo sessions.
pub const DEMO_MODE_DEFAULT_LOCALE: &str = "demo_mode.default_locale";

/// A string pref holding the version of the installed demo mode app.
pub const DEMO_MODE_APP_VERSION: &str = "demo_mode.app_version";

/// A string pref holding the version of the installed demo mode resources.
pub const DEMO_MODE_RESOURCES_VERSION: &str = "demo_mode.resources_version";

/// A string list pref holding the collection of user intested perk IDs. The
/// values are used to filter campaign in growth framework.
pub const GROWTH_PERKS_INTERESTED: &str = "growth.perks";

/// A dictionary pref containing the set of touchpad settings for the user. This
/// is synced for all user devices.
pub const TOUCHPAD_INTERNAL_SETTINGS: &str = "ash.settings.touchpad.internal";

/// A dictionary pref containing the set of pointing stick settings for the user.
/// This is synced for all user devices.
pub const POINTING_STICK_INTERNAL_SETTINGS: &str = "ash.settings.pointing_stick.internal";

/// A dictionary pref containing the set of default mouse settings for the user.
/// This is always configured to the settings for the mouse the user last used.
/// These are applied to new mice that are connected to the system. This is
/// synced for all user devices.
pub const MOUSE_DEFAULT_SETTINGS: &str = "ash.settings.mouse.defaults";

/// A dictionary pref containing the set of default ChromeOS keyboard settings
/// for the user. This is always configured to the settings for the ChromeOS
/// keyboard the user last used. These are applied to new ChromeOS keyboards that
/// are connected to the system. This is synced for all user devices.
pub const KEYBOARD_DEFAULT_CHROME_OS_SETTINGS: &str = "ash.settings.keyboard.chromeos_defaults";

/// A dictionary pref containing the set of default non-ChromeOS keyboard
/// settings for the user. This is always configured to the settings for the
/// non-ChromeOS keyboard the user last used. These are applied to new
/// non-ChromeOS keyboards that are connected to the system. This is synced for
/// all user devices.
pub const KEYBOARD_DEFAULT_NON_CHROME_OS_SETTINGS: &str =
    "ash.settings.keyboard.non_chromeos_defaults";

/// A dictionary pref containing the set of default split modifier keyboard
/// settings for the user. This is always configured to the settings for the
/// split modifier keyboard the user last used. These are applied to new
/// split modifier keyboards that are connected to the system. This is synced for
/// all user devices.
pub const KEYBOARD_DEFAULT_SPLIT_MODIFIER_SETTINGS: &str =
    "ash.settings.keyboard.split_modifier_defaults";

/// A boolean pref of whether the user has used a split modifier keyboard before.
pub const KEYBOARD_HAS_SPLIT_MODIFIER_KEYBOARD: &str =
    "ash.settings.keyboard.has_split_modifier_keyboard";

/// A dictionary pref containing the set of default touchpad settings for the
/// user. These are applied to new touchpads that are connected to the system.
/// This is synced for all user devices.
pub const TOUCHPAD_DEFAULT_SETTINGS: &str = "ash.settings.touchpad.defaults";

/// An integer pref that counts the number of times we have shown a form of
/// screen capture education (a nudge or tutorial).
pub const CAPTURE_MODE_EDUCATION_SHOWN_COUNT: &str =
    "ash.capture_mode.capture_mode_education_shown_count";

/// A time pref that tracks the most recent instance when we have shown a form of
/// screen capture education (a nudge or tutorial).
pub const CAPTURE_MODE_EDUCATION_LAST_SHOWN: &str =
    "ash.capture_mode.capture_mode_education_last_shown";

/// A string pref that is set by enterprise policy when admin forces or
/// recommends a custom path to save screen captures.
pub const CAPTURE_MODE_POLICY_SAVE_PATH: &str = "ash.capture_mode.policy_save_path";

/// The name of a boolean pref that records whether the Scanner consent
/// disclaimer has been accepted (despite the pref path being for Sunfish).
pub const SCANNER_CONSENT_DISCLAIMER_ACCEPTED: &str =
    "ash.capture_mode.sunfish_consent_disclaimer_accepted";

/// A boolean pref that records whether the Scanner consent disclaimer has been
/// acknowledged from the smart actions button entry point.
/// If this is true, then `kScannerConsentDisclaimerAccepted` must also be true.
pub const SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SMART_ACTIONS_BUTTON: &str =
    "ash.scanner.entry_point_disclaimer_ack.smart_actions_button";

/// A boolean pref that records whether the Scanner consent disclaimer has been
/// acknowledged from the dedicated Sunfish capture mode session.
/// If this is true, then `kScannerConsentDisclaimerAccepted` must also be true.
pub const SCANNER_ENTRY_POINT_DISCLAIMER_ACK_SUNFISH_SESSION: &str =
    "ash.scanner.entry_point_disclaimer_ack.sunfish_session";

/// A boolean pref that records whether the Scanner feature is enabled by the
/// user, and *will NEVER be enforced by an administrator*. This is true by
/// default, but the feature will not be usable until the user explicitly accepts
/// a consent disclaimer.
pub const SCANNER_ENABLED: &str = "ash.scanner.enabled";

/// An integer pref that records whether the feature is allowed by enterprise
/// policy.
/// This integer has three valid values:
/// - 0: Allowed with model improvement.
/// - 1: Allowed without model improvement.
/// - 2: Disallowed.
///
/// Any other value outside of the range should behave identically to 1.
pub const SCANNER_ENTERPRISE_POLICY_ALLOWED: &str = "ash.scanner.enterprise_policy_allowed";

/// A dictionary that stores app icons' light vibrant colors.
pub const ASH_APP_ICON_LIGHT_VIBRANT_COLOR_CACHE: &str = "ash.app_icon_light_vibrant_color_cache";

/// A dictionary that stores the color group component of app icons' sortable
/// colors.
pub const ASH_APP_ICON_SORTABLE_COLOR_GROUP_CACHE: &str = "ash.app_icon_sortable_color_group_cache";

/// A dictionary that stores the hue component of app icons' sortable colors.
pub const ASH_APP_ICON_SORTABLE_COLOR_HUE_CACHE: &str = "ash.app_icon_sortable_color_hue_cache";

/// An integer pref that controls the state (Disabled, Ctrl, etc) of the
/// F11 setting found in the customize keyboard keys subpage in device
/// settings. Can be controlled through the F11KeyModifier policy.
pub const F11_KEY_MODIFIER: &str = "ash.settings.f11_key_modifier";

/// An integer pref that controls the state (Disabled, Ctrl, etc) of the
/// F12 setting found in the customize keyboard keys subpage in device
/// settings. Can be controlled through the F12KeyModifier policy.
pub const F12_KEY_MODIFIER: &str = "ash.settings.f12_key_modifier";

/// An integer pref that controls the default shortcut (Alt/Search/Disabled) for
/// remapping a key event to the Home/End "six pack" keys. These settings can be
/// controlled through policy HomeAndEndKeysModifier.
pub const HOME_AND_END_KEYS_MODIFIER: &str = "ash.settings.home_and_end_keys_modifier";

/// An integer pref that controls the default shortcut (Alt/Search/Disabled) for
/// remapping a key event to the PageUp/PageUp "six pack" keys. These settings
/// can be controlled through policy PageUpAndPageDownKeysModifier.
pub const PAGE_UP_AND_PAGE_DOWN_KEYS_MODIFIER: &str =
    "ash.settings.page_up_and_page_down_keys_modifier";

/// An integer pref that controls the default shortcut (Alt/Search/Disabled) for
/// remapping a key event to the Delete "six pack" key. This setting can be
/// controlled through policy DeleteKeyModifier.
pub const DELETE_KEY_MODIFIER: &str = "ash.settings.delete_key_modifier";

/// An integer pref that controls the default shortcut (Search/Disabled) for
/// remapping a key event to the Insert "six pack" key. This setting can be
/// controlled through policy InsertKeyModifier.
pub const INSERT_KEY_MODIFIER: &str = "ash.settings.insert_key_modifier";

/// An integer pref to define whether restore apps and web pages on startup.
/// Refer to `ash::full_restore::RestoreOption`.
pub const RESTORE_APPS_AND_PAGES_PREF_NAME: &str = "settings.restore_apps_and_pages";

/// A boolean pref of whether the Game Dashboard should show the welcome dialog
/// on app startup.
pub const GAME_DASHBOARD_SHOW_WELCOME_DIALOG: &str = "ash.game_dashboard.show_welcome_dialog";

/// A boolean pref of whether the Game Dashboard should show the toolbar.
pub const GAME_DASHBOARD_SHOW_TOOLBAR: &str = "ash.game_dashboard.show_toolbar";

/// An integer pref indicating the system's software scanning mode. Options:
/// (0) Never, (1) Always, (2) Only when charging.
pub const SOFTWARE_SCANNING_ENABLED: &str = "ash.nearby.software_scanning_enabled";

/// A boolean pref that tracks whether the Birch context menu has been shown.
pub const BIRCH_CONTEXT_MENU_SHOWN: &str = "ash.birch.context_menu_shown";

/// An integer pref that tracks the number of times the Birch privacy nudge has
/// been shown.
pub const BIRCH_PRIVACY_NUDGE_SHOWN_COUNT: &str = "ash.birch.privacy_nudge_shown_count";

/// A time pref that stores the time the Birch privacy nudge was last shown.
pub const BIRCH_PRIVACY_NUDGE_LAST_SHOWN_TIME: &str = "ash.birch.privacy_nudge_last_shown";

/// A boolean pref indicating whether to show Birch suggestions in Overview mode.
pub const BIRCH_SHOW_SUGGESTIONS: &str = "ash.birch.show_suggestions";

/// A boolean pref indicating whether to use Celsius temperatures in the weather
/// suggestion.
pub const BIRCH_USE_CELSIUS: &str = "ash.birch.use_celsius";

/// A boolean pref indicating whether Birch should use Google Calendar data.
pub const BIRCH_USE_CALENDAR: &str = "ash.birch.use_calendar";

/// A boolean pref indicating whether Birch should use file suggestions.
pub const BIRCH_USE_FILE_SUGGEST: &str = "ash.birch.use_file_suggest";

/// A boolean pref indicating whether Birch should use Chrome tab data, from
/// recent tabs on other devices, last active URL, or most visited URL.
pub const BIRCH_USE_CHROME_TABS: &str = "ash.birch.use_chrome_tabs";

/// A boolean pref indicating whether Birch should use lost media data.
pub const BIRCH_USE_LOST_MEDIA: &str = "ash.birch.use_lost_media";

/// A boolean pref indicating whether Birch should use weather data.
pub const BIRCH_USE_WEATHER: &str = "ash.birch.use_weather";

/// A boolean pref indicating whether Birch should use release notes data.
pub const BIRCH_USE_RELEASE_NOTES: &str = "ash.birch.use_release_notes";

/// A boolean pref indicating whether Birch should use coral data.
pub const BIRCH_USE_CORAL: &str = "ash.birch.use_coral";

/// An integer pref used by an admin policy to control the settings of
/// Gen AI Smart Grouping. See the policy at GenAISmartGroupingSettings.yaml.
/// Values are from the ash::coral_util::GenAISmartGroupingSettings enum.
pub const GEN_AI_SMART_GROUPING_SETTINGS: &str = "ash.gen_ai_smart_grouping_settings";

/// A string pref indicating class management tools availability. Valid values
/// are `disabled`, `student`, `teacher`.
pub const CLASS_MANAGEMENT_TOOLS_AVAILABILITY_SETTING: &str =
    "ash.class_management_tools.availability_setting";

/// A dict pref indicating user's recent selection for web page navigation rule
/// in class management tools.
pub const CLASS_MANAGEMENT_TOOLS_NAV_RULE_SETTING: &str =
    "ash.class_management_tools.nav_rule_setting";

/// A boolean pref indicating user's default caption enablement setting in class
/// management tools.
pub const CLASS_MANAGEMENT_TOOLS_CAPTION_ENABLEMENT_SETTING: &str =
    "ash.class_management_tools.caption_enablement_setting";

/// A boolean pref indicating user's eligibility to caption feature in class
/// management tools.
pub const CLASS_MANAGEMENT_TOOLS_CAPTION_ELIGIBILITY_SETTING: &str =
    "ash.class_management_tools.caption_eligibility_setting";

/// A boolean pref indicating user's eligibility to Classroom integration in
/// class management tools.
pub const CLASS_MANAGEMENT_TOOLS_CLASSROOM_ELIGIBILITY_SETTING: &str =
    "ash.class_management_tools.classroom_eligibility_setting";

/// A boolean pref indicating user's network restriction setting in class
/// management tools.
pub const CLASS_MANAGEMENT_TOOLS_NETWORK_RESTRICTION_SETTING: &str =
    "ash.class_management_tools.network_restriction_setting";

/// A boolean pref indicating user's eligibility to view screen feature in class
/// management tools.
pub const CLASS_MANAGEMENT_TOOLS_VIEW_SCREEN_ELIGIBILITY_SETTING: &str =
    "ash.class_management_tools.view_screen_setting";

/// A integer pref indicating how many times user have accessed class management
/// tools OOBE page.
pub const CLASS_MANAGEMENT_TOOLS_OOBE_ACCESS_COUNT_SETTING: &str =
    "ash.class_management_tools.oobe_access_count_setting";

/// A list pref containing Class Tools kiosk receiver codes.
pub const CLASS_MANAGEMENT_TOOLS_KIOSK_RECEIVER_CODES: &str =
    "ash.class_management_tools.kiosk_receiver_codes";

/// A boolean pref indicating whether age requirement met for GenAI access for
/// Coral.
pub const CORAL_GEN_AI_AGE_ALLOWED: &str = "ash.coral.gen_ai_age_allowed";

/// A boolean pref that holds whether the user dismissed the extended updates
/// notification.
pub const EXTENDED_UPDATES_NOTIFICATION_DISMISSED: &str =
    "ash.extended_updates.notification_dismissed";

/// An integer value that indicates the last expanded (opened) glanceables time
/// management UI, which could be Tasks or Classroom.
pub const GLANCEABLES_TIME_MANAGEMENT_LAST_EXPANDED_BUBBLE: &str =
    "ash.glanceables_time_management.last_expanded";

/// String containing a space-separated list of effective DNS over HTTPS URI
/// templates. If `kDnsOverHttpsTemplatesWithIdentifiers` is set, this string is
/// the result of evaluating `kDnsOverHttpsTemplatesWithIdentifiers` against real
/// user and device data; the identity placeholders are replaced with the
/// hex-encoded hashed value of the user and device identifier. When
/// `kDnsOverHttpsTemplatesWithIdentifiers` is empty or not set,
/// `kDnsOverHttpsEffectiveTemplates` is equal to `kDnsOverHttpsTemplates`.
/// This pref is set at runtime by ash::SecureDnsManager.
pub const DNS_OVER_HTTPS_EFFECTIVE_TEMPLATES_CHROME_OS: &str =
    "dns_over_https.effective_templates_with_identifiers";

/// Lists of strings containing excluded and included domains for DNS-over-HTTPs.
pub const DNS_OVER_HTTPS_EXCLUDED_DOMAINS: &str = "dns_over_https.excluded_domains";

pub const DNS_OVER_HTTPS_INCLUDED_DOMAINS: &str = "dns_over_https.included_domains";

/// String containing a space-separated list of DNS over HTTPS URI templates,
/// with placeholders for user and device identifiers, to use in secure mode or
/// automatic mode. If no templates are specified in automatic mode, we will
/// attempt discovery of DoH servers associated with the configured insecure
/// resolvers. This is very similar to kDnsOverHttpsTemplates except that on
/// ChromeOS it supports additional placeholder variables which are used to
/// transport identity information to the DNS provider. This is ignored on all
/// other platforms than ChromeOS. On ChromeOS if it exists it will override
/// kDnsOverHttpsTemplates, otherwise kDnsOverHttpsTemplates will be used. This
/// pref is controlled by an enterprise policy.
pub const DNS_OVER_HTTPS_TEMPLATES_WITH_IDENTIFIERS: &str =
    "dns_over_https.templates_with_identifiers";

/// String containing a salt value. This is used together with
/// kDnsOverHttpsTemplatesWithIdentifiers, only. The value will be used as a salt
/// to a hash applied to the various identity variables to prevent dictionary
/// attacks. This pref is controlled by an enterprise policy.
pub const DNS_OVER_HTTPS_SALT: &str = "dns_over_https.salt";

/// Dictionary pref representing information related to whether the Graduation
/// app should be enabled for a user. This corresponds to the policy defined in
/// GraduationEnablementStatus.yaml.
pub const GRADUATION_ENABLEMENT_STATUS: &str = "ash.graduation.enablement_status";

/// Deprecated. Use kGraduationNudgeShownCount and kGraduationNudgeLastShownTime
/// prefs instead.
/// Boolean pref representing if the nudge for the Graduation app has been shown.
pub const GRADUATION_NUDGE_SHOWN_DEPRECATED: &str = "ash.graduation.nudge_shown";

/// Integer pref representing how many times the nudge for the Graduation app has
/// been shown.
pub const GRADUATION_NUDGE_SHOWN_COUNT: &str = "ash.graduation.nudge_shown_count";

/// Time pref representing the last time the Graduation app nudge was shown. The
/// default value is the default NULL time, base::Time().
pub const GRADUATION_NUDGE_LAST_SHOWN_TIME: &str = "ash.graduation.nudge_last_shown_time";

/// An integer pref that counts the number of times we have shown the Sunfish
/// launcher nudge.
pub const SUNFISH_LAUNCHER_NUDGE_SHOWN_COUNT: &str =
    "ash.capture_mode.sunfish_launcher_nudge_shown_count";

/// A time pref that tracks the most recent instance when we have shown the
/// Sunfish launcher nudge.
pub const SUNFISH_LAUNCHER_NUDGE_LAST_SHOWN: &str =
    "ash.capture_mode.sunfish_launcher_nudge_last_shown";

/// A boolean pref storing whether the Quick Insert first-use feature tour was
/// completed.
pub const QUICK_INSERT_FEATURE_TOUR_COMPLETED_PREF: &str = "ash.picker.feature_tour.completed";

/// A string preference indicating the name of the OS level task scheduler
/// configuration to use.
pub const SCHEDULER_CONFIGURATION: &str = "chromeos.scheduler_configuration";

/// Keeps local state of app list while sync service is not available.
pub const APP_LIST_LOCAL_STATE: &str = "app_list.local_state";

pub const APP_LIST_PREFERRED_ORDER: &str = "app_list.preferred_order";

/// A dictionary containing weekly time intervals to automatically sleep and wake
/// up the device.
pub const DEVICE_WEEKLY_SCHEDULED_SUSPEND: &str = "device_weekly_scheduled_suspend";

/// The delay in milliseconds before the device re-suspends during a scheduled
/// suspend interval if woken up manually.
pub const DEVICE_WEEKLY_SCHEDULED_RESUSPEND_DELAY_MS: &str =
    "device_weekly_scheduled_resuspend_delay_ms";

/// Boolean pref recording whether cookie and data would be used only for
/// essential purposes.
pub const ESSENTIAL_SEARCH_ENABLED: &str = "essential_search_enabled";

/// Boolean pref recording the last applied value for kEssentialSearchEnabled
/// prefs.
pub const LAST_ESSENTIAL_SEARCH_VALUE: &str = "last_essential_search_value";

/// Indicates that factory reset was requested from options page or reset screen.
pub const FACTORY_RESET_REQUESTED: &str = "FactoryResetRequested";

/// Presence of this value indicates that a TPM firmware update has been
/// requested. The value indicates the requested update mode.
pub const FACTORY_RESET_TPM_FIRMWARE_UPDATE_MODE: &str = "FactoryResetTPMFirmwareUpdateMode";

/// Indicates that when a factory reset is requested by setting
/// |kFactoryResetRequested|, the user should only have the option to powerwash
/// and cannot cancel the dialog otherwise.
pub const FORCE_FACTORY_RESET: &str = "ForceFactoryReset";

/// A boolean pref that tracks whether the user has dismissed the notification
/// warning them that their Flex device will no longer receive OS updates.
pub const FROZEN_UPDATE_NOTIFICATION_DISMISSED: &str = "ash.frozen_update.notification_dismissed";

/// A boolean preference indicating whether user has seen first-run tutorial
/// already.
pub const FIRST_RUN_TUTORIAL_SHOWN: &str = "settings.first_run_tutorial_shown";

/// A preference of the last user session length.
pub const LAST_SESSION_LENGTH: &str = "session.last_session_length";

/// A preference of the last user session type. It is used with the
/// kLastSessionLength pref below to store the last user session info
/// on shutdown so that it could be reported on the next run.
pub const LAST_SESSION_TYPE: &str = "session.last_session_type";

/// System uptime, when last logout started.
/// This is saved to file and cleared after chrome process starts.
pub const LOGOUT_STARTED_LAST: &str = "chromeos.logout-started";

/// Holds the maximum session time in milliseconds. If this pref is set, the
/// user is logged out when the maximum session time is reached. The user is
/// informed about the remaining time by a countdown timer shown in the ash
/// system tray.
pub const SESSION_LENGTH_LIMIT: &str = "session.length_limit";

/// A preference to keep track of the session start time. If the session length
/// limit is configured to start running after initial user activity has been
/// observed, the pref is set after the first user activity in a session.
/// Otherwise, it is set immediately after session start. The pref is used to
/// restore the session start time after browser crashes. The time is expressed
/// as the serialization obtained from base::Time::ToInternalValue().
pub const SESSION_START_TIME: &str = "session.start_time";

/// A boolean pref indicating whether user activity has been observed in the
/// current session already. The pref is used to restore information about user
/// activity after browser crashes.
pub const SESSION_USER_ACTIVITY_SEEN: &str = "session.user_activity_seen";

/// Whether the session length limit should start running only after the first
/// user activity has been observed in a session.
pub const SESSION_WAIT_FOR_INITIAL_USER_ACTIVITY: &str = "session.wait_for_initial_user_activity";

/// Boolean preference that triggers chrome://settings/syncSetup to be opened
/// on user session start.
pub const SHOW_SYNC_SETTINGS_ON_SESSION_START: &str = "start_sync_settings_on_session_start";

/// A boolean pref that when set to true, prevents the browser window from
/// launching at the start of the session.
pub const STARTUP_BROWSER_WINDOW_LAUNCH_SUPPRESSED: &str =
    "startup_browser_window_launch_suppressed";

/// Boolean pref indicating whether someone can cast to the device.
pub const CAST_RECEIVER_ENABLED: &str = "cast_receiver.enabled";

/// List pref containing extension IDs that are exempt from the restricted
/// managed guest session clean-up procedure.
pub const RESTRICTED_MANAGED_GUEST_SESSION_EXTENSION_CLEANUP_EXEMPT_LIST: &str =
    "restricted_managed_guest_session_extension_cleanup_exempt_list";

/// Boolean pref indicating whether the message displayed on the login screen for
/// the managed guest session should be the full warning or not.
/// True means the full warning should be displayed.
/// False means the normal warning should be displayed.
/// It's true by default, unless it's ensured that all extensions are "safe".
pub const MANAGED_SESSION_USE_FULL_LOGIN_WARNING: &str = "managed_session.use_full_warning";

/// Whether an automatic reboot should be scheduled when an update has been
/// applied and a reboot is required to complete the update process.
pub const REBOOT_AFTER_UPDATE: &str = "automatic_reboot.reboot_after_update";

/// The length of device uptime after which an automatic reboot is scheduled,
/// expressed in seconds.
pub const UPTIME_LIMIT: &str = "automatic_reboot.uptime_limit";

/// A boolean pref which determines whether admin-installed Chrome Apps are
/// allowed to run despite deprecation.
pub const ADMIN_INSTALLED_CHROME_APPS_FORCE_ALLOWED: &str =
    "admin_installed_chrome_apps_force_allowed";

/// A boolean pref to change the kiosk active WiFi credentials scope from in
/// session level to the device level.
pub const KIOSK_ACTIVE_WI_FI_CREDENTIALS_SCOPE_CHANGE_ENABLED: &str =
    "kiosk_active_wifi_credentials_scope_change_enabled";

/// A boolean pref which determines whether kiosk application level logs would be
/// collected and stored.
pub const KIOSK_APPLICATION_LOG_COLLECTION_ENABLED: &str =
    "kiosk_application_log_collection_enabled";

/// Pref name for providing additional urls which can access browser permissions
/// already available to the kiosk web apps.
pub const KIOSK_BROWSER_PERMISSIONS_ALLOWED_FOR_ORIGINS: &str =
    "policy.kiosk_browser_permissions_allowed_for_origins";

/// A boolean pref which determines whether Chrome Apps are allowed in Kiosk
/// sessions.
pub const KIOSK_CHROME_APPS_FORCE_ALLOWED: &str = "kiosk_chrome_apps_force_allowed";

/// A dictionary containing kiosk metrics latest session related information.
/// For example, kiosk session start times, number of network drops.
/// This setting resides in local state.
pub const KIOSK_METRICS: &str = "kiosk-metrics";

/// A boolean pref that controls whether pinch-to-zoom is allowed in kiosk mode.
pub const KIOSK_PINCH_TO_ZOOM_ALLOWED: &str = "policy.kiosk_pinch_to_zoom_allowed";

/// A boolean pref which determines whether kiosk troubleshooting tools are
/// enabled.
pub const KIOSK_TROUBLESHOOTING_TOOLS_ENABLED: &str = "kiosk_troubleshooting_tools_enabled";

/// Pref name to toggle the network prompt at web app kiosk launch when the
/// device is offline and the web app is not offline enabled.
pub const KIOSK_WEB_APP_OFFLINE_ENABLED: &str = "policy.kiosk_web_app_offline_enabled";

/// A boolean pref which determines whether a Web Kiosk can open more than one
/// browser window.
pub const NEW_WINDOWS_IN_KIOSK_ALLOWED: &str = "new_windows_in_kiosk_allowed";

/// List of locales the UI is allowed to be displayed in by policy. The list is
/// empty if no restriction is being enforced.
pub const ALLOWED_LANGUAGES: &str = "intl.allowed_languages";

/// Locale accepted by user.  Non-syncable.
/// Used to determine whether we need to show Locale Change notification.
pub const APPLICATION_LOCALE_ACCEPTED: &str = "intl.app_locale_accepted";

/// Non-syncable item.
/// It is used in two distinct ways.
/// (1) Used for two-step initialization of locale in ChromeOS
///     because synchronization of kApplicationLocale is not instant.
/// (2) Used to detect locale change.  Locale change is detected by
///     LocaleChangeGuard in case values of kApplicationLocaleBackup and
///     kApplicationLocale are both non-empty and differ.
/// Following is a table showing how state of those prefs may change upon
/// common real-life use cases:
///                                  AppLocale Backup Accepted
/// Initial login                       -        A       -
/// Sync                                B        A       -
/// Accept (B)                          B        B       B
/// -----------------------------------------------------------
/// Initial login                       -        A       -
/// No sync and second login            A        A       -
/// Change options                      B        B       -
/// -----------------------------------------------------------
/// Initial login                       -        A       -
/// Sync                                A        A       -
/// Locale changed on login screen      A        C       -
/// Accept (A)                          A        A       A
/// -----------------------------------------------------------
/// Initial login                       -        A       -
/// Sync                                B        A       -
/// Revert                              A        A       -
pub const APPLICATION_LOCALE_BACKUP: &str = "intl.app_locale_backup";

/// A string pref with initial locale set in VPD or manifest.
pub const INITIAL_LOCALE: &str = "intl.initial_locale";

/// Locale preference of device' owner.  ChromeOS device appears in this locale
/// after startup/wakeup/signout.
pub const OWNER_LOCALE: &str = "intl.owner_locale";

/// A list pref set to the allowed input methods (see policy
/// "AllowedInputMethods").
pub const LANGUAGE_ALLOWED_INPUT_METHODS: &str = "settings.language.allowed_input_methods";

/// A boolean pref that enforces allowed input methods to be enabled (see policy
/// "AllowedInputMethodsForceEnabled").
pub const LANGUAGE_ALLOWED_INPUT_METHODS_FORCE_ENABLED: &str =
    "settings.language.allowed_input_methods_force_enabled";

/// A string pref set to the current input method.
pub const LANGUAGE_CURRENT_INPUT_METHOD: &str = "settings.language.current_input_method";

/// A string pref (comma-separated list) set to the extension and ARC IMEs to be
/// enabled.
pub const LANGUAGE_ENABLED_IMES: &str = "settings.language.enabled_extension_imes";

pub const LANGUAGE_ENABLED_IMES_SYNCABLE: &str =
    "settings.language.enabled_extension_imes_syncable";

/// A boolean pref set to true if the IME menu is activated.
pub const LANGUAGE_IME_MENU_ACTIVATED: &str = "settings.language.ime_menu_activated";

/// A dictionary of input method IDs and their settings. Each value is itself a
/// dictionary of key / value string pairs, with each pair representing a setting
/// and its value.
pub const LANGUAGE_INPUT_METHOD_SPECIFIC_SETTINGS: &str =
    "settings.language.input_method_specific_settings";

/// A string pref (comma-separated list) that corresponds to the set of enabled
/// 1P input method engine IDs.
pub const LANGUAGE_PRELOAD_ENGINES: &str = "settings.language.preload_engines";

pub const LANGUAGE_PRELOAD_ENGINES_SYNCABLE: &str = "settings.language.preload_engines_syncable";

/// A string pref set to the previous input method.
pub const LANGUAGE_PREVIOUS_INPUT_METHOD: &str = "settings.language.previous_input_method";

/// A boolean pref to indicate whether we still need to add the globally synced
/// input methods. False after the initial post-OOBE sync.
pub const LANGUAGE_SHOULD_MERGE_INPUT_METHODS: &str = "settings.language.merge_input_methods";

/// The hardware keyboard layout of the device. This should look like
/// "xkb:us::eng".
pub const HARDWARE_KEYBOARD_LAYOUT: &str = "intl.hardware_keyboard";

/// A boolean pref set to true if the virtual keyboard should be enabled.
pub const TOUCH_VIRTUAL_KEYBOARD_ENABLED: &str = "ui.touch_virtual_keyboard_enabled";

/// A boolean pref to enable virtual keyboard smart visibility.
pub const VIRTUAL_KEYBOARD_SMART_VISIBILITY_ENABLED: &str =
    "ui.virtual_keyboard_smart_visibility_enabled";

/// A boolean pref of whether to show mobile data first-use warning notification.
/// Note: 3g in the name is for legacy reasons. The pref was added while only 3G
/// mobile data was supported.
pub const SHOW_MOBILE_DATA_NOTIFICATION: &str =
    "settings.internet.mobile.show_3g_promo_notification";

/// This setting controls what information is sent to the server to get
/// device location to resolve time zone outside of user session. Values must
/// match TimeZoneResolverManager::TimeZoneResolveMethod enum.
pub const RESOLVE_DEVICE_TIMEZONE_BY_GEOLOCATION_METHOD: &str =
    "settings.resolve_device_timezone_by_geolocation_method";

/// This setting controls what information is sent to the server to get
/// device location to resolve time zone in user session. Values must
/// match TimeZoneResolverManager::TimeZoneResolveMethod enum.
pub const RESOLVE_TIMEZONE_BY_GEOLOCATION_METHOD: &str =
    "settings.resolve_timezone_by_geolocation_method";

/// This setting is true when kResolveTimezoneByGeolocation value
/// has been migrated to kResolveTimezoneByGeolocationMethod.
pub const RESOLVE_TIMEZONE_BY_GEOLOCATION_MIGRATED_TO_METHOD: &str =
    "settings.resolve_timezone_by_geolocation_migrated_to_method";

/// This setting controls initial device timezone that is used before user
/// session started. It is controlled by device owner.
pub const SIGNIN_SCREEN_TIMEZONE: &str = "settings.signin_screen_timezone";

/// This is policy-controlled preference.
/// It has values defined in policy enum
/// SystemTimezoneAutomaticDetectionProto_AutomaticTimezoneDetectionType;
pub const SYSTEM_TIMEZONE_AUTOMATIC_DETECTION_POLICY: &str =
    "settings.resolve_device_timezone_by_geolocation_policy";

/// A boolean pref set to true if time should be displayed in 24-hour clock.
pub const USE24_HOUR_CLOCK: &str = "settings.clock.use_24hour_clock";

/// A string pref containing Timezone ID for this user.
pub const USER_TIMEZONE: &str = "settings.timezone";

/// Integer pref used by the metrics::DailyEvent owned by
/// ash::PowerMetricsReporter.
pub const POWER_METRICS_DAILY_SAMPLE: &str = "power.metrics.daily_sample";

/// Dictionary specifying a pre-set list of Kerberos accounts.
/// Tied to KerberosAccounts policy.
pub const KERBEROS_ACCOUNTS: &str = "kerberos.accounts";

/// Used by KerberosCredentialsManager to remember which account is currently
/// active (empty if none) and to determine whether to wake up the Kerberos
/// daemon on session startup.
pub const KERBEROS_ACTIVE_PRINCIPAL_NAME: &str = "kerberos.active_principal_name";

/// Boolean whether users may add new Kerberos accounts.
/// Tied to KerberosAddAccountsAllowed policy.
pub const KERBEROS_ADD_ACCOUNTS_ALLOWED: &str = "kerberos.add_accounts_allowed";

/// Used by KerberosAccountsHandler to prefill kerberos krb5 config for
/// manually creating new tickets.
/// Tied to KerberosCustomPrefilledConfig policy.
pub const KERBEROS_CUSTOM_PREFILLED_CONFIG: &str = "kerberos.custom_prefilled_config";

/// Used by KerberosAccountsHandler to prefill kerberos domain in
/// username field of "Add a ticket" UI window.
/// Tied to KerberosDomainAutocomplete policy.
pub const KERBEROS_DOMAIN_AUTOCOMPLETE: &str = "kerberos.domain_autocomplete";

/// Boolean whether Kerberos functionality is enabled.
pub const KERBEROS_ENABLED: &str = "kerberos.enabled";

/// Boolean whether Kerberos daemon supports remembering passwords.
/// Tied to KerberosRememberPasswordEnabled policy.
pub const KERBEROS_REMEMBER_PASSWORD_ENABLED: &str = "kerberos.remember_password_enabled";

/// Used by KerberosAccountsHandler to decide if the custom default configuration
/// should be prefilled.
/// Tied to KerberosUseCustomPrefilledConfig policy.
pub const KERBEROS_USE_CUSTOM_PREFILLED_CONFIG: &str = "kerberos.use_custom_prefilled_config";

pub const REQUIRED_CLIENT_CERTIFICATE_FOR_USER: &str = "required_client_certificate_for_user";

pub const REQUIRED_CLIENT_CERTIFICATE_FOR_DEVICE: &str = "required_client_certificate_for_device";

pub const CERTIFICATE_PROVISIONING_STATE_FOR_USER: &str = "cert_provisioning_user_state";

pub const CERTIFICATE_PROVISIONING_STATE_FOR_DEVICE: &str = "cert_provisioning_device_state";

/// A list of `{pattern, filter}` dictionaries specifying URL patterns and
/// certificate filters for which ChromeOS automatically selects a device-wide
/// client certificate during system network requests. Mapped from the
/// `DeviceSystemNetworkRequestsAutoSelectCertificateForUrls` device policy.
pub const DEVICE_SYSTEM_NETWORK_REQUESTS_AUTO_SELECT_CERTIFICATE_FOR_URLS: &str =
    "ash.device_system_network_requests_auto_select_certificate_for_urls";

/// A boolean preference that will be registered in local_state prefs to track
/// migration of permissions on device-wide key pairs and will be registered in
/// Profile prefs to track migration of permissions on user-owned key pairs.
pub const KEY_PERMISSIONS_ONE_TIME_MIGRATION_DONE: &str = "key_permissions_one_time_migration_done";

/// A dictionary pref mapping public keys that identify platform keys to its
/// properties like whether it's meant for corporate usage.
pub const PLATFORM_KEYS: &str = "platform_keys";

/// Boolean pref indicating whether the user has previously dismissed the
/// one-time notification indicating the need for a cleanup powerwash after TPM
/// firmware update that didn't flush the TPM SRK.
pub const TPM_FIRMWARE_UPDATE_CLEANUP_DISMISSED: &str = "tpm_firmware_update.cleanup_dismissed";

/// Boolean pref indicating whether the notification informing the user that an
/// auto-update that will clear all the user data at next reboot was shown.
pub const TPM_UPDATE_ON_NEXT_REBOOT_NOTIFICATION_SHOWN: &str =
    "tpm_auto_update.update_on_reboot_notification_shown";

/// Int64 pref indicating the time in microseconds since Windows epoch
/// (1601-01-01 00:00:00 UTC) when the notification informing the user about a
/// planned TPM update that will clear all user data was shown. If the
/// notification was not yet shown the pref holds the value Time::Min().
pub const TPM_UPDATE_PLANNED_NOTIFICATION_SHOWN_TIME: &str =
    "tpm_auto_update.planned_notification_shown_time";

/// A boolean preference that is registered in user prefs to tracks that at least
/// one PKCS#12 certificate+key pair was dual written into NSS software-backed
/// slot and Chaps. This is a part of the experiment to import PKCS#12 files into
/// Chaps user slot instead of NSS and if the copy from Chaps will not work this
/// preference will be used to decide when a clean up is needed to delete
/// non-working certificates+keys.
pub const NSS_CHAPS_DUAL_WRITTEN_CERTS_EXIST: &str = "nss_chaps_dual_written_certs_exist";

/// Device identifier used by CryptAuth stored in local state. This ID is
/// combined with a user ID before being registered with the CryptAuth server,
/// so it can't correlate users on the same device.
/// Note: This constant was previously specific to EasyUnlock, so the string
///       constant contains "easy_unlock".
pub const CRYPT_AUTH_DEVICE_ID: &str = "easy_unlock.device_id";

/// The most recently retrieved Instance ID and Instance ID token for the app ID,
/// "com.google.chrome.cryptauth", used by the CryptAuth client. These prefs are
/// used to track how often (if ever) the Instance ID and Instance ID token
/// rotate because CryptAuth assumes the Instance ID is static.
pub const CRYPT_AUTH_INSTANCE_ID: &str = "cryptauth.instance_id";

pub const CRYPT_AUTH_INSTANCE_ID_TOKEN: &str = "cryptauth.instance_id_token";

/// The RLZ brand code, if enabled.
pub const RLZ_BRAND: &str = "rlz.brand";

/// Whether RLZ pings are disabled.
pub const RLZ_DISABLED: &str = "rlz.disabled";

/// Dictionary indicating current network bandwidth throttling settings.
/// Contains a boolean (is throttling enabled) and two integers (upload rate
/// and download rate in kbits/s to throttle to)
pub const NETWORK_THROTTLING_ENABLED: &str = "net.throttling_enabled";

/// String user profile pref that contains the host and port of the local
/// proxy which tunnels user traffic, in the format <address>:<proxy>. Only set
/// when System-proxy and ARC++ are enabled by policy.
pub const SYSTEM_PROXY_USER_TRAFFIC_HOST_AND_PORT: &str = "system_proxy.user_traffic_host_and_port";

/// Whether the user can remove OneDrive.
pub const ALLOW_USER_TO_REMOVE_ODFS: &str = "allow_user_to_remove_odfs";

/// Map of default tasks, associated by MIME type.
pub const DEFAULT_TASKS_BY_MIME_TYPE: &str = "filebrowser.tasks.default_by_mime_type";

/// Map of default tasks, associated by file suffix.
pub const DEFAULT_TASKS_BY_SUFFIX: &str = "filebrowser.tasks.default_by_suffix";

/// Maps file extensions to handlers according to the
/// DefaultHandlersForFileExtensions policy.
pub const DEFAULT_HANDLERS_FOR_FILE_EXTENSIONS: &str =
    "filebrowser.default_handlers_for_file_extensions";

/// Pref that contains the value of the default location/volume that the user
/// should see in the Files App. Normally this is MyFiles. If
/// LocalUserFilesAllowed is False, this might be Google Drive or OneDrive,
/// depending on the value of the DownloadDirectory policy.
pub const FILES_APP_DEFAULT_LOCATION: &str = "filebrowser.default_location";

/// List of mounted file systems via the File System Provider API. Used to
/// restore them after a reboot.
pub const FILE_SYSTEM_PROVIDER_MOUNTED: &str = "file_system_provider.mounted";

/// Pref that contains the value of the GoogleWorkspaceCloudUpload policy.
pub const GOOGLE_WORKSPACE_CLOUD_UPLOAD: &str = "filebrowser.office.google_workspace_cloud_upload";

/// A boolean pref which turns on Advanced Filesystem
/// (USB support, SD card, etc).
pub const LABS_ADVANCED_FILESYSTEM_ENABLED: &str = "settings.labs.advanced_filesystem";

/// Pref that contains the value of the LocalUserFilesAllowed policy.
pub const LOCAL_USER_FILES_ALLOWED: &str = "filebrowser.local_user_files_allowed";

/// Pref that contains the value of the LocalUserFilesMigrationDestination
/// policy.
pub const LOCAL_USER_FILES_MIGRATION_DESTINATION: &str =
    "filebrowser.local_user_files_migration_destination";

/// Whether M365 has been already been set as default to open supported links.
pub const M365_SUPPORTED_LINK_DEFAULT_SET: &str = "filebrowser.m365_supported_link_default_set";

/// Pref that contains the value of the MicrosoftOfficeCloudUpload policy.
pub const MICROSOFT_OFFICE_CLOUD_UPLOAD: &str = "filebrowser.office.microsoft_office_cloud_upload";

/// Pref that contains the value of the MicrosoftOneDriveAccountRestrictions
/// policy.
pub const MICROSOFT_ONE_DRIVE_ACCOUNT_RESTRICTIONS: &str =
    "filebrowser.office.microsoft_one_drive_account_restrictions";

/// Pref that contains the value of the MicrosoftOneDriveMount policy.
pub const MICROSOFT_ONE_DRIVE_MOUNT: &str = "filebrowser.office.microsoft_one_drive_mount";

/// URL path string of the most recently used SMB NetworkFileShare path.
pub const MOST_RECENTLY_USED_NETWORK_FILE_SHARE_URL: &str =
    "network_file_shares.most_recently_used_url";

/// Boolean pref indicating whether the NetBios Name Query Request Protocol is
/// used for discovering shares on the user's network by the Network File
/// Shares for Chrome OS feature.
pub const NET_BIOS_SHARE_DISCOVERY_ENABLED: &str = "network_file_shares.netbios_discovery.enabled";

/// Boolean pref indicating whether a user is allowed to use the Network File
/// Shares for Chrome OS feature.
pub const NETWORK_FILE_SHARES_ALLOWED: &str = "network_file_shares.allowed";

/// List of preconfigured network file shares.
pub const NETWORK_FILE_SHARES_PRECONFIGURED_SHARES: &str =
    "network_file_shares.preconfigured_shares";

/// List of network files shares added by the user.
pub const NETWORK_FILE_SHARES_SAVED_SHARES: &str = "network_file_shares.saved_shares";

/// Boolean pref indicating whether the NTLM authentication protocol should be
/// enabled when mounting an SMB share with a user credential by the Network File
/// Shares for Chrome OS feature.
pub const NTLM_SHARE_AUTHENTICATION_ENABLED: &str =
    "network_file_shares.ntlm_share_authentication.enabled";

/// Whether we should always move office files to Google Drive without prompting
/// the user first.
pub const OFFICE_FILES_ALWAYS_MOVE_TO_DRIVE: &str = "filebrowser.office.always_move_to_drive";

pub const OFFICE_FILES_ALWAYS_MOVE_TO_DRIVE_SYNCABLE: &str =
    "filebrowser.office.always_move_to_drive_syncable";

/// Whether we should always move office files to OneDrive without prompting the
/// user first.
pub const OFFICE_FILES_ALWAYS_MOVE_TO_ONE_DRIVE: &str =
    "filebrowser.office.always_move_to_onedrive";

pub const OFFICE_FILES_ALWAYS_MOVE_TO_ONE_DRIVE_SYNCABLE: &str =
    "filebrowser.office.always_move_to_onedrive_syncable";

/// The timestamp of the latest office file automatically moved to OneDrive.
pub const OFFICE_FILE_MOVED_TO_ONE_DRIVE: &str = "filebrowser.office.file_moved_one_drive";

/// The timestamp of the latest office file automatically moved to Google Drive.
pub const OFFICE_FILE_MOVED_TO_GOOGLE_DRIVE: &str = "filebrowser.office.file_moved_google_drive";

/// Whether the move confirmation dialog has been shown before for uploading
/// cloud files to Drive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_CLOUD_TO_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_cloud_to_drive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_CLOUD_TO_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_cloud_to_drive_syncable";

/// Whether the move confirmation dialog has been shown before for uploading
/// cloud files to OneDrive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_CLOUD_TO_ONE_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_cloud_to_onedrive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_CLOUD_TO_ONE_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_cloud_to_onedrive_syncable";

/// Whether the move confirmation dialog has been shown before for Google Drive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_drive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_drive_syncable";

/// Whether the move confirmation dialog has been shown before for uploading
/// local files to Drive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_LOCAL_TO_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_local_to_drive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_LOCAL_TO_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_local_to_drive_syncable";

/// Whether the move confirmation dialog has been shown before for uploading
/// local files to OneDrive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_LOCAL_TO_ONE_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_local_to_onedrive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_LOCAL_TO_ONE_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_local_to_onedrive_syncable";

/// Whether the move confirmation dialog has been shown before for OneDrive.
pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_ONE_DRIVE: &str =
    "filebrowser.office.move_confirmation_shown_for_onedrive";

pub const OFFICE_MOVE_CONFIRMATION_SHOWN_FOR_ONE_DRIVE_SYNCABLE: &str =
    "filebrowser.office.move_confirmation_shown_for_onedrive_syncable";

pub const POLICY_PINNED_LAUNCHER_APPS: &str = "policy_pinned_launcher_apps";

/// Keeps names of rolled default pin layouts for shelf in order not to apply
/// this twice. Names are separated by comma.
pub const SHELF_DEFAULT_PIN_LAYOUT_ROLLS: &str = "shelf_default_pin_layout_rolls";

/// Same as kShelfDefaultPinLayoutRolls, but for tablet form factor devices.
pub const SHELF_DEFAULT_PIN_LAYOUT_ROLLS_FOR_TABLET_FORM_FACTOR: &str =
    "shelf_default_pin_layout_rolls_for_tablet_form_factor";

/// Keeps track of whether the Gemini app was pinned to shelf as a default app,
/// to prevent applying the default pin twice (after the user unpins the app).
/// NOTE: The Gemini app was previously referred to as the container app.
pub const SHELF_GEMINI_APP_PIN_ROLLS: &str = "shelf_container_app_pin_layout_rolls";

/// Keeps track of whether the Mall app was pinned to shelf as a default app,
/// to prevent applying the default pin twice (after the user unpins the app).
pub const SHELF_MALL_APP_PIN_ROLLS: &str = "shelf_mall_app_pin_layout_rolls";

/// Keeps track of whether the NotebookLM app was pinned to shelf as a default
/// app, to prevent applying the default pin twice (after the user unpins the
/// app).
pub const SHELF_NOTEBOOK_LM_APP_PIN_ROLLS: &str = "shelf_notebook_lm_app_pin_layout_rolls";

/// Deprecated (crbug.com/998983) in favor of kEndOfLifeDate.
/// An integer pref. Holds one of several values:
/// 0: Supported. Device is in supported state.
/// 1: Security Only. Device is in Security-Only update (after initial 5 years).
/// 2: EOL. Device is End of Life(No more updates expected).
/// This value needs to be consistent with EndOfLifeStatus enum.
pub const EOL_STATUS: &str = "eol_status";

/// A Time pref.  Holds the last used Eol Date and is compared to the latest Eol
/// Date received to make changes to Eol notifications accordingly.
pub const END_OF_LIFE_DATE: &str = "eol_date";

/// Boolean pref indicating that the first warning End Of Life month and year
/// notification was dismissed by the user.
pub const FIRST_EOL_WARNING_DISMISSED: &str = "first_eol_warning_dismissed";

/// Boolean pref indicating that the second warning End Of Life month and year
/// notification was dismissed by the user.
pub const SECOND_EOL_WARNING_DISMISSED: &str = "second_eol_warning_dismissed";

/// Boolean pref indicating that the End Of Life final update notification was
/// dismissed by the user.
pub const EOL_NOTIFICATION_DISMISSED: &str = "eol_notification_dismissed";

pub const CONSUMER_AUTO_UPDATE_TOGGLE: &str = "settings.consumer_auto_update_toggle";

/// Amount of times the release notes suggestion chip should be
/// shown before it disappears.
pub const RELEASE_NOTES_SUGGESTION_CHIP_TIMES_LEFT_TO_SHOW: &str =
    "times_left_to_show_release_notes_suggestion_chip";

/// A string pref that contains version where "What's new" promo was shown.
pub const CHROME_OS_RELEASE_NOTES_VERSION: &str = "settings.release_notes.version";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the most recent Audio survey cycle.
pub const HATS_AUDIO_SURVEY_CYCLE_END_TS: &str = "hats_audio_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the Audio survey
pub const HATS_AUDIO_DEVICE_IS_SELECTED: &str = "hats_audio_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the Battery life experience survey.
pub const HATS_BATTERY_LIFE_CYCLE_END_TS: &str = "hats_battery_life_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the HaTS Battery
/// life experience survey.
pub const HATS_BATTERY_LIFE_IS_SELECTED: &str = "hats_battery_life_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the most recent Bluetooth Audio survey cycle.
pub const HATS_BLUETOOTH_AUDIO_SURVEY_CYCLE_END_TS: &str =
    "hats_bluetooth_audio_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the Bluetooth Audio
/// survey
pub const HATS_BLUETOOTH_AUDIO_DEVICE_IS_SELECTED: &str = "hats_bluetooth_audio_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the most recent Camera App survey cycle.
pub const HATS_CAMERA_APP_SURVEY_CYCLE_END_TS: &str = "hats_camera_app_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the Camera App
/// survey.
pub const HATS_CAMERA_APP_DEVICE_IS_SELECTED: &str = "hats_camera_app_device_is_selected";

/// A boolean pref. Indicates if the device is selected for HaTS in the current
/// survey cycle (general survey).
pub const HATS_DEVICE_IS_SELECTED: &str = "hats_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicated the end of the most recent general camera survey cycle.
pub const HATS_GENERAL_CAMERA_SURVEY_CYCLE_END_TS: &str = "hats_general_camera_cycle_end_timestamp";

/// A boolean pref. Indicated if the device is selected for the general camera
/// survey.
pub const HATS_GENERAL_CAMERA_IS_SELECTED: &str = "hats_general_camera_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicated the end of the most recent prioritized general camera survey cycle.
pub const HATS_GENERAL_CAMERA_PRIORITIZED_SURVEY_CYCLE_END_TS: &str =
    "hats_general_camera_prioritized_cycle_end_timestamp";

/// A boolean pref. Indicated if the device is selected for the prioritized
/// general camera survey.
pub const HATS_GENERAL_CAMERA_PRIORITIZED_IS_SELECTED: &str =
    "hats_general_camera_prioritized_is_selected";

/// An base::Time pref. This is the timestamp that indicates the end of the
/// most recent prioritized general camera survey.
pub const HATS_GENERAL_CAMERA_PRIORITIZED_LAST_INTERACTION_TIMESTAMP: &str =
    "hats_general_camera_prioritized_last_interaction_timestamp";

/// An int64 pref. This is a timestamp, microseconds after epoch, of the most
/// recent time the profile took or dismissed HaTS (happiness-tracking) survey.
pub const HATS_LAST_INTERACTION_TIMESTAMP: &str = "hats_last_interaction_timestamp";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the HaTS Performance survey
pub const HATS_PERFORMANCE_SURVEY_CYCLE_END_TS: &str = "hats_performance_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the HaTS Performance
/// survey
pub const HATS_PERFORMANCE_DEVICE_IS_SELECTED: &str = "hats_performance_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the Peripherals experience survey.
pub const HATS_PERIPHERALS_CYCLE_END_TS: &str = "hats_peripherals_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the HaTS Peripherals
/// experience survey.
pub const HATS_PERIPHERALS_IS_SELECTED: &str = "hats_peripherals_is_selected";

/// An int64 pref. This is a timestamp, microseconds after epoch, of the most
/// recent time the profile took or dismissed prioritized HaTS survey.
pub const HATS_PRIORITIZED_LAST_INTERACTION_TIMESTAMP: &str =
    "hats_prioritized_last_interaction_timestamp";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the Stability survey
pub const HATS_STABILITY_SURVEY_CYCLE_END_TS: &str = "hats_stability_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the HaTS Stability
/// survey
pub const HATS_STABILITY_DEVICE_IS_SELECTED: &str = "hats_stability_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the slow and laggy deep dive HaTS survey.
pub const HATS_SLOW_AND_LAGGY_DEEP_DIVE_SURVEY_CYCLE_END_TS: &str =
    "hats_slow_and_laggy_deep_dive_cycle_end_timestamp";

/// A boolean pref. Indicates if the device is selected for the slow and laggy
/// deep dive HaTS survey.
pub const HATS_SLOW_AND_LAGGY_DEEP_DIVE_SURVEY_IS_SELECTED: &str =
    "hats_slow_and_laggy_deep_dive_device_is_selected";

/// An int64 pref. This is the timestamp, microseconds after epoch, that
/// indicates the end of the most recent survey cycle (general survey).
pub const HATS_SURVEY_CYCLE_END_TIMESTAMP: &str = "hats_survey_cycle_end_timestamp";

/// The list of extensions allowed to skip discovery and scan confirmation
/// dialogs when using the chrome.documentScan API.
pub const DOCUMENT_SCAN_API_TRUSTED_EXTENSIONS: &str =
    "document_scan.document_scan_api_trusted_extensions";

/// Boolean flag which represents whether the user's print job history can be
/// deleted.
pub const DELETE_PRINT_JOB_HISTORY_ALLOWED: &str = "printing.delete_print_job_history_allowed";

/// The list of extensions allowed to skip print job confirmation dialog when
/// they use the chrome.printing.submitJob() function. Note that this used to be
/// `kPrintingAPIExtensionsWhitelist`, hence the difference between the variable
/// name and the string value.
pub const PRINTING_API_EXTENSIONS_ALLOWLIST: &str = "printing.printing_api_extensions_whitelist";

/// A pref holding the list of allowed printing color mode as a bitmask composed
/// of |printing::ColorModeRestriction| values. 0 is no restriction.
pub const PRINTING_ALLOWED_COLOR_MODES: &str = "printing.allowed_color_modes";

/// A pref holding the list of allowed printing duplex mode as a bitmask composed
/// of |printing::DuplexModeRestriction| values. 0 is no restriction.
pub const PRINTING_ALLOWED_DUPLEX_MODES: &str = "printing.allowed_duplex_modes";

/// A pref holding the allowed PIN printing modes.
pub const PRINTING_ALLOWED_PIN_MODES: &str = "printing.allowed_pin_modes";

/// A pref holding the default color mode.
pub const PRINTING_COLOR_DEFAULT: &str = "printing.color_default";

/// A pref holding the default duplex mode.
pub const PRINTING_DUPLEX_DEFAULT: &str = "printing.duplex_default";

/// Indicates how many sheets is allowed to use for a single print job.
pub const PRINTING_MAX_SHEETS_ALLOWED: &str = "printing.max_sheets_allowed";

/// A pref holding the default PIN mode.
pub const PRINTING_PIN_DEFAULT: &str = "printing.pin_default";

/// Boolean flag which represents whether username and filename should be sent
/// to print server.
pub const PRINTING_SEND_USERNAME_AND_FILENAME_ENABLED: &str =
    "printing.send_username_and_filename_enabled";

/// Indicates how long print jobs metadata is stored on the device, in days.
pub const PRINT_JOB_HISTORY_EXPIRATION_PERIOD: &str =
    "printing.print_job_history_expiration_period";

/// List of print servers ids that are allowed in the device policy. List of
/// strings.
pub const DEVICE_EXTERNAL_PRINT_SERVERS_ALLOWLIST: &str =
    "native_printing.device_external_print_servers_allowlist";

/// List of print servers ids that are allowed in the user policy. List of
/// strings. Note that this used to be `kExternalPrintServersWhitelist`, hence
/// the difference between the variable name and the string value.
pub const EXTERNAL_PRINT_SERVERS_ALLOWLIST: &str =
    "native_printing.external_print_servers_whitelist";

/// List of printers configured by policy.
pub const RECOMMENDED_PRINTERS: &str = "native_printing.recommended_printers";

/// Enum designating the type of restrictions bulk printers are using.
pub const RECOMMENDED_PRINTERS_ACCESS_MODE: &str =
    "native_printing.recommended_printers_access_mode";

/// List of printer ids that are allowed.  List of strings. Note that this
/// used to be `kRecommendedNativePrintersWhitelist`, hence the difference
/// between the variable name and the string value.
pub const RECOMMENDED_PRINTERS_ALLOWLIST: &str = "native_printing.recommended_printers_whitelist";

/// List of printer ids which are explicitly disallowed.  List of strings. Note
/// that this used to be `kRecommendedPrintersBlacklist`, hence the difference
/// between the variable name and the string value.
pub const RECOMMENDED_PRINTERS_BLOCKLIST: &str = "native_printing.recommended_printers_blacklist";

/// A Boolean flag which represents whether or not users are allowed to configure
/// and use their own printers.
pub const USER_PRINTERS_ALLOWED: &str = "native_printing.user_native_printers_allowed";

/// A boolean representing whether the user has revoked their consent
/// for UMA at least one time in the lifetime of the device.
///
/// If the value is true, the user has revoked consent for recording their
/// metrics at least once in the device's lifetime AND has made a change to
/// Settings when the consent was revoked. This is the final value of this pref,
/// ie. once the pref is set to true, the value will never change again. Even if
/// the user grants consent again, we will not record their metric in the
/// histogram
/// "ChromeOS.Settings.NumUniqueSettingsChanged.DeviceLifetime2.{Time}".
pub const HAS_EVER_REVOKED_METRICS_CONSENT: &str = "settings.has_ever_revoked_metrics_consent";

/// A boolean representing whether the user has changed a unique Setting after at
/// least 7 days have passed since the user completed OOBE.
pub const HAS_RESET_FIRST7_DAYS_SETTINGS_USED_COUNT: &str =
    "settings.has_reset_first_seven_days_settings_used_count";

/// A dictionary storing the string representation of
/// chromeos::settings::mojom::Setting IDs for the unique OS Settings changed.
/// Implicitly stores the total count of the unique OS Settings changed by each
/// user per device.
/// Key:string = the int equivalent of the Settings enum
///      chromeos::settings::mojom::Setting casted to string. Need to cast to
///      string since the keys in a dictionary can only be strings.
/// Value:int = constant number 1. It signifies whether that particular Settings
///      has been used by the user during the device's lifetime.
pub const TOTAL_UNIQUE_OS_SETTINGS_CHANGED: &str = "settings.total_unique_os_settings_changed";

/// Dictionary preference that maps language to default voice name preferences
/// for the users's text-to-speech settings. For example, this might map
/// 'en-US' to 'Chrome OS US English'.
pub const TEXT_TO_SPEECH_LANG_TO_VOICE_NAME: &str = "settings.tts.lang_to_voice_name";

/// Double preference that controls the default text-to-speech voice rate,
/// where 1.0 is an unchanged rate, and for example, 0.5 is half as fast,
/// and 2.0 is twice as fast.
pub const TEXT_TO_SPEECH_RATE: &str = "settings.tts.speech_rate";

/// Double preference that controls the default text-to-speech voice pitch,
/// where 1.0 is unchanged, and for example 0.5 is lower, and 2.0 is
/// higher-pitched.
pub const TEXT_TO_SPEECH_PITCH: &str = "settings.tts.speech_pitch";

/// Double preference that controls the default text-to-speech voice volume
/// relative to the system volume, where lower than 1.0 is quieter than the
/// system volume, and higher than 1.0 is louder.
pub const TEXT_TO_SPEECH_VOLUME: &str = "settings.tts.speech_volume";

/// Whether to automatically start the enterprise enrollment step during OOBE.
pub const DEVICE_ENROLLMENT_AUTO_START: &str = "enrollment.auto_start";

/// Whether the user may exit enrollment.
pub const DEVICE_ENROLLMENT_CAN_EXIT: &str = "enrollment.can_exit";

/// Device requisition for enterprise enrollment.
pub const DEVICE_ENROLLMENT_REQUISITION: &str = "enrollment.device_requisition";

/// Sub organization for enterprise enrollment.
pub const DEVICE_ENROLLMENT_SUB_ORGANIZATION: &str = "enrollment.sub_organization";

/// A boolean pref of the device registered flag (second part after first login).
pub const DEVICE_REGISTERED: &str = "DeviceRegistered";

/// An integer pref. Its valid values are defined in
/// enterprise_management::DeviceRegisterRequest::PsmExecutionResult enum which
/// indicates all possible PSM execution results in the Chrome OS enrollment
/// flow.
pub const ENROLLMENT_PSM_RESULT: &str = "EnrollmentPsmResult";

/// An int64 pref to record the timestamp of PSM retrieving the device's
/// determination successfully in the Chrome OS enrollment flow.
pub const ENROLLMENT_PSM_DETERMINATION_TIME: &str = "EnrollmentPsmDeterminationTime";

/// Boolean pref to signal corrupted enrollment to force the device through
/// enrollment recovery flow upon next boot.
pub const ENROLLMENT_RECOVERY_REQUIRED: &str = "EnrollmentRecoveryRequired";

/// String pref with the data about the OS version and browser version at the
/// time of enrollment. The format is established by release management team.
/// The Chrome OS version format is
/// [Milestone.]TIP_BUILD.BRANCH_BUILD.BRANCH_BRANCH_BUILD.
/// Example: 15711.0.0
/// For browser version the format is MAJOR.MINOR.BRANCH.BUILD.
/// Example: 122.0.6252.0
pub const ENROLLMENT_VERSION_OS: &str = "EnrollmentVersionOS";

pub const ENROLLMENT_VERSION_BROWSER: &str = "EnrollmentVersionBrowser";

/// The local state pref that stores device activity times before reporting
/// them to the policy server.
pub const DEVICE_ACTIVITY_TIMES: &str = "device_status.activity_times";

/// A pref that stores user app activity times before reporting them to the
/// policy server.
pub const APP_ACTIVITY_TIMES: &str = "device_status.app_activity_times";

/// A pref that stores user activity times before reporting them to the policy
/// server.
pub const USER_ACTIVITY_TIMES: &str = "consumer_device_status.activity_times";

/// Amount of screen time that a child user has used in the current day.
pub const CHILD_SCREEN_TIME_MILLISECONDS: &str = "child_screen_time";

/// TimeDelta pref to record the accumulated Chrome browser app usage for family
/// user metrics.
pub const FAMILY_USER_METRICS_CHROME_BROWSER_ENGAGEMENT_DURATION: &str =
    "family_user.metrics.chrome_browser_engagement_duration";

/// Integer pref to record the day id (number of days since origin of time) when
/// family user metrics were last recorded.
pub const FAMILY_USER_METRICS_DAY_ID: &str = "family_user.metrics.day_id";

/// TimeDelta pref to record the accumulated user session duration for family
/// user metrics.
pub const FAMILY_USER_METRICS_SESSION_ENGAGEMENT_DURATION: &str =
    "family_user.metrics.session_engagement_duration";

/// Dictionary pref containing the configuration used to verify Parent Access
/// Code. The data is sent through the ParentAccessCodeConfig policy, which is
/// set for child users only, and kept on the known user storage.
pub const KNOWN_USER_PARENT_ACCESS_CODE_CONFIG: &str = "child_user.parent_access_code.config";

/// Last time that the kChildScreenTimeMilliseconds pref was reset.
pub const LAST_CHILD_SCREEN_TIME_RESET: &str = "last_child_screen_time_reset";

/// Last time the kChildScreenTimeMilliseconds was saved.
pub const LAST_CHILD_SCREEN_TIME_SAVED: &str = "last_child_screen_time_saved";

/// Dictionary pref containing configuration used to verify Parent Access Code.
/// Controlled by ParentAccessCodeConfig policy.
pub const PARENT_ACCESS_CODE_CONFIG: &str = "child_user.parent_access_code.config";

/// Dictionary pref containing the allowed urls, schemes and applications
/// that would not be blocked by per app time limits.
pub const PER_APP_TIME_LIMITS_ALLOWLIST_POLICY: &str = "child_user.per_app_time_limits.allowlist";

/// List pref containing app activity and state for each application.
pub const PER_APP_TIME_LIMITS_APP_ACTIVITIES: &str =
    "child_user.per_app_time_limits.app_activities";

/// Int64 to specify the last timestamp the AppActivityRegistry was reset.
pub const PER_APP_TIME_LIMITS_LAST_RESET_TIME: &str =
    "child_user.per_app_time_limits.last_reset_time";

/// Int64 to specify the last timestamp the app activity has been successfully
/// reported.
pub const PER_APP_TIME_LIMITS_LAST_SUCCESSFUL_REPORT_TIME: &str =
    "child_user.per_app_time_limits.last_successful_report_time";

/// Int64 to specify the latest AppLimit update timestamp from.
pub const PER_APP_TIME_LIMITS_LATEST_LIMIT_UPDATE_TIME: &str =
    "child_user.per_app_time_limits.latest_limit_update_time";

/// Dictionary pref containing the per-app time limits configuration for
/// child user. Controlled by PerAppTimeLimits policy.
pub const PER_APP_TIME_LIMITS_POLICY: &str = "child_user.per_app_time_limits.policy";

/// Last state of the screen time limit.
pub const SCREEN_TIME_LAST_STATE: &str = "screen_time.last_state";

/// A dictionary containing the latest Time Limits override authorized by parent
/// access code.
pub const TIME_LIMIT_LOCAL_OVERRIDE: &str = "screen_time.local_override";

/// A dictionary preference holding the usage time limit definitions for a user.
pub const USAGE_TIME_LIMIT: &str = "screen_time.limit";

/// A boolean pref which determines whether a remote admin can start a CRD
/// connection through the 'start crd session' remote command when no local user
/// is present at the device.
pub const DEVICE_ALLOW_ENTERPRISE_REMOTE_ACCESS_CONNECTIONS: &str =
    "device_allow_enterprise_remote_access_connections";

/// String containing last RSU (Remote service unlock) lookup key uploaded.
/// Empty until first upload.
pub const LAST_RSU_DEVICE_ID_UPLOADED: &str = "rsu.last_rsu_device_id_uploaded";

/// A boolean pref which determines whether a remote admin can start a CRD
/// connection through the 'start crd session' remote command.
pub const REMOTE_ACCESS_HOST_ALLOW_ENTERPRISE_REMOTE_SUPPORT_CONNECTIONS: &str =
    "enterprise_remote_support_connections_allowed";

/// A boolean to store that an admin user accessed the host device remotely when
/// no user was present at the device. This boolean enables the device to display
/// a notification to the local user when the session was terminated.
pub const REMOTE_ADMIN_WAS_PRESENT: &str = "remote_admin_was_present";

/// Whether we received the remove users remote command, and hence should proceed
/// with removing the users while at the login screen.
pub const REMOVE_USERS_REMOTE_COMMAND: &str = "remove_users_remote_command";

/// The state of the SkyVault migration of local files to the cloud.
pub const SKY_VAULT_MIGRATION_STATE: &str = "skyvault.migration_state";

/// The number of times SkyVault migration was retried after some upload errors.
pub const SKY_VAULT_MIGRATION_RETRY_COUNT: &str = "skyvault.migration_retry_count";

/// The time at which the SkyVault local files upload or deletion is scheduled to
/// start.
pub const SKY_VAULT_MIGRATION_SCHEDULED_START_TIME: &str =
    "skyvault.migration_scheduled_start_time";

/// The time at which the SkyVault local files upload actually started.
pub const SKY_VAULT_MIGRATION_START_TIME: &str = "skyvault.migration_start_time";

/// Customized wallpaper URL, which is already downloaded and scaled.
/// The URL from this preference must never be fetched. It is compared to the
/// URL from customization document to check if wallpaper URL has changed
/// since wallpaper was cached.
pub const CUSTOMIZATION_DEFAULT_WALLPAPER_URL: &str = "customization.default_wallpaper_url";

/// A string pref that contains either a Chrome app ID (see
/// extensions::ExtensionId) or an Android package name (using Java package
/// naming conventions) of the preferred note-taking app. An empty value
/// indicates that the user hasn't selected an app yet.
pub const NOTE_TAKING_APP_ID: &str = "settings.note_taking_app_id";

/// Boolean pref to control whether to enable Lens integration with media app
pub const MEDIA_APP_LENS_ENABLED: &str = "media_app.enable_lens";

/// A boolean specifying whether the Desk API is enabled for third party web
/// applications. If set to true, the Desk API bridge component extension will be
/// installed.
pub const DESK_API_THIRD_PARTY_ACCESS_ENABLED: &str = "desk_api.third_party_access_enabled";

/// A list of third party web application domains allowed to use the Desk API.
pub const DESK_API_THIRD_PARTY_ALLOWLIST: &str = "desk_api.third_party_allowlist";

/// A boolean specifying whether the insights extension is enabled. If set to
/// true, the CCaaS Chrome component extension will be installed.
pub const INSIGHTS_EXTENSION_ENABLED: &str = "insights_extension_enabled";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_the_cpp_strings() {
        assert_eq!(
            ASSISTIVE_INPUT_FEATURE_SETTINGS,
            "assistive_input_feature_settings"
        );
        assert_eq!(ORCA_ENABLED, "assistive_input.orca_enabled");
        assert_eq!(GOOGLE_CALENDAR_INTEGRATION_NAME, "GoogleCalendar");
        assert_eq!(MAHI_NUDGE_SHOWN_COUNT, "mahi.nudge_shown_count");
        assert_eq!(
            DISPLAY_POPULARITY_REV_NUMBER,
            "display_popularity.revision_number"
        );
        assert_eq!(
            SOFTWARE_SCANNING_ENABLED,
            "ash.nearby.software_scanning_enabled"
        );
    }

    #[test]
    fn values_are_not_empty() {
        let values = [
            ASSISTIVE_INPUT_FEATURE_SETTINGS,
            ORCA_ENABLED,
            MAHI_NUDGE_SHOWN_COUNT,
        ];
        assert!(values.iter().all(|value| !value.is_empty()));
    }
}
