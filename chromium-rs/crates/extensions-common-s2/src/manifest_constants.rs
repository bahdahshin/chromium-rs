// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/manifest_constants.h`: the keys, values and
//! error messages of extension manifests.
//!
//! The C++ names are kept, in SCREAMING_SNAKE_CASE (`kAboutPage` is
//! `ABOUT_PAGE`). The `char16_t` messages are ASCII, so the same text is
//! given as `&str`. Constants that C++ defines only with
//! `BUILDFLAG(IS_CHROMEOS)` are defined here on every platform.

/// Keys used in JSON representation of extensions.
pub mod manifest_keys {
    /// A list of keys that do not generate warnings when specified in the
    /// manifest, despite the fact that they are not recognized.
    pub const IGNORED_UNRECOGNIZED_KEYS: &[&str] = &["browser_specific_settings", "$schema"];

    pub const ABOUT_PAGE: &str = "about_page";
    pub const ACTION: &str = "action";
    pub const ACTION_DEFAULT_ICON: &str = "default_icon";
    pub const ACTION_DEFAULT_POPUP: &str = "default_popup";
    pub const ACTION_DEFAULT_STATE: &str = "default_state";
    pub const ACTION_DEFAULT_TITLE: &str = "default_title";
    pub const AGENT: &str = "agent";
    pub const APP: &str = "app";
    pub const AUTOMATION: &str = "automation";
    pub const BACK_FORWARD_CACHE: &str = "back_forward_cache";
    pub const BACKGROUND: &str = "background";
    pub const BACKGROUND_ALLOW_JS_ACCESS: &str = "background.allow_js_access";
    pub const BACKGROUND_ASYNC_LISTENER_REGISTRATION: &str =
        "background.async_listener_registration";
    pub const BACKGROUND_PAGE: &str = "background.page";
    pub const BACKGROUND_PERSISTENT: &str = "background.persistent";
    pub const BACKGROUND_SCRIPTS: &str = "background.scripts";
    pub const BACKGROUND_SERVICE_WORKER_SCRIPT: &str = "background.service_worker";
    pub const BACKGROUND_SERVICE_WORKER_TYPE: &str = "background.type";
    pub const BLUETOOTH: &str = "bluetooth";
    pub const BROWSER_ACTION: &str = "browser_action";
    pub const CHROME_OS_SYSTEM_EXTENSION: &str = "chromeos_system_extension";
    pub const COMMANDS: &str = "commands";
    pub const CONTENT_CAPABILITIES: &str = "content_capabilities";
    pub const CONTENT_SECURITY_POLICY: &str = "content_security_policy";
    pub const CONTENT_SECURITY_POLICY_EXTENSION_PAGES_PATH: &str =
        "content_security_policy.extension_pages";
    pub const CONTENT_SECURITY_POLICY_SANDBOXED_PAGES_PATH: &str =
        "content_security_policy.sandbox";
    pub const CONVERTED_FROM_USER_SCRIPT: &str = "converted_from_user_script";
    pub const CURRENT_LOCALE: &str = "current_locale";
    pub const DEFAULT_LOCALE: &str = "default_locale";
    pub const DESCRIPTION: &str = "description";
    pub const DEV_TOOLS_PAGE: &str = "devtools_page";
    pub const DIFFERENTIAL_FINGERPRINT: &str = "differential_fingerprint";
    pub const DISPLAY_IN_LAUNCHER: &str = "display_in_launcher";
    pub const DISPLAY_IN_NEW_TAB_PAGE: &str = "display_in_new_tab_page";
    pub const EXTERNALLY_CONNECTABLE: &str = "externally_connectable";
    pub const EVENT_RULES: &str = "event_rules";
    pub const FILE_ACCESS_LIST: &str = "file_access";
    pub const FILE_BROWSER_HANDLER_ID: &str = "id";
    pub const FILE_BROWSER_HANDLERS: &str = "file_browser_handlers";
    pub const FILE_FILTERS: &str = "file_filters";
    pub const FILE_HANDLER_EXTENSIONS: &str = "extensions";
    pub const FILE_HANDLER_INCLUDE_DIRECTORIES: &str = "include_directories";
    pub const FILE_HANDLER_TYPES: &str = "types";
    pub const FILE_HANDLER_VERB: &str = "verb";
    pub const FILE_HANDLERS: &str = "file_handlers";
    pub const GLOBAL: &str = "global";
    pub const HANDWRITING_LANGUAGE: &str = "handwriting_language";
    pub const HOMEPAGE_URL: &str = "homepage_url";
    pub const HOST_PERMISSIONS: &str = "host_permissions";
    pub const ICONS: &str = "icons";
    pub const ICON_VARIANTS: &str = "icon_variants";
    pub const ID: &str = "id";
    pub const IME_OPTIONS_PAGE: &str = "options_page";
    pub const INDICATOR: &str = "indicator";
    pub const INPUT_COMPONENTS: &str = "input_components";
    pub const INPUT_VIEW: &str = "input_view";
    pub const KEY: &str = "key";
    pub const KIOSK: &str = "kiosk";
    pub const KIOSK_ALWAYS_UPDATE: &str = "kiosk.always_update";
    pub const KIOSK_ENABLED: &str = "kiosk_enabled";
    pub const KIOSK_ONLY: &str = "kiosk_only";
    pub const KIOSK_MODE: &str = "kiosk_mode";
    pub const KIOSK_REQUIRED_PLATFORM_VERSION: &str = "kiosk.required_platform_version";
    pub const KIOSK_SECONDARY_APPS: &str = "kiosk_secondary_apps";
    pub const LANGUAGE: &str = "language";
    pub const LAUNCH: &str = "app.launch";
    pub const LAUNCH_CONTAINER: &str = "app.launch.container";
    pub const LAUNCH_HEIGHT: &str = "app.launch.height";
    pub const LAUNCH_LOCAL_PATH: &str = "app.launch.local_path";
    pub const LAUNCH_WEB_URL: &str = "app.launch.web_url";
    pub const LAUNCH_WIDTH: &str = "app.launch.width";
    pub const LAYOUTS: &str = "layouts";
    pub const LINKED_APP_ICONS: &str = "app.linked_icons";
    pub const MANIFEST_VERSION: &str = "manifest_version";
    pub const MATCHES: &str = "matches";
    pub const MESSAGE_SERIALIZATION: &str = "message_serialization";
    pub const MIME_TYPES: &str = "mime_types";
    pub const MIME_TYPES_HANDLER: &str = "mime_types_handler";
    pub const MINIMUM_CHROME_VERSION: &str = "minimum_chrome_version";
    pub const NAME: &str = "name";
    pub const NATIVELY_CONNECTABLE: &str = "natively_connectable";
    pub const OFFLINE_ENABLED: &str = "offline_enabled";
    pub const OMNIBOX_KEYWORD: &str = "omnibox.keyword";
    pub const OPTIONAL_HOST_PERMISSIONS: &str = "optional_host_permissions";
    pub const OPTIONAL_PERMISSIONS: &str = "optional_permissions";
    pub const OPTIONS_PAGE: &str = "options_page";
    pub const OPTIONS_UI: &str = "options_ui";
    pub const OVERRIDE_HOMEPAGE: &str = "chrome_settings_overrides.homepage";
    pub const OVERRIDE_SEARCH_PROVIDER: &str = "chrome_settings_overrides.search_provider";
    pub const OVERRIDE_STARTUP_PAGE: &str = "chrome_settings_overrides.startup_pages";
    pub const PAGE_ACTION: &str = "page_action";
    pub const PERMISSIONS: &str = "permissions";
    pub const PLATFORM_APP_BACKGROUND: &str = "app.background";
    pub const PLATFORM_APP_BACKGROUND_PAGE: &str = "app.background.page";
    pub const PLATFORM_APP_BACKGROUND_SCRIPTS: &str = "app.background.scripts";
    pub const PLATFORM_APP_CONTENT_SECURITY_POLICY: &str = "app.content_security_policy";
    pub const PROTOCOL_HANDLERS: &str = "protocol_handlers";
    pub const PUBLIC_KEY: &str = "key";
    pub const REMOVE_BUTTON: &str = "remove_button";
    pub const REPLACEMENT_WEB_APP: &str = "replacement_web_app";
    pub const SANDBOXED_PAGES: &str = "sandbox.pages";
    pub const SANDBOXED_PAGES_CSP: &str = "sandbox.content_security_policy";
    pub const SETTINGS_OVERRIDE: &str = "chrome_settings_overrides";
    pub const SETTINGS_OVERRIDE_ALTERNATE_URLS: &str =
        "chrome_settings_overrides.search_provider.alternate_urls";
    pub const SHORT_NAME: &str = "short_name";
    pub const SOCKETS: &str = "sockets";
    pub const STORAGE_MANAGED_SCHEMA: &str = "storage.managed_schema";
    pub const SUGGESTED_KEY: &str = "suggested_key";
    pub const THEME: &str = "theme";
    pub const THEME_COLORS: &str = "colors";
    pub const THEME_DISPLAY_PROPERTIES: &str = "properties";
    pub const THEME_IMAGES: &str = "images";
    pub const THEME_TINTS: &str = "tints";
    pub const TRIAL_TOKENS: &str = "trial_tokens";
    pub const TTS_ENGINE: &str = "tts_engine";
    pub const TTS_ENGINE_SAMPLE_RATE: &str = "sample_rate";
    pub const TTS_ENGINE_BUFFER_SIZE: &str = "buffer_size";
    pub const TTS_VOICES: &str = "voices";
    pub const TTS_VOICES_EVENT_TYPE_END: &str = "end";
    pub const TTS_VOICES_EVENT_TYPE_ERROR: &str = "error";
    pub const TTS_VOICES_EVENT_TYPE_MARKER: &str = "marker";
    pub const TTS_VOICES_EVENT_TYPE_SENTENCE: &str = "sentence";
    pub const TTS_VOICES_EVENT_TYPE_START: &str = "start";
    pub const TTS_VOICES_EVENT_TYPE_WORD: &str = "word";
    pub const TTS_VOICES_EVENT_TYPES: &str = "event_types";
    pub const TTS_VOICES_LANG: &str = "lang";
    pub const TTS_VOICES_REMOTE: &str = "remote";
    pub const TTS_VOICES_VOICE_NAME: &str = "voice_name";
    pub const UPDATE_URL: &str = "update_url";
    pub const URL_HANDLERS: &str = "url_handlers";
    pub const URL_HANDLER_TITLE: &str = "title";
    pub const USB_PRINTERS: &str = "usb_printers";
    pub const VERSION: &str = "version";
    pub const VERSION_NAME: &str = "version_name";
    pub const WEB_URLS: &str = "app.urls";
    pub const WEBVIEW: &str = "webview";
    pub const WEBVIEW_ACCESSIBLE_RESOURCES: &str = "accessible_resources";
    pub const WEBVIEW_NAME: &str = "name";
    pub const WEBVIEW_PARTITIONS: &str = "partitions";
    // Defined only with BUILDFLAG(IS_CHROMEOS) in C++.
    pub const FILE_SYSTEM_PROVIDER_CAPABILITIES: &str = "file_system_provider_capabilities";
    // Defined only with BUILDFLAG(IS_CHROMEOS) in C++.
    pub const ACTION_HANDLER_ACTION_KEY: &str = "action";
}

