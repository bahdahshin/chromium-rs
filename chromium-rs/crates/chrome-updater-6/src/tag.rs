// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Metainstaller tags: the types, the parser, and the binary tag helpers.
//! Port of `tag.h` and `tag.cc`.
//!
//! The PE, MSI and PKG readers are not here. Callers pass in a
//! [`BinaryFormat`] that does the format work.

use std::fmt;

pub use crate::parse::parse;

/// Represents application requirements for admin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsAdmin {
    /// The application will install per user.
    No,
    /// The application will install machine-wide.
    Yes,
    /// The application will install machine-wide if permissions allow, else
    /// will install per-user.
    Prefers,
}

impl fmt::Display for NeedsAdmin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NeedsAdmin::No => write!(f, "NeedsAdmin::kNo"),
            NeedsAdmin::Yes => write!(f, "NeedsAdmin::kYes"),
            NeedsAdmin::Prefers => write!(f, "NeedsAdmin::kPrefers"),
        }
    }
}

/// The attributes for one app, from a part of the metainstaller tag. An empty
/// string means the attribute was not in the tag for this app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppArgs {
    /// An ASCII-encoded lowercase string. Never empty.
    pub app_id: String,
    pub app_name: String,
    pub ap: String,
    pub encoded_installer_data: String,
    pub install_data_index: String,
    pub experiment_labels: String,
    pub untrusted_data: String,
    pub needs_admin: Option<NeedsAdmin>,
}

impl AppArgs {
    /// Makes an app with `app_id` lowercased. Returns `None` if `app_id` is
    /// empty, which base treats as a CHECK failure.
    pub fn new(app_id: &str) -> Option<Self> {
        if app_id.is_empty() {
            return None;
        }
        Some(Self {
            app_id: app_id.to_ascii_lowercase(),
            ..Self::default()
        })
    }
}

/// The "runtime mode" parsed from the metainstaller tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuntimeModeArgs {
    pub needs_admin: Option<NeedsAdmin>,
}

/// The attributes parsed from a metainstaller tag. An empty string means the
/// attribute was not in the tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagArgs {
    pub bundle_name: String,
    pub installation_id: String,
    pub brand_code: String,
    pub client_id: String,
    pub experiment_labels: String,
    pub referral_id: String,
    pub language: String,
    pub browser_type: Option<BrowserType>,
    pub flighting: Option<bool>,
    pub usage_stats_enable: Option<bool>,
    /// Apps to install.
    pub apps: Vec<AppArgs>,
    /// Present if the "runtime mode" was given on the command line.
    pub runtime_mode: Option<RuntimeModeArgs>,
    /// The original tag string.
    pub tag_string: String,
    /// Name and value pairs from the tag, in order.
    pub attributes: Vec<(String, String)>,
}

impl Default for TagArgs {
    fn default() -> Self {
        Self {
            bundle_name: String::new(),
            installation_id: String::new(),
            brand_code: String::new(),
            client_id: String::new(),
            experiment_labels: String::new(),
            referral_id: String::new(),
            language: String::new(),
            browser_type: None,
            // The C++ default is `false`, not "unset".
            flighting: Some(false),
            usage_stats_enable: None,
            apps: Vec::new(),
            runtime_mode: None,
            tag_string: String::new(),
            attributes: Vec::new(),
        }
    }
}

/// Browser to restart on install. Values must match the enum in
/// `google_update_idl.idl`. Add new browsers at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserType {
    Unknown = 0,
    Default = 1,
    InternetExplorer = 2,
    Firefox = 3,
    Chrome = 4,
}

/// The C++ enum's `kMax`: the first value after the last browser.
pub const BROWSER_TYPE_MAX: i32 = 5;

