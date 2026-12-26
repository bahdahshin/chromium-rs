// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/version_utils.{h,cc}`.
//!
//! The C++ reads `version_info::GetVersionNumber()`, `IsOfficialBuild()` and the
//! branding macro. Those are not in the crates, so the caller passes them in.

use chromium_proto::third_party::metrics_proto::system_profile::SystemProfileProto_Channel;

/// `version_info::Channel`, as far as the protobuf conversion needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionChannel {
    Unknown,
    Canary,
    Dev,
    Beta,
    Stable,
}

/// Builds a string with the Chrome app version, suffixed by "-64" on 64-bit
/// platforms, and "-devel" unless the build is an official build of Chrome.
///
/// `version_number` is `version_info::GetVersionNumber()`, `is_chrome_branded`
/// is `GOOGLE_CHROME_BRANDING`, and `is_official_build` is
/// `version_info::IsOfficialBuild()`.
pub fn get_version_string(
    version_number: &str,
    is_chrome_branded: bool,
    is_official_build: bool,
) -> String {
    let mut version = version_number.to_string();
    if cfg!(target_pointer_width = "64") {
        version.push_str("-64");
    }
    if !is_chrome_branded || !is_official_build {
        version.push_str("-devel");
    }
    version
}

/// Translates a [`VersionChannel`] to the equivalent
/// `SystemProfileProto::Channel`.
pub fn as_protobuf_channel(channel: VersionChannel) -> SystemProfileProto_Channel {
    match channel {
        VersionChannel::Unknown => SystemProfileProto_Channel::CHANNEL_UNKNOWN,
        VersionChannel::Canary => SystemProfileProto_Channel::CHANNEL_CANARY,
        VersionChannel::Dev => SystemProfileProto_Channel::CHANNEL_DEV,
        VersionChannel::Beta => SystemProfileProto_Channel::CHANNEL_BETA,
        VersionChannel::Stable => SystemProfileProto_Channel::CHANNEL_STABLE,
    }
}

/// Gets Chrome's package name in Android Chrome. The port is not built for
/// Android, so this is always the empty string, as on the other platforms.
pub fn get_app_package_name() -> String {
    String::new()
}

/// Gets the operating system name on Linux and ChromeOS. Chrome OS is "CrOS";
/// other systems give `base::SysInfo::OperatingSystemName()`, which is "Linux"
/// here. Windows, macOS and Android names are not ported.
pub fn get_operating_system_name(is_chromeos: bool) -> String {
    if is_chromeos {
        "CrOS".to_string()
    } else {
        "Linux".to_string()
    }
}