/// Some values expected in manifests.
pub mod manifest_values {
    pub const ACTION_COMMAND_EVENT: &str = "_execute_action";
    pub const BROWSER_ACTION_COMMAND_EVENT: &str = "_execute_browser_action";
    pub const LAUNCH_CONTAINER_PANEL_DEPRECATED: &str = "panel";
    pub const LAUNCH_CONTAINER_TAB: &str = "tab";
    pub const MESSAGE_SERIALIZATION_STRUCTURED_CLONE: &str = "structured_clone";
    pub const MESSAGE_SERIALIZATION_JSON: &str = "json";
    pub const PAGE_ACTION_COMMAND_EVENT: &str = "_execute_page_action";
}

/// Extension-related error messages. Some of these are simple patterns, where a
/// `*` is replaced at runtime with a specific value.
pub mod manifest_errors {
    pub const ACTIVE_TAB_PERMISSION_NOT_GRANTED: &str = "The 'activeTab' permission is not in effect because this extension has not been in invoked.";
    pub const ALL_URL_OR_ACTIVE_TAB_NEEDED: &str =
        "Either the '<all_urls>' or 'activeTab' permission is required.";
    pub const APPS_NOT_ENABLED: &str = "Apps are not enabled.";
    pub const BACKGROUND_PERMISSION_NEEDED: &str =
        "Hosted apps that use 'background_page' must have the 'background' permission.";
    pub const BACKGROUND_REQUIRED_FOR_PLATFORM_APPS: &str =
        "Packaged apps must have a background page or background scripts.";
    pub const CANNOT_ACCESS_ABOUT_URL: &str = "Cannot access \"*\" at origin \"*\". Extension must have permission to access the frame's origin, and matchAboutBlank must be true.";
    pub const CANNOT_ACCESS_CHROME_URL: &str = "Cannot access a chrome:// URL";
    pub const CANNOT_ACCESS_EXTENSION_URL: &str =
        "Cannot access a chrome-extension:// URL of different extension";
    pub const CANNOT_ACCESS_PAGE: &str = "Cannot access contents of the page. Extension manifest must request permission to access the respective host.";
    pub const CANNOT_ACCESS_PAGE_WITH_URL: &str = "Cannot access contents of url \"*\". Extension manifest must request permission to access this host.";
    pub const CANNOT_CHANGE_EXTENSION_ID: &str = "Installed extensions cannot change their IDs.";
    pub const CANNOT_CLAIM_ALL_HOSTS_IN_EXTENT: &str = "Cannot claim all hosts ('*') in an extent.";
    pub const CANNOT_CLAIM_ALL_URLS_IN_EXTENT: &str = "Cannot claim all URLs in an extent.";
    pub const CANNOT_SCRIPT_GALLERY: &str = "The extensions gallery cannot be scripted.";
    pub const CANNOT_SCRIPT_NTP: &str = "The New Tab Page cannot be scripted.";
    pub const CHROME_STYLE_INVALID_FOR_MANIFEST_V3: &str =
        "The chrome_style option cannot be used with manifest version 3.";
    pub const CHROME_VERSION_TOO_LOW: &str = "This extension requires * version * or greater.";
    pub const COMMAND_ACTION_INCORRECT_FOR_MANIFEST_ACTION_TYPE: &str = "The action commands in the manifest do not match the manifest's action type and were ignored.";
    pub const DECLARATIVE_NET_REQUEST_PATH_DUPLICATES: &str = "The same ruleset file appears multiple times with different IDs in the manifest 'declarative_net_request.rule_resources' key.";
    pub const DECLARATIVE_NET_REQUEST_PERMISSION_NEEDED: &str = "The extension requires the 'declarativeNetRequest' or the 'declarativeNetRequestWithHostAccess' permission for the '*' manifest key.";
    pub const DEFAULT_STATE_SHOULD_NOT_BE_SET: &str =
        "The default_state key cannot be set for browser_action or page_action keys.";
    pub const EMPTY_OMNIBOX_KEYWORD: &str =
        "Invalid value for 'omnibox.keyword'. It must be non-empty.";
    pub const ENABLED_RULESET_COUNT_EXCEEDED: &str = "Invalid value for key '*.*': The number of enabled rulesets must be less than or equal to *.";
    pub const EXECUTION_WORLD_RESTRICTED_TO_MV3: &str = "The 'world' property is restricted to extensions with 'manifest_version' set to 3 or higher.";
    pub const EXPECT_STRING: &str = "Expect string value.";
    pub const FILE_NOT_FOUND: &str = "File not found: *.";
    pub const HAS_DIFFERENTIAL_FINGERPRINT: &str = "Manifest contains a differential_fingerprint key that will be overridden on extension update.";
    pub const INVALID_ABOUT_PAGE: &str = "Invalid value for 'about_page'.";
    pub const INVALID_ABOUT_PAGE_EXPECT_RELATIVE_PATH: &str =
        "Invalid value for 'about_page'. Value must be a relative path.";
    pub const INVALID_ACTION: &str = "Invalid value for 'action'.";
    pub const INVALID_ACTION_DEFAULT_ICON: &str = "Invalid value for 'default_icon'.";
    pub const INVALID_ACTION_DEFAULT_ICON_MIME_TYPE: &str = "Invalid mime type for 'default_icon'.";
    pub const INVALID_ACTION_DEFAULT_POPUP: &str = "Invalid type for 'default_popup'.";
    pub const ACTION_DEFAULT_POPUP_INVALID_COMPAT_VALUE: &str = "Invalid value for 'default_popup'. The value is treated as having no popup for compatibility, but it will be rejected in the future.";
    pub const INVALID_ACTION_DEFAULT_STATE: &str = "Invalid value for 'default_state'.";
    pub const INVALID_ACTION_DEFAULT_TITLE: &str = "Invalid value for 'default_title'.";
    pub const INVALID_AGENT: &str = "Invalid value for 'agent'.";
    pub const INVALID_BACK_FORWARD_CACHE: &str = "Invalid value for 'back_forward_cache'.";
    pub const INVALID_BACKGROUND: &str = "Invalid value for 'background_page'.";
    pub const INVALID_BACKGROUND_ALLOW_JS_ACCESS: &str =
        "Invalid value for 'background.allow_js_access'.";
    pub const INVALID_BACKGROUND_ASYNC_LISTENER_REGISTRATION: &str =
        "Invalid value for 'background.async_listener_registration'.";
    pub const INVALID_BACKGROUND_ASYNC_LISTENER_REGISTRATION_NO_SERVICE_WORKER: &str =
        "Must specify background.service_worker to use background.async_listener_registration.";
    pub const INVALID_BACKGROUND_COMBINATION: &str = "Only one of 'background.page', 'background.scripts', and 'background.service_worker' can be specified.";
    pub const INVALID_BACKGROUND_SCRIPT: &str = "Invalid value for 'background.scripts[*]'.";
    pub const INVALID_BACKGROUND_SCRIPTS: &str = "Invalid value for 'background.scripts'.";
    pub const INVALID_BACKGROUND_SCRIPT_MIME_TYPE: &str = "Invalid background script mime type for 'background.scripts[*]', a background script can only be loaded from supported JavaScript files such as .js files.";
    pub const INVALID_BACKGROUND_SERVICE_WORKER_SCRIPT: &str =
        "Invalid value for 'background.service_worker'.";
    pub const INVALID_BACKGROUND_SERVICE_WORKER_TYPE: &str = "Invalid value for 'background.type'.";
    pub const INVALID_BACKGROUND_IN_HOSTED_APP: &str = "Invalid value for 'background_page'. Hosted apps must specify an absolute HTTPS URL for the background page.";
    pub const INVALID_BACKGROUND_PERSISTENT: &str = "Invalid value for 'background.persistent'.";
    pub const INVALID_BACKGROUND_PERSISTENT_IN_PLATFORM_APP: &str = "Invalid value for 'app.background.persistent'. Packaged apps do not support persistent background pages and must use event pages.";
    pub const INVALID_BACKGROUND_PERSISTENT_NO_PAGE: &str =
        "Must specify one of background.page or background.scripts to use background.persistent.";
    pub const INVALID_BROWSER_ACTION: &str = "Invalid value for 'browser_action'.";
    pub const INVALID_COMMANDS_KEY: &str = "Invalid value for 'commands'.";
    pub const INVALID_CONTENT_CAPABILITIES: &str = "Invalid value for 'content_capabilities'.";
    pub const INVALID_CONTENT_CAPABILITIES_MATCH: &str =
        "Invalid content_capabilities URL pattern: *";
    pub const INVALID_CONTENT_CAPABILITIES_MATCH_ORIGIN: &str =
        "Domain wildcards are not allowed for content_capabilities URL patterns.";
    pub const INVALID_CONTENT_CAPABILITIES_PARSED_VALUE: &str =
        "Invalid content_capabilities parsing value. ";
    pub const INVALID_CONTENT_CAPABILITIES_PERMISSION: &str =
        "Invalid content_capabilities permission: *.";
    pub const INVALID_CSP_INSECURE_VALUE_IGNORED: &str =
        "'*': Ignored insecure CSP value \"*\" in directive '*'.";
    pub const INVALID_CSP_INSECURE_VALUE_ERROR: &str =
        "'*': Insecure CSP value \"*\" in directive '*'.";
    pub const INVALID_CSP_MISSING_SECURE_SRC: &str = "'*': CSP directive '*' must be specified (either explicitly, or implicitly via 'default-src') and must allowlist only secure resources.";
    pub const INVALID_DEFAULT_LOCALE: &str =
        "Invalid value for default locale - locale name must be a string.";
    pub const INVALID_DEFAULT_LOCALE16: &str =
        "Invalid value for default locale - locale name must be a string.";
    pub const INVALID_DESCRIPTION: &str = "Invalid value for 'description'.";
    pub const INVALID_DEV_TOOLS_PAGE: &str = "Invalid value for 'devtools_page'.";
    pub const INVALID_DISPLAY_IN_LAUNCHER: &str = "Invalid value for 'display_in_launcher'.";
    pub const INVALID_DISPLAY_IN_NEW_TAB_PAGE: &str =
        "Invalid value for 'display_in_new_tab_page'.";
    pub const INVALID_EMPTY_DICTIONARY: &str = "Empty dictionary for '*'.";
    pub const INVALID_EXCLUDE_MATCH: &str =
        "Invalid value for 'content_scripts[*].exclude_matches[*]': *";
    pub const INVALID_EXCLUDE_MATCHES: &str =
        "Invalid value for 'content_scripts[*].exclude_matches'.";
    pub const INVALID_EXPORT_PERMISSIONS: &str =
        "Permissions are not allowed for extensions that export resources.";
    pub const INVALID_EXPORT_ALLOWLIST_EMPTY: &str =
        "Empty 'export.allowlist' implies any extension can import this module.";
    pub const INVALID_EXPORT_ALLOWLIST_STRING: &str = "Invalid value for 'export.allowlist[*]'.";
    pub const INVALID_EXTENSION_POPUP_PATH: &str =
        "The specified popup path is invalid. Ensure it is a path to a file in this extension.";
    pub const INVALID_FILE_ACCESS_LIST: &str = "Invalid value for 'file_access'.";
    pub const INVALID_FILE_ACCESS_VALUE: &str = "Invalid value for 'file_access[*]'.";
    pub const INVALID_FILE_BROWSER_HANDLER: &str = "Invalid value for 'file_browser_handlers'.";
    pub const INVALID_FILE_BROWSER_HANDLER16: &str = "Invalid value for 'file_browser_handlers'.";
    pub const INVALID_FILE_BROWSER_HANDLER_ID: &str = "Required value 'id' is missing or invalid.";
    pub const INVALID_FILE_BROWSER_HANDLER_MISSING_PERMISSION: &str =
        "Declaring file browser handlers requires the fileBrowserHandler manifest permission.";
    pub const INVALID_FILE_FILTERS_LIST: &str = "Invalid value for 'file_filters'.";
    pub const INVALID_FILE_FILTER_VALUE: &str = "Invalid value for 'file_filters[*]'.";
    pub const INVALID_FILE_HANDLERS: &str = "Invalid value for 'file_handlers'.";
    pub const INVALID_WEB_FILE_HANDLERS: &str = "Invalid value for 'file_handlers[*]'. *";
    pub const INVALID_FILE_HANDLERS_TOO_MANY_TYPES_AND_EXTENSIONS: &str =
        "Too many MIME and extension file_handlers have been declared.";
    pub const INVALID_FILE_HANDLER_EXTENSION: &str =
        "Invalid value for 'file_handlers[*].extensions'.";
    pub const INVALID_FILE_HANDLER_EXTENSION_ELEMENT: &str =
        "Invalid value for 'file_handlers[*].extensions[*]'.";
    pub const INVALID_FILE_HANDLER_INCLUDE_DIRECTORIES: &str =
        "Invalid value for 'include_directories'.";
    pub const INVALID_FILE_HANDLER_NO_TYPE_OR_EXTENSION: &str = "'file_handlers[*]' must contain a non-empty 'types', 'extensions' or 'include_directories'.";
    pub const INVALID_FILE_HANDLER_TYPE: &str = "Invalid value for 'file_handlers[*].types'.";
    pub const INVALID_FILE_HANDLER_TYPE_ELEMENT: &str =
        "Invalid value for 'file_handlers[*].types[*]'.";
    pub const INVALID_FILE_HANDLER_VERB: &str = "Invalid value for 'file_handlers[*].verb'.";
    pub const INVALID_HOMEPAGE_OVERRIDE_URL: &str =
        "Invalid value for overriding homepage url: '[*]'.";
    pub const INVALID_HOMEPAGE_URL: &str = "Invalid value for homepage url: '[*]'.";
    pub const INVALID_HOST_PERMISSION: &str = "Invalid value for '*[*]'.";
    pub const INVALID_HOST_PERMISSIONS: &str = "Invalid value for '*'.";
    pub const INVALID_ICON_KEY: &str = "Invalid key in icons: \"*\".";
    pub const INVALID_ICON_PATH: &str = "Invalid value for 'icons[\"*\"]'.";
    pub const INVALID_ICON_MIME_TYPE: &str = "Invalid mime type for 'icons[\"*\"]'.";
    pub const INVALID_ICONS: &str = "Invalid value for 'icons'.";
    pub const INVALID_IMPORT_AND_EXPORT: &str =
        "Simultaneous 'import' and 'export' are not allowed.";
    pub const INVALID_IMPORT_ID: &str = "Invalid value for 'import[*].id'.";
    pub const INVALID_IMPORT_VERSION: &str = "Invalid value for 'import[*].minimum_version'.";
    pub const INVALID_IMPORT_REPEATED_IMPORT: &str = "There are multiple occurrences of the same extension ID in 'import'. Only one version will be installed.";
    pub const INVALID_INPUT_COMPONENTS: &str = "Invalid value for 'input_components'";
    pub const INVALID_INPUT_COMPONENTS16: &str = "Invalid value for 'input_components'";
    pub const INVALID_INPUT_COMPONENT_ID: &str = "Invalid value for 'input_components[*].id";
    pub const INVALID_INPUT_COMPONENT_LAYOUT_NAME: &str =
        "Invalid value for 'input_components[*].layouts[*]";
    pub const INVALID_INPUT_COMPONENT_NAME: &str = "Invalid value for 'input_components[*].name";
    pub const INVALID_INPUT_VIEW: &str = "Invalid value for 'input_components[*].input_view'.";
    pub const INVALID_KEY: &str = "Value 'key' is missing or invalid.";
    pub const INVALID_KEY_BINDING: &str = "Invalid value for 'commands[*].*': *.";
    pub const INVALID_KEY_BINDING_DESCRIPTION: &str =
        "Invalid value for 'commands[*].description'.";
    pub const INVALID_KEY_BINDING_DICTIONARY: &str = "Contents of 'commands[*]' invalid.";
    pub const INVALID_KEY_BINDING_MEDIA_KEY_WITH_MODIFIER: &str =
        "Media key cannot have any modifier for 'commands[*].*': *.";
    pub const INVALID_KEY_BINDING_MISSING_PLATFORM: &str = "Could not find key specification for 'command[*].*': Either specify a key for '*', or specify a default key.";
    pub const INVALID_KEY_BINDING_TOO_MANY: &str =
        "Too many shortcuts specified for 'commands': The maximum is *.";
    pub const INVALID_KEY_BINDING_UNKNOWN_PLATFORM: &str = "Unknown platform for 'command[*]': *. Valid values are: 'windows', 'mac' 'chromeos', 'linux' and 'default'.";
    pub const INVALID_KIOSK_ALWAYS_UPDATE: &str = "Invalid value for 'kiosk.always_update'.";
    pub const INVALID_KIOSK_ENABLED: &str = "Invalid value for 'kiosk_enabled'.";
    pub const INVALID_KIOSK_ONLY: &str = "Invalid value for 'kiosk_only'.";
    pub const INVALID_KIOSK_ONLY_BUT_NOT_ENABLED: &str =
        "The 'kiosk_only' key is set, but 'kiosk_enabled' is not set.";
    pub const INVALID_KIOSK_REQUIRED_PLATFORM_VERSION: &str =
        "Invalid value for 'kiosk.required_platform_version'";
    pub const INVALID_KIOSK_SECONDARY_APPS: &str = "Invalid value for 'kiosk_secondary_apps'";
    pub const INVALID_KIOSK_SECONDARY_APPS_BAD_APP_ENTRY: &str =
        "Invalid app item for 'kiosk_secondary_apps'";
    pub const INVALID_KIOSK_SECONDARY_APPS_DUPLICATE_APP: &str =
        "Duplicate app id in 'kiosk_secondary_apps': '*'.";
    pub const INVALID_KIOSK_SECONDARY_APPS_PROPERTY_UNAVAILABLE: &str =
        "Property '*' not allowed for 'kiosk_secondary_apps' item '*'.";
    pub const INVALID_LAUNCH_CONTAINER: &str = "Invalid value for 'app.launch.container'.";
    pub const INVALID_LAUNCH_VALUE: &str = "Invalid value for '*'.";
    pub const INVALID_LAUNCH_VALUE_CONTAINER: &str = "Invalid container type for '*'.";
    pub const INVALID_MANIFEST: &str = "Manifest file is invalid";
    pub const INVALID_MANIFEST_KEY: &str = "Invalid value for '*'.";
    pub const INVALID_MANIFEST_VERSION_MISSING_KEY: &str = "Missing 'manifest_version' key. Its value must be an integer *. See developer.chrome.com/*/manifestVersion for details.";
    pub const INVALID_MANIFEST_VERSION_UNSUPPORTED: &str = "Invalid value for 'manifest_version'. Must be an integer *. See developer.chrome.com/*/manifestVersion for details.";
    pub const INVALID_MESSAGE_SERIALIZATION: &str =
        "Invalid value for 'message_serialization'. Must be 'json' or 'structured_clone'.";
    pub const INVALID_MATCH: &str = "Invalid value for 'content_scripts[*].matches[*]': *";
    pub const INVALID_MATCH_COUNT: &str = "Invalid value for 'content_scripts[*].matches'. There must be at least one match specified.";
    pub const INVALID_MATCHES: &str =
        "Required value 'content_scripts[*].matches' is missing or invalid.";
    pub const INVALID_USER_SCRIPT_MIME_TYPE: &str = "Invalid script mime type: '%s'";
    pub const INVALID_MIME_TYPES: &str = "Invalid value for 'mime_types'";
    pub const INVALID_MIME_TYPES_HANDLER: &str = "Invalid value for 'mime_types'.";
    pub const INVALID_MINIMUM_CHROME_VERSION: &str = "Invalid value for 'minimum_chrome_version'.";
    pub const INVALID_NAME: &str = "Required value 'name' is missing or invalid.";
    pub const INVALID_NAME16: &str = "Required value 'name' is missing or invalid.";
    pub const INVALID_NATIVELY_CONNECTABLE: &str = "Invalid natively_connectable. Must be a list.";
    pub const INVALID_NATIVELY_CONNECTABLE_VALUE: &str =
        "Invalid natively_connectable value. Must be a non-empty string.";
    pub const INVALID_NATIVELY_CONNECTABLE_VALUE16: &str =
        "Invalid natively_connectable value. Must be a non-empty string.";
    pub const INVALID_O_AUTH2_CLIENT_ID: &str = "Invalid value for 'oauth2.client_id'.";
    pub const INVALID_OFFLINE_ENABLED: &str = "Invalid value for 'offline_enabled'.";
    pub const INVALID_OPTIONS_PAGE: &str = "Invalid value for 'input_components[*].options_page'.";
    pub const INVALID_OPTIONS_PAGE_IN_HOSTED_APP: &str =
        "Invalid value for 'options_page'. Hosted apps must specify an absolute URL.";
    pub const INVALID_PAGE_ACTION: &str = "Invalid value for 'page_action'.";
    pub const INVALID_PERMISSION: &str = "Invalid value for 'permissions[*]'.";
    pub const INVALID_PERMISSION_SCHEME: &str = "Invalid scheme for '*[*]'.";
    pub const INVALID_PERMISSION_WITH_DETAIL: &str = "Invalid value for 'permissions[*]': *.";
    pub const INVALID_PERMISSIONS: &str = "Invalid value for 'permissions'.";
    pub const INVALID_PROTOCOL_HANDLERS_EMPTY: &str =
        "The 'protocol_handlers' value must be a non-empty list.";
    pub const PROTOCOL_HANDLER_EMPTY_NAME: &str = "The 'name' must be a non-empty string.";
    pub const PROTOCOL_HANDLER_SCHEME_NOT_IN_SAFE_LIST: &str = "Not allowed to register custom handlers for unprefixed schemes that are not in the safe list.";
    pub const PROTOCOL_HANDLER_URL_TOKEN_MISSING: &str =
        "The custom handler url does not contain the '%s' token.";
    pub const PROTOCOL_HANDLER_URL_INVALID_SYNTAX: &str =
        "The custom handler url syntax is not valid.";
    pub const PROTOCOL_HANDLER_UNTRUSTWORTHY_SCHEME: &str =
        "The custom handler scheme is not considered as 'Potentially Trustworthy'.";
    pub const PROTOCOL_HANDLER_OPAQUE_ORIGIN: &str =
        "The custom handler url must not have an 'Opaque Origin'";
    pub const PROTOCOL_HANDLER_INCOMPABIBLE_ORIGINS: &str =
        "The custom handler url must satisfy the 'Same Origin' restriction.";
    pub const INVALID_REPLACEMENT_WEB_APP: &str = "Invalid value for 'replacement_web_app'.";
    pub const INVALID_RULESET_ID: &str = "'*.*': Invalid 'id' specified for Ruleset at index *. The ID must be non-empty, unique and must not start with '_'.";
    pub const INVALID_SANDBOXED_PAGES_LIST: &str = "Invalid value for 'sandbox.pages'.";
    pub const INVALID_SANDBOXED_PAGE: &str = "Invalid value for 'sandbox.pages[*]'.";
    pub const INVALID_SEARCH_ENGINE_MISSING_KEYS: &str =
        "Missing or invalid value for 'chrome_settings_overrides.search_provider.*.";
    pub const INVALID_SEARCH_ENGINE_URL: &str =
        "Invalid URL [*] for 'chrome_settings_overrides.search_provider'.";
    pub const INVALID_SHORT_NAME: &str = "Invalid value for 'short_name'.";
    pub const INVALID_STARTUP_OVERRIDE_URL: &str =
        "Invalid value for overriding startup URL: '[*]'.";
    pub const INVALID_THEME: &str = "Invalid value for 'theme'.";
    pub const INVALID_THEME_COLORS: &str =
        "Invalid value for theme colors - colors must be integers";
    pub const INVALID_THEME_IMAGES_VALUE_TYPE: &str =
        "Invalid value for theme images - images must be strings.";
    pub const INVALID_THEME_IMAGES_PATH: &str = "Invalid path for theme images.";
    pub const INVALID_THEME_IMAGE_MIME_TYPE: &str = "Invalid mime type for theme image '*'.";
    pub const THEME_IMAGE_MISSING_FILE_EXTENSION: &str = "A file name extension is missing for theme image '*'. The image is accepted for compatibility reasons, but such images might become unsupported in the future.";
    pub const INVALID_THEME_TINTS: &str =
        "Invalid value for theme images - tints must be decimal numbers.";
    pub const INVALID_THEME_DICT_IMAGE_PATH: &str =
        "Invalid path for theme image: entry '*', scale '*', path '*'.";
    pub const INVALID_TRIAL_TOKENS_NON_EMPTY_LIST: &str =
        "Invalid value for 'trial_tokens'. Must be a non-empty list.";
    pub const INVALID_TRIAL_TOKENS_VALUE: &str =
        "Invalid element in 'trial_tokens'. Must be a non-empty string.";
    pub const INVALID_TRIAL_TOKENS_VALUE_DUPLICATE: &str =
        "Duplicate element in 'trial_tokens': '%s'.";
    pub const INVALID_TRIAL_TOKENS_VALUE_TOO_LONG: &str =
        "Invalid element in 'trial_tokens'. Token must not be longer than %zu.";
    pub const INVALID_TRIAL_TOKENS_TOO_MANY_TOKENS: &str =
        "Invalid value for 'trial_tokens': too many tokens. Only the first %zu will be processed.";
    pub const INVALID_TTS: &str = "Invalid value for 'tts_engine'.";
    pub const INVALID_TTS_SAMPLE_RATE_FORMAT: &str =
        "Invalid format for tts_engine.sample_rate: expected integer.";
    pub const INVALID_TTS_SAMPLE_RATE_RANGE: &str = "Invalid tts_engine.sample_rate: out of range. Expected sample_rate >= %d and sample_rate <= %d.";
    pub const INVALID_TTS_BUFFER_SIZE_FORMAT: &str =
        "Invalid format for tts_engine.buffer_size: expected integer.";
    pub const INVALID_TTS_BUFFER_SIZE_RANGE: &str = "Invalid tts_engine.buffer_size: out of range. Expected buffer_size >= %d and buffer_size <= %d.";
    pub const INVALID_TTS_REQUIRES_SAMPLE_RATE_AND_BUFFER_SIZE: &str =
        "Invalid tts_engine: requires both sample_rate and buffer_size if either is specified.";
    pub const INVALID_TTS_VOICES: &str = "Invalid value for 'tts_engine.voices'.";
    pub const INVALID_TTS_VOICES_EVENT_TYPES: &str =
        "Invalid value for 'tts_engine.voices[*].event_types'.";
    pub const INVALID_TTS_VOICES_LANG: &str = "Invalid value for 'tts_engine.voices[*].lang'.";
    pub const INVALID_TTS_VOICES_REMOTE: &str = "Invalid value for 'tts_engine.voices[*].remote'.";
    pub const INVALID_TTS_VOICES_VOICE_NAME: &str =
        "Invalid value for 'tts_engine.voices[*].voice_name'.";
    pub const INVALID_URL_HANDLER_PATTERN: &str = "Invalid value for 'url_handlers[*].matches'.";
    pub const INVALID_URL_HANDLER_PATTERN_ELEMENT: &str = "Invalid value for 'url_handlers[*]'.";
    pub const INVALID_URL_HANDLER_PATTERN_ELEMENT16: &str = "Invalid value for 'url_handlers[*]'.";
    pub const INVALID_URL_HANDLER_TITLE: &str = "Invalid value for 'url_handlers[*].title'.";
    pub const INVALID_URL_HANDLERS: &str = "Invalid value for 'url_handlers'.";
    pub const INVALID_URL_PATTERN_ERROR: &str = "Invalid url pattern '*'";
    pub const INVALID_UPDATE_URL: &str = "Invalid value for update url: '[*]'.";
    pub const INVALID_VERSION: &str = "Required value 'version' is missing or invalid. It must be between 1-4 dot-separated integers each between 0 and 65536.";
    pub const INVALID_VERSION_NAME: &str = "Invalid value for 'version_name'.";
    pub const INVALID_WEB_ACCESSIBLE_RESOURCE: &str =
        "Invalid value for 'web_accessible_resources[*]'. *";
    pub const INVALID_WEBVIEW: &str = "Invalid value for 'webview'.";
    pub const INVALID_WEBVIEW_ACCESSIBLE_RESOURCES_LIST: &str =
        "Invalid value for'webview.accessible_resources'.";
    pub const INVALID_WEBVIEW_ACCESSIBLE_RESOURCE: &str =
        "Invalid value for 'webview.accessible_resources[*]'.";
    pub const INVALID_WEBVIEW_PARTITION: &str = "Invalid value for 'webview.partitions[*]'.";
    pub const INVALID_WEBVIEW_PARTITION_NAME: &str =
        "Invalid value for 'webview.partitions[*].name'.";
    pub const INVALID_WEBVIEW_PARTITIONS_LIST: &str = "Invalid value for 'webview.partitions'.";
    pub const INVALID_WEB_URL: &str = "Invalid value for 'app.urls[*]': *";
    pub const INVALID_WEB_URLS: &str = "Invalid value for 'app.urls'.";
    pub const LAUNCH_PATH_AND_EXTENT_ARE_EXCLUSIVE: &str =
        "The 'app.launch.local_path' and 'app.urls' keys cannot both be set.";
    pub const LAUNCH_PATH_AND_URL_ARE_EXCLUSIVE: &str =
        "The 'app.launch.local_path' and 'app.launch.web_url' keys cannot both be set.";
    pub const LAUNCH_URL_REQUIRED: &str =
        "Either 'app.launch.local_path' or 'app.launch.web_url' is required.";
    pub const LOCALES_INVALID_LOCALE: &str = "Invalid locale file '*': *";
    pub const LOCALES_MESSAGES_FILE_MISSING: &str = "Messages file is missing for locale.";
    pub const LOCALES_NO_DEFAULT_MESSAGES: &str =
        "Default locale is defined but default data couldn't be loaded.";
    pub const LOCALES_NO_VALID_LOCALE_NAMES_LISTED: &str =
        "No valid locale name could be found in _locales directory.";
    pub const LOCALES_TREE_MISSING: &str =
        "Default locale was specified, but _locales subtree is missing.";
    pub const MANIFEST_PARSE_ERROR: &str = "Manifest is not valid JSON.";
    pub const MANIFEST_UNREADABLE: &str = "Manifest file is missing or unreadable";
    pub const MANIFEST_V2_IS_DEPRECATED_WARNING: &str = "Manifest version 2 is deprecated, and support will be removed in 2025. See https://developer.chrome.com/docs/extensions/develop/migrate/mv2-deprecation-timeline for details.";
    pub const MANIFEST_VERSION_TOO_HIGH_WARNING: &str = "The maximum currently-supported manifest version is *, but this is *.  Certain features may not work as expected.";
    pub const MATCH_ORIGIN_AS_FALLBACK_CANT_HAVE_PATHS: &str =
        "The path component for scripts with 'match_origin_as_fallback' must be '*'.";
    pub const MISSING_FILE: &str =
        "At least one js or css file is required for 'content_scripts[*]'.";
    pub const MULTIPLE_OVERRIDES: &str = "An extension cannot override more than one page.";
    pub const NPAPI_PLUGINS_NOT_SUPPORTED: &str = "NPAPI plugins are not supported.";
    pub const NO_WILD_CARDS_IN_PATHS: &str =
        "Wildcards are not allowed in extent URL pattern paths.";
    pub const NONEXISTENT_DEFAULT_POPUP: &str = "The default_popup file in the manifest doesn't exist. Confirm it exists and then reload the extension.";
    pub const ONE_UI_SURFACE_ONLY: &str =
        "Only one of 'browser_action', 'page_action', and 'app' can be specified.";
    pub const PAGE_CAPTURE_NEEDED: &str = "'pageCapture' permission is required.";
    pub const PATTERN_MALFORMED: &str = "URL pattern '*' is malformed.";
    pub const PERMISSION_CANNOT_BE_OPTIONAL: &str =
        "Permission '*' cannot be listed as optional. This permission will be omitted.";
    pub const PERMISSION_MARKED_OPTIONAL_AND_REQUIRED: &str = "Optional permission '*' is redundant with the required permissions;this permission will be omitted.";
    pub const PERMISSION_UNKNOWN: &str = "Permission '*' is unknown.";
    pub const PERMISSION_UNKNOWN_OR_MALFORMED: &str =
        "Permission '*' is unknown or URL pattern is malformed.";
    pub const PLUGINS_REQUIREMENT_DEPRECATED: &str = "The \"plugins\" requirement is deprecated.";
    pub const RESERVED_MESSAGE_FOUND: &str = "Reserved key * found in message catalog.";
    pub const RULES_FILE_IS_INVALID: &str =
        "Invalid value for key '*.*': The provided path '*' is invalid.";
    pub const RULESET_COUNT_EXCEEDED: &str =
        "Invalid value for key '*.*': The number of rulesets must be less than or equal to *.";
    pub const SANDBOX_PAGES_CSP_KEY_NOT_ALLOWED: &str = "The Content Security Policy for sandboxed pages should be specified in 'content_security_policy.sandbox'.";
    pub const SIDE_PANEL_MANIFEST_DEFAULT_PATH_INVALID: &str =
        "Side panel file path must be a relative URL to a valid extension resource.";
    pub const SIDE_PANEL_MANIFEST_DEFAULT_PATH_DOES_NOT_EXIST: &str =
        "Side panel file path must exist.";
    pub const SIDEBAR_MANIFEST_DEFAULT_PATH_INVALID: &str =
        "Sidebar file path must be a relative URL to a valid extension resource.";
    pub const SIDEBAR_MANIFEST_DEFAULT_PATH_DOES_NOT_EXIST: &str = "Sidebar file path must exist.";
    pub const TRANSIENT_BACKGROUND_CONFLICTS_WITH_PERSISTENT_BACKGROUND: &str =
        "The 'transientBackground' permission cannot be used with a persistent background page.";
    pub const UNRECOGNIZED_MANIFEST_KEY: &str = "Unrecognized manifest key '*'.";
    pub const VERSION_FORMATTING: &str = "The extension version is parsed as '%s'.";
    pub const WEB_REQUEST_CONFLICTS_WITH_LAZY_BACKGROUND: &str =
        "The 'webRequest' API cannot be used with event pages.";
    // Defined only with BUILDFLAG(IS_CHROMEOS) in C++.
    pub const INVALID_FILE_SYSTEM_PROVIDER_MISSING_CAPABILITIES: &str = "The 'fileSystemProvider' permission requires the 'file_system_provider_capabilities' section to be specified in the manifest.";
    // Defined only with BUILDFLAG(IS_CHROMEOS) in C++.
    pub const INVALID_FILE_SYSTEM_PROVIDER_MISSING_PERMISSION: &str = "The 'file_system_provider_capabilities' section requires the 'fileSystemProvider' permission to be specified in the manifest.";
}