impl BrowserType {
    /// Maps a value that is below `BROWSER_TYPE_MAX` to its browser. Returns
    /// `None` for other values.
    pub fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(BrowserType::Unknown),
            1 => Some(BrowserType::Default),
            2 => Some(BrowserType::InternetExplorer),
            3 => Some(BrowserType::Firefox),
            4 => Some(BrowserType::Chrome),
            _ => None,
        }
    }
}

impl fmt::Display for BrowserType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BrowserType::Unknown => write!(f, "TagArgs::BrowserType::kUnknown"),
            BrowserType::Default => write!(f, "TagArgs::BrowserType::kDefault"),
            BrowserType::InternetExplorer => {
                write!(f, "TagArgs::BrowserType::kInternetExplorer")
            }
            BrowserType::Firefox => write!(f, "TagArgs::BrowserType::kFirefox"),
            BrowserType::Chrome => write!(f, "TagArgs::BrowserType::kChrome"),
        }
    }
}

/// Why the parser failed. `Success` means it did not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorCode {
    /// Parsing succeeded.
    Success,
    /// The attribute's name is not a known arg.
    UnrecognizedName,
    /// The tag has a disallowed character. See the `/` check in `parse`.
    TagIsInvalid,
    /// All attributes need a value.
    AttributeMustHaveValue,
    /// An app attribute came before an app id.
    AppAppIdNotSpecified,
    /// The app's experiment label cannot be whitespace.
    AppExperimentLabelsCannotBeWhitespace,
    /// The app id is not ASCII.
    AppAppIdIsNotValid,
    /// The app name cannot be whitespace.
    AppAppNameCannotBeWhitespace,
    /// The needsadmin value must be "yes", "no", or "prefers".
    AppNeedsAdminValueIsInvalid,
    /// No app matches the app id of the installer data.
    AppInstallerDataAppIdNotFound,
    /// Installer data came before any app id.
    AppInstallerDataInstallerDataCannotBeSpecifiedBeforeAppId,
    /// The bundle name cannot be whitespace.
    GlobalBundleNameCannotBeWhitespace,
    /// The updater experiment label cannot be whitespace.
    GlobalExperimentLabelsCannotBeWhitespace,
    /// The browser type is not an integer, or is negative.
    GlobalBrowserTypeIsInvalid,
    /// The flighting value is not a boolean.
    GlobalFlightingValueIsNotABoolean,
    /// The usage stats value must be 0, 1 or 2.
    GlobalUsageStatsValueIsInvalid,
    /// The runtime value must be "true", "persist" or "false".
    GlobalRuntimeModeValueIsInvalid,
    /// The needsadmin value must be "yes", "no", or "prefers".
    RuntimeModeNeedsAdminValueIsInvalid,
    /// No tag was found in binary or other content.
    TagNotFound,
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            ErrorCode::Success => "kSuccess",
            ErrorCode::UnrecognizedName => "kUnrecognizedName",
            ErrorCode::TagIsInvalid => "kTagIsInvalid",
            ErrorCode::AttributeMustHaveValue => "kAttributeMustHaveValue",
            ErrorCode::AppAppIdNotSpecified => "kApp_AppIdNotSpecified",
            ErrorCode::AppExperimentLabelsCannotBeWhitespace => {
                "kApp_ExperimentLabelsCannotBeWhitespace"
            }
            ErrorCode::AppAppIdIsNotValid => "kApp_AppIdIsNotValid",
            ErrorCode::AppAppNameCannotBeWhitespace => "kApp_AppNameCannotBeWhitespace",
            ErrorCode::AppNeedsAdminValueIsInvalid => "kApp_NeedsAdminValueIsInvalid",
            ErrorCode::AppInstallerDataAppIdNotFound => "kAppInstallerData_AppIdNotFound",
            ErrorCode::AppInstallerDataInstallerDataCannotBeSpecifiedBeforeAppId => {
                "kAppInstallerData_InstallerDataCannotBeSpecifiedBeforeAppId"
            }
            ErrorCode::GlobalBundleNameCannotBeWhitespace => "kGlobal_BundleNameCannotBeWhitespace",
            ErrorCode::GlobalExperimentLabelsCannotBeWhitespace => {
                "kGlobal_ExperimentLabelsCannotBeWhitespace"
            }
            ErrorCode::GlobalBrowserTypeIsInvalid => "kGlobal_BrowserTypeIsInvalid",
            ErrorCode::GlobalFlightingValueIsNotABoolean => "kGlobal_FlightingValueIsNotABoolean",
            ErrorCode::GlobalUsageStatsValueIsInvalid => "kGlobal_UsageStatsValueIsInvalid",
            ErrorCode::GlobalRuntimeModeValueIsInvalid => "kGlobal_RuntimeModeValueIsInvalid",
            ErrorCode::RuntimeModeNeedsAdminValueIsInvalid => {
                "kRuntimeMode_NeedsAdminValueIsInvalid"
            }
            ErrorCode::TagNotFound => "kTagNotFound",
        };
        write!(f, "ErrorCode::{name}")
    }
}

