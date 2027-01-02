// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants of the version page, `components/webui/version/
//! version_ui_constants.{h,cc}`.
//!
//! Each constant has the C++ name without its `k` prefix, in capitals.
//! The `IS_CHROMEOS` and `IS_LINUX` constants are both kept, since the
//! C++ defines them under different flags. The Windows and Android
//! constants are left out: see `lib.rs`.

/// `version_ui::kRequestVersionInfo`.
pub const REQUEST_VERSION_INFO: &str = "requestVersionInfo";
/// `version_ui::kRequestVariationInfo`.
pub const REQUEST_VARIATION_INFO: &str = "requestVariationInfo";
/// `version_ui::kRequestPathInfo`.
pub const REQUEST_PATH_INFO: &str = "requestPathInfo";
/// `version_ui::kKeyVariationsList`.
pub const KEY_VARIATIONS_LIST: &str = "variationsList";
/// `version_ui::kKeyVariationsCmd`.
pub const KEY_VARIATIONS_CMD: &str = "variationsCmd";
/// `version_ui::kKeyExecPath`.
pub const KEY_EXEC_PATH: &str = "execPath";
/// `version_ui::kKeyProfilePath`.
pub const KEY_PROFILE_PATH: &str = "profilePath";
/// `version_ui::kApplicationLabel`.
pub const APPLICATION_LABEL: &str = "application_label";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kARC`.
pub const ARC: &str = "arc_label";
/// `version_ui::kCL`.
pub const CL: &str = "cl";
/// `version_ui::kCommandLine`.
pub const COMMAND_LINE: &str = "command_line";
/// `version_ui::kCommandLineName`.
pub const COMMAND_LINE_NAME: &str = "command_line_name";
/// `version_ui::kCompany`.
pub const COMPANY: &str = "company";
/// `version_ui::kCopyright`.
pub const COPYRIGHT: &str = "copyright";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kCustomizationId`.
pub const CUSTOMIZATION_ID: &str = "customization_id";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kExecutablePath`.
pub const EXECUTABLE_PATH: &str = "executable_path";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kExecutablePathName`.
pub const EXECUTABLE_PATH_NAME: &str = "executable_path_name";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kFirmwareVersion`.
pub const FIRMWARE_VERSION: &str = "firmware_version";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kJSEngine`.
pub const JS_ENGINE: &str = "js_engine";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kJSVersion`.
pub const JS_VERSION: &str = "js_version";
/// `version_ui::kLogoAltText`.
pub const LOGO_ALT_TEXT: &str = "logo_alt_text";
/// `version_ui::kOfficial`.
pub const OFFICIAL: &str = "official";
// C++ condition: !BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kOSName`.
pub const OS_NAME: &str = "os_name";
// C++ condition: !BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kOSType`.
pub const OS_TYPE: &str = "os_type";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kPlatform`.
pub const PLATFORM: &str = "platform";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kProfilePath`.
pub const PROFILE_PATH: &str = "profile_path";
// C++ condition: !BUILDFLAG(IS_IOS)
/// `version_ui::kProfilePathName`.
pub const PROFILE_PATH_NAME: &str = "profile_path_name";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kOsVersionHeaderText1`.
pub const OS_VERSION_HEADER_TEXT1: &str = "os-version-text1";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kOsVersionHeaderText2`.
pub const OS_VERSION_HEADER_TEXT2: &str = "os-version-text2";
// C++ condition: BUILDFLAG(IS_CHROMEOS)
/// `version_ui::kOsVersionHeaderLink`.
pub const OS_VERSION_HEADER_LINK: &str = "os-version-link";
/// `version_ui::kCopyLabel`.
pub const COPY_LABEL: &str = "copy_label";
/// `version_ui::kCopyNotice`.
pub const COPY_NOTICE: &str = "copy_notice";
/// `version_ui::kRevision`.
pub const REVISION: &str = "revision";
/// `version_ui::kSanitizer`.
pub const SANITIZER: &str = "sanitizer";
/// `version_ui::kTitle`.
pub const TITLE: &str = "title";
/// `version_ui::kUserAgent`.
pub const USER_AGENT: &str = "useragent";
/// `version_ui::kUserAgentName`.
pub const USER_AGENT_NAME: &str = "user_agent_name";
/// `version_ui::kVariationsCmdName`.
pub const VARIATIONS_CMD_NAME: &str = "variations_cmd_name";
/// `version_ui::kCopyVariationsLabel`.
pub const COPY_VARIATIONS_LABEL: &str = "copy_variations_label";
/// `version_ui::kCopyVariationsNotice`.
pub const COPY_VARIATIONS_NOTICE: &str = "copy_variations_notice";
/// `version_ui::kVariationsName`.
pub const VARIATIONS_NAME: &str = "variations_name";
/// `version_ui::kVariationsSource`.
pub const VARIATIONS_SOURCE: &str = "variations_source";
/// `version_ui::kVariationsSourceName`.
pub const VARIATIONS_SOURCE_NAME: &str = "variations_source_name";
/// `version_ui::kVariationsSeed`.
pub const VARIATIONS_SEED: &str = "variations_seed";
/// `version_ui::kVariationsSeedName`.
pub const VARIATIONS_SEED_NAME: &str = "variations_seed_name";
/// `version_ui::kVersion`.
pub const VERSION: &str = "version";
/// `version_ui::kVersionSuffix`.
pub const VERSION_SUFFIX: &str = "version_suffix";
/// `version_ui::kVersionModifier`.
pub const VERSION_MODIFIER: &str = "version_modifier";
/// `version_ui::kVersionProcessorVariation`.
pub const VERSION_PROCESSOR_VARIATION: &str = "version_processor_variation";