#[cfg(test)]
mod tests {
    use super::*;

    // The C++ file has no unit test. These values are read from the header.
    #[test]
    fn manifest_keys_match_the_header() {
        assert_eq!(2, manifest_keys::IGNORED_UNRECOGNIZED_KEYS.len());
        assert_eq!(
            "browser_specific_settings",
            manifest_keys::IGNORED_UNRECOGNIZED_KEYS[0]
        );
        assert_eq!("$schema", manifest_keys::IGNORED_UNRECOGNIZED_KEYS[1]);
        assert_eq!("about_page", manifest_keys::ABOUT_PAGE);
        assert_eq!(
            "content_security_policy.extension_pages",
            manifest_keys::CONTENT_SECURITY_POLICY_EXTENSION_PAGES_PATH
        );
        assert_eq!(
            "chrome_settings_overrides.search_provider.alternate_urls",
            manifest_keys::SETTINGS_OVERRIDE_ALTERNATE_URLS
        );
        assert_eq!("app.urls", manifest_keys::WEB_URLS);
        assert_eq!("version_name", manifest_keys::VERSION_NAME);
        assert_eq!("partitions", manifest_keys::WEBVIEW_PARTITIONS);
    }

    // The ChromeOS-only keys are defined on every platform.
    #[test]
    fn chromeos_keys_are_defined() {
        assert_eq!(
            "file_system_provider_capabilities",
            manifest_keys::FILE_SYSTEM_PROVIDER_CAPABILITIES
        );
        assert_eq!("action", manifest_keys::ACTION_HANDLER_ACTION_KEY);
    }

