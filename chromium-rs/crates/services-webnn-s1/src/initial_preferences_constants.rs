// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/installer/util/initial_preferences_constants.h`.

pub const DISABLE_LOGGING: &str = "disable_logging";
pub const DISTRO_DICT: &str = "distribution";
pub const DISTRO_IMPORT_BOOKMARKS_FROM_FILE_PREF: &str = "import_bookmarks_from_file";
pub const DISTRO_SUPPRESS_DEFAULT_BROWSER_PROMPT_PREF: &str =
    "suppress_default_browser_prompt_for_version";
pub const DO_NOT_CREATE_ANY_SHORTCUTS: &str = "do_not_create_any_shortcuts";
pub const DO_NOT_CREATE_DESKTOP_SHORTCUT: &str = "do_not_create_desktop_shortcut";
pub const DO_NOT_CREATE_QUICK_LAUNCH_SHORTCUT: &str = "do_not_create_quick_launch_shortcut";
pub const DO_NOT_CREATE_TASKBAR_SHORTCUT: &str = "do_not_create_taskbar_shortcut";
pub const DO_NOT_LAUNCH_CHROME: &str = "do_not_launch_chrome";
pub const DO_NOT_REGISTER_FOR_UPDATE_LAUNCH: &str = "do_not_register_for_update_launch";
pub const LOG_FILE: &str = "log_file";
pub const MAKE_CHROME_DEFAULT_FOR_USER: &str = "make_chrome_default_for_user";
pub const MSI: &str = "msi";
pub const MSI_PRODUCT_ID: &str = "msi_product_id";
pub const PROGRAM_FILES_DIR: &str = "program_files_dir";
pub const REQUIRE_EULA: &str = "require_eula";
pub const SYSTEM_LEVEL: &str = "system_level";
pub const VERBOSE_LOGGING: &str = "verbose_logging";
pub const EXTENSIONS_BLOCK: &str = "extensions.settings";
pub const INITIAL_EXTENSIONS_PROVIDER_NAME: &str = "initial_extensions.provider_name";
pub const INITIAL_EXTENSIONS_LIST: &str = "initial_extensions.list";
pub const BOOKMARKS_BLOCK: &str = "bookmarks";
pub const ALLOW_DOWNGRADE: &str = "allow_downgrade";