/// The magic signature that starts a binary tag: "Gact2.0Omaha".
pub const TAG_MAGIC_UTF8: &[u8; 12] = b"Gact2.0Omaha";

/// Longest tag string that can be written into a binary. No null terminator is
/// counted, because the binary format stores the size.
pub const MAX_TAG_STRING_BYTES: usize = 8192;

/// Size of the binary tag header: the magic signature and a 2-byte big-endian
/// length.
pub const TAG_HEADER_BYTES: usize = TAG_MAGIC_UTF8.len() + 2;

/// Longest binary tag, including the header.
pub const MAX_BINARY_TAG_BYTES: usize = TAG_HEADER_BYTES + MAX_TAG_STRING_BYTES;

/// Default padded size of the tag space when writing a tag into a binary.
pub const DEFAULT_BINARY_TAG_BYTES: usize = MAX_BINARY_TAG_BYTES;
const _: () = assert!(DEFAULT_BINARY_TAG_BYTES == 8206);

/// Result of looking for a tag in a buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadTagResult {
    NoTagFound,
    InvalidTag {
        /// Offset of the "Gact2.0Omaha" signature.
        offset: usize,
    },
    ValidTag {
        /// Offset of the "Gact2.0Omaha" signature.
        offset: usize,
        /// The tag data, without the signature and length bytes.
        data: String,
    },
}

/// Format-specific work for a binary that can carry a tag. The PE, MSI and PKG
/// readers implement this in other crates.
pub trait BinaryFormat {
    /// Returns the tag bytes in the file, if the file has a tag.
    fn tag(&self) -> Option<Vec<u8>>;
    /// Returns the file contents with `tag` written in. Returns `None` on
    /// failure.
    fn set_tag(&self, tag: &[u8]) -> Option<Vec<u8>>;
}

/// Makes the binary form of `tag_string`: the magic signature, a 2-byte
/// big-endian length, then the string. Lengths over 65535 keep only their low
/// 16 bits, as in C++.
pub fn get_tag_from_tag_string(tag_string: &str) -> Vec<u8> {
    let len = (tag_string.len() & 0xFFFF) as u16;
    let mut tag = Vec::with_capacity(TAG_HEADER_BYTES + tag_string.len());
    tag.extend_from_slice(TAG_MAGIC_UTF8);
    tag.extend_from_slice(&len.to_be_bytes());
    tag.extend_from_slice(tag_string.as_bytes());
    tag
}