    #[test]
    fn manifest_values_match_the_header() {
        assert_eq!("_execute_action", manifest_values::ACTION_COMMAND_EVENT);
        assert_eq!("panel", manifest_values::LAUNCH_CONTAINER_PANEL_DEPRECATED);
        assert_eq!("tab", manifest_values::LAUNCH_CONTAINER_TAB);
        assert_eq!(
            "structured_clone",
            manifest_values::MESSAGE_SERIALIZATION_STRUCTURED_CLONE
        );
        assert_eq!("json", manifest_values::MESSAGE_SERIALIZATION_JSON);
        assert_eq!(
            "_execute_page_action",
            manifest_values::PAGE_ACTION_COMMAND_EVENT
        );
    }

    #[test]
    fn manifest_errors_match_the_header() {
        assert_eq!(
            "The 'activeTab' permission is not in effect because this extension has not been in invoked.",
            manifest_errors::ACTIVE_TAB_PERMISSION_NOT_GRANTED
        );
        assert_eq!(
            "Cannot access a chrome:// URL",
            manifest_errors::CANNOT_ACCESS_CHROME_URL
        );
        assert_eq!(
            "This extension requires * version * or greater.",
            manifest_errors::CHROME_VERSION_TOO_LOW
        );
        assert_eq!(
            "Manifest contains a differential_fingerprint key that will be overridden on extension update.",
            manifest_errors::HAS_DIFFERENTIAL_FINGERPRINT
        );
        assert_eq!(
            "Invalid value for 'background.scripts[*]'.",
            manifest_errors::INVALID_BACKGROUND_SCRIPT
        );
        assert_eq!(
            "The 'file_system_provider_capabilities' section requires the 'fileSystemProvider' permission to be specified in the manifest.",
            manifest_errors::INVALID_FILE_SYSTEM_PROVIDER_MISSING_PERMISSION
        );
    }

    #[test]
    fn escaped_quotes_are_kept() {
        assert_eq!(
            "Cannot access \"*\" at origin \"*\". Extension must have permission to access the frame's origin, and matchAboutBlank must be true.",
            manifest_errors::CANNOT_ACCESS_ABOUT_URL
        );
    }
}
