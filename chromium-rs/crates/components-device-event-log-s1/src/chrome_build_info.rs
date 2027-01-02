// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/fcm/engine/chrome_build_info.{h,cc}`: the build
//! platform, channel and version that the FCM checkin request sends.
//!
//! The C++ `ToCheckinProtoVersion` writes into the `ChromeBuildProto` message
//! of `google_apis/gcm/protocol/android_checkin.proto`, which `chromium-proto`
//! does not generate.
//! [`ChromeBuildProto`] is the trait with the three setters that it calls.
//! The enum numbers are those of that `.proto` file.
//!
//! The C++ build flags select one platform. The port takes the flag as a
//! parameter for the Linux and ChromeOS branches, which are the ones that
//! apply here. The Windows, macOS, iOS and Android branches are left out.

use components_feature_engagement_s1::version_info_with_user_agent::BaseVersionInfo;

/// `version_info::Channel`, the release channel of the build. The C++ header
/// `base/version_info/channel.h` is in no crate, so the enum is here, with the
/// C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VersionInfoChannel {
    Unknown,
    Canary,
    Dev,
    Beta,
    Stable,
}

/// `fcm::ChromePlatform`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromePlatform {
    Win,
    Mac,
    Linux,
    Cros,
    Ios,
    Android,
    #[default]
    Unspecified,
}

/// `fcm::ChromeChannel`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromeChannel {
    Stable,
    Beta,
    Dev,
    Canary,
    #[default]
    Unknown,
}

/// `fcm::ChromeBuildInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeBuildInfo {
    pub platform: ChromePlatform,
    pub channel: ChromeChannel,
    pub version: String,
    pub product_category_for_subtypes: String,
}

/// `checkin_proto::ChromeBuildProto::Platform`, with the numbers of the
/// `.proto` file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeBuildProtoPlatform {
    Win = 1,
    Mac = 2,
    Linux = 3,
    Cros = 4,
    Ios = 5,
    Android = 6,
}

/// `checkin_proto::ChromeBuildProto::Channel`, with the numbers of the `.proto`
/// file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChromeBuildProtoChannel {
    Stable = 1,
    Beta = 2,
    Dev = 3,
    Canary = 4,
    Unknown = 5,
}

/// The setters of `checkin_proto::ChromeBuildProto` that
/// [`to_checkin_proto_version`] calls.
pub trait ChromeBuildProto {
    /// `set_platform`.
    fn set_platform(&mut self, platform: ChromeBuildProtoPlatform);
    /// `set_channel`.
    fn set_channel(&mut self, channel: ChromeBuildProtoChannel);
    /// `set_chrome_version`.
    fn set_chrome_version(&mut self, version: &str);
}

/// Whether the build that this crate stands for is a ChromeOS build. The C++
/// build flags make a Linux build or a ChromeOS build; this port is a Linux
/// build.
const BUILD_IS_CHROMEOS: bool = false;

/// `GetPlatform()` for the Linux and ChromeOS builds. Every other build is
/// treated as Linux, as in the C++ code.
pub fn get_platform(is_chromeos: bool) -> ChromePlatform {
    if is_chromeos {
        ChromePlatform::Cros
    } else {
        ChromePlatform::Linux
    }
}

/// `GetChannel`.
pub fn get_channel(channel: VersionInfoChannel) -> ChromeChannel {
    match channel {
        VersionInfoChannel::Unknown => ChromeChannel::Unknown,
        VersionInfoChannel::Canary => ChromeChannel::Canary,
        VersionInfoChannel::Dev => ChromeChannel::Dev,
        VersionInfoChannel::Beta => ChromeChannel::Beta,
        VersionInfoChannel::Stable => ChromeChannel::Stable,
    }
}

/// `GetChromeBuildInfo`. The version is `version_info::GetVersionNumber()`,
/// which `version_info` supplies.
pub fn get_chrome_build_info(
    version_info: &dyn BaseVersionInfo,
    channel: VersionInfoChannel,
    product_category_for_subtypes: &str,
) -> ChromeBuildInfo {
    ChromeBuildInfo {
        platform: get_platform(BUILD_IS_CHROMEOS),
        channel: get_channel(channel),
        version: version_info.version_number(),
        product_category_for_subtypes: product_category_for_subtypes.to_owned(),
    }
}