/// Finds the last binary tag in `buffer`. Returns the offset and the data,
/// or an error state if the tag is cut off.
pub fn read_tag_and_offset(buffer: &[u8]) -> ReadTagResult {
    // The last signature wins, as in base's find_end.
    let Some(magic_offset) = buffer
        .windows(TAG_MAGIC_UTF8.len())
        .rposition(|window| window == TAG_MAGIC_UTF8)
    else {
        return ReadTagResult::NoTagFound;
    };
    let taglen_offset = magic_offset + TAG_MAGIC_UTF8.len();

    let mut reader =
        chromium_base::bytes::Reader::new(buffer.get(taglen_offset..).unwrap_or_default());
    let Some(tag_len) = reader.u16_be() else {
        return ReadTagResult::InvalidTag {
            offset: magic_offset,
        };
    };
    let Some(tag_span) = reader.read(usize::from(tag_len)) else {
        return ReadTagResult::InvalidTag {
            offset: magic_offset,
        };
    };
    ReadTagResult::ValidTag {
        offset: magic_offset,
        data: String::from_utf8_lossy(tag_span).into_owned(),
    }
}

/// Returns the data of the last binary tag in `buffer`, or an empty string.
pub fn read_tag(buffer: &[u8]) -> String {
    match read_tag_and_offset(buffer) {
        ReadTagResult::ValidTag { data, .. } => data,
        _ => String::new(),
    }
}

/// Reads the tag from a buffer, as `ParseTagBuffer` does. Returns an empty
/// string for an empty buffer.
pub fn tag_from_buffer(buffer: &[u8]) -> String {
    if buffer.is_empty() {
        return String::new();
    }
    read_tag(buffer)
}

/// Reads the tag string from a binary, or returns an empty string.
pub fn binary_read_tag_string(binary: Option<&dyn BinaryFormat>) -> String {
    binary
        .and_then(|binary| binary.tag())
        .map(|tag| read_tag(&tag))
        .unwrap_or_default()
}

/// Reads and parses the tag of a binary. Returns `None` if the binary has no
/// tag, or the tag does not parse.
pub fn binary_read_tag(binary: Option<&dyn BinaryFormat>) -> Option<TagArgs> {
    let tag_string = binary_read_tag_string(binary);
    if tag_string.is_empty() {
        return None;
    }
    let mut tag_args = TagArgs::default();
    if parse(&tag_string, None, &mut tag_args) != ErrorCode::Success {
        return None;
    }
    Some(tag_args)
}

/// Builds the new binary contents for `tag_string`, as `BinaryWriteTag` does
/// before it writes the file. An empty `tag_string` writes an empty tag.
///
/// `padded_length` is the minimum size of the tag space. The tag is zero
/// padded up to it, and it is never truncated. If `padded_length` is 0 or
/// less, there is no padding.
pub fn binary_write_tag_contents(
    binary: Option<&dyn BinaryFormat>,
    tag_string: &str,
    padded_length: i32,
) -> Option<Vec<u8>> {
    let binary = binary?;

    if !tag_string.is_empty() {
        if tag_string.len() > MAX_TAG_STRING_BYTES {
            return None;
        }
        let mut tag_args = TagArgs::default();
        if parse(tag_string, None, &mut tag_args) != ErrorCode::Success {
            return None;
        }
    }

    let mut tag_contents = get_tag_from_tag_string(tag_string);
    if let Ok(padded_size) = usize::try_from(padded_length) {
        if padded_size > 0 && tag_contents.len() < padded_size {
            tag_contents.resize(padded_size, 0);
        }
    }

    binary.set_tag(&tag_contents)
}

/// Helpers that work on positions in a buffer. The C++ versions work on
/// iterators. Here `it` and `end` are byte offsets.
pub mod internal {
    /// Moves `it` forward by `distance`, but never past `end`. If `it` is
    /// already at or past `end`, returns `end`.
    pub fn advance_it(it: usize, distance: usize, end: usize) -> usize {
        if it >= end {
            return end;
        }
        it + distance.min(end - it)
    }

    /// Returns true if the `size` bytes at `it` are all before `end`. `size`
    /// must be greater than 0.
    pub fn check_range(it: usize, size: usize, end: usize) -> bool {
        if it >= end || size == 0 {
            return false;
        }
        size <= end - it
    }
}