/// `ToCheckinProtoVersion`: writes the platform, the channel and the version
/// of `chrome_build_info` into `android_build_info`.
pub fn to_checkin_proto_version(
    chrome_build_info: &ChromeBuildInfo,
    android_build_info: &mut dyn ChromeBuildProto,
) {
    let platform = match chrome_build_info.platform {
        ChromePlatform::Win => ChromeBuildProtoPlatform::Win,
        ChromePlatform::Mac => ChromeBuildProtoPlatform::Mac,
        ChromePlatform::Linux => ChromeBuildProtoPlatform::Linux,
        ChromePlatform::Ios => ChromeBuildProtoPlatform::Ios,
        ChromePlatform::Android => ChromeBuildProtoPlatform::Android,
        ChromePlatform::Cros => ChromeBuildProtoPlatform::Cros,
        // For an unknown platform, the build info is reported as Linux.
        ChromePlatform::Unspecified => ChromeBuildProtoPlatform::Linux,
    };
    android_build_info.set_platform(platform);

    let channel = match chrome_build_info.channel {
        ChromeChannel::Stable => ChromeBuildProtoChannel::Stable,
        ChromeChannel::Beta => ChromeBuildProtoChannel::Beta,
        ChromeChannel::Dev => ChromeBuildProtoChannel::Dev,
        ChromeChannel::Canary => ChromeBuildProtoChannel::Canary,
        ChromeChannel::Unknown => ChromeBuildProtoChannel::Unknown,
    };
    android_build_info.set_channel(channel);
    android_build_info.set_chrome_version(&chrome_build_info.version);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The proto message of the tests: it keeps the values that were set.
    #[derive(Default)]
    struct FakeBuildProto {
        platform: Option<ChromeBuildProtoPlatform>,
        channel: Option<ChromeBuildProtoChannel>,
        chrome_version: Option<String>,
    }

    impl ChromeBuildProto for FakeBuildProto {
        fn set_platform(&mut self, platform: ChromeBuildProtoPlatform) {
            self.platform = Some(platform);
        }
        fn set_channel(&mut self, channel: ChromeBuildProtoChannel) {
            self.channel = Some(channel);
        }
        fn set_chrome_version(&mut self, version: &str) {
            self.chrome_version = Some(version.to_owned());
        }
    }

    /// Stands in for `version_info::GetVersionNumber()`.
    struct FakeVersionInfo;

    impl BaseVersionInfo for FakeVersionInfo {
        fn version_number(&self) -> String {
            "130.0.0.0".to_owned()
        }
        fn major_version_number(&self) -> String {
            "130".to_owned()
        }
    }

    #[test]
    fn to_checkin_proto_version() {
        let info = ChromeBuildInfo {
            platform: ChromePlatform::Mac,
            channel: ChromeChannel::Beta,
            version: "130.0.1.0".to_owned(),
            product_category_for_subtypes: "com.chrome.macosx".to_owned(),
        };
        let mut proto = FakeBuildProto::default();
        super::to_checkin_proto_version(&info, &mut proto);
        assert_eq!(Some(ChromeBuildProtoPlatform::Mac), proto.platform);
        assert_eq!(Some(ChromeBuildProtoChannel::Beta), proto.channel);
        assert_eq!(Some("130.0.1.0".to_owned()), proto.chrome_version);
    }

    #[test]
    fn unspecified_platform_defaults_to_linux() {
        let info = ChromeBuildInfo {
            platform: ChromePlatform::Unspecified,
            channel: ChromeChannel::Stable,
            version: "130.0.0.0".to_owned(),
            product_category_for_subtypes: String::new(),
        };
        let mut proto = FakeBuildProto::default();
        super::to_checkin_proto_version(&info, &mut proto);
        assert_eq!(Some(ChromeBuildProtoPlatform::Linux), proto.platform);
        assert_eq!(Some(ChromeBuildProtoChannel::Stable), proto.channel);
    }

    #[test]
    fn every_platform_and_channel_maps_to_its_proto_number() {
        let platforms = [
            (ChromePlatform::Win, 1),
            (ChromePlatform::Mac, 2),
            (ChromePlatform::Linux, 3),
            (ChromePlatform::Cros, 4),
            (ChromePlatform::Ios, 5),
            (ChromePlatform::Android, 6),
        ];
        for (platform, number) in platforms {
            let info = ChromeBuildInfo {
                platform,
                ..ChromeBuildInfo::default()
            };
            let mut proto = FakeBuildProto::default();
            super::to_checkin_proto_version(&info, &mut proto);
            assert_eq!(Some(number), proto.platform.map(|platform| platform as i32));
        }
        let channels = [
            (ChromeChannel::Stable, 1),
            (ChromeChannel::Beta, 2),
            (ChromeChannel::Dev, 3),
            (ChromeChannel::Canary, 4),
            (ChromeChannel::Unknown, 5),
        ];
        for (channel, number) in channels {
            let info = ChromeBuildInfo {
                channel,
                ..ChromeBuildInfo::default()
            };
            let mut proto = FakeBuildProto::default();
            super::to_checkin_proto_version(&info, &mut proto);
            assert_eq!(Some(number), proto.channel.map(|channel| channel as i32));
        }
    }

    #[test]
    fn get_platform_for_linux_and_chromeos() {
        assert_eq!(ChromePlatform::Linux, get_platform(false));
        assert_eq!(ChromePlatform::Cros, get_platform(true));
    }

    #[test]
    fn get_channel_maps_every_channel() {
        assert_eq!(
            ChromeChannel::Unknown,
            get_channel(VersionInfoChannel::Unknown)
        );
        assert_eq!(
            ChromeChannel::Canary,
            get_channel(VersionInfoChannel::Canary)
        );
        assert_eq!(ChromeChannel::Dev, get_channel(VersionInfoChannel::Dev));
        assert_eq!(ChromeChannel::Beta, get_channel(VersionInfoChannel::Beta));
        assert_eq!(
            ChromeChannel::Stable,
            get_channel(VersionInfoChannel::Stable)
        );
    }

    #[test]
    fn get_chrome_build_info_fills_every_field() {
        let info = get_chrome_build_info(
            &FakeVersionInfo,
            VersionInfoChannel::Dev,
            "com.chrome.linux",
        );
        assert_eq!(
            ChromeBuildInfo {
                platform: ChromePlatform::Linux,
                channel: ChromeChannel::Dev,
                version: "130.0.0.0".to_owned(),
                product_category_for_subtypes: "com.chrome.linux".to_owned(),
            },
            info
        );
    }
}
