// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/proto_utils/client_metadata_utils.{h,cc}`.
//!
//! `version_info::GetProductName()` is `PRODUCT_NAME`, a value that the build
//! sets from its branding flags. No file of the tree holds it, so
//! [`create_client_metadata`] takes the product name as a parameter.
//!
//! The C++ `GetPlatformForProto()` reads `BUILDFLAG`s. The Rust port takes the
//! build platform as a [`BuildPlatform`]: ChromeOS and Linux are separate values
//! there, as they are in the C++.

use chromium_proto::components::private_ai::proto::private_ai::{
    ChromeClientMetadata, ChromeClientMetadata_Channel, ChromeClientMetadata_Platform,
    ClientMetadata, ClientMetadata_PlatformMetadataOneof,
};
use components_variations_s2::channel::Channel;

/// The operating system of the build, as the `BUILDFLAG(IS_...)` checks see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildPlatform {
    Windows,
    Mac,
    ChromeOs,
    Android,
    Ios,
    Linux,
    /// Any other build, which the C++ maps to `PLATFORM_UNKNOWN`.
    Other,
}

/// `ConvertChannelToProto`: maps a release channel to its proto value.
pub fn convert_channel_to_proto(channel: Channel) -> ChromeClientMetadata_Channel {
    match channel {
        Channel::Stable => ChromeClientMetadata_Channel::CHANNEL_STABLE,
        Channel::Beta => ChromeClientMetadata_Channel::CHANNEL_BETA,
        Channel::Dev => ChromeClientMetadata_Channel::CHANNEL_DEV,
        Channel::Canary => ChromeClientMetadata_Channel::CHANNEL_CANARY,
        Channel::Unknown => ChromeClientMetadata_Channel::CHANNEL_UNKNOWN,
    }
}

/// `GetPlatformForProto`, for a build on `platform`.
pub fn get_platform_for_proto_on(platform: BuildPlatform) -> ChromeClientMetadata_Platform {
    match platform {
        BuildPlatform::Windows => ChromeClientMetadata_Platform::PLATFORM_WINDOWS,
        BuildPlatform::Mac => ChromeClientMetadata_Platform::PLATFORM_MAC,
        BuildPlatform::ChromeOs => ChromeClientMetadata_Platform::PLATFORM_CHROMEOS,
        BuildPlatform::Android => ChromeClientMetadata_Platform::PLATFORM_ANDROID,
        BuildPlatform::Ios => ChromeClientMetadata_Platform::PLATFORM_IOS,
        BuildPlatform::Linux => ChromeClientMetadata_Platform::PLATFORM_LINUX,
        BuildPlatform::Other => ChromeClientMetadata_Platform::PLATFORM_UNKNOWN,
    }
}

/// `GetPlatformForProto` for the Linux build, which this crate targets.
pub fn get_platform_for_proto() -> ChromeClientMetadata_Platform {
    get_platform_for_proto_on(BuildPlatform::Linux)
}

/// `CreateClientMetadata`: the metadata of a client on `channel`, with the
/// product name `product_name` (`version_info::GetProductName()` in C++).
pub fn create_client_metadata(channel: Channel, product_name: &str) -> ClientMetadata {
    create_client_metadata_on(channel, product_name, BuildPlatform::Linux)
}

/// [`create_client_metadata`] for a build on `platform`.
pub fn create_client_metadata_on(
    channel: Channel,
    product_name: &str,
    platform: BuildPlatform,
) -> ClientMetadata {
    let chrome_client_metadata = ChromeClientMetadata {
        product_name: Some(product_name.to_string()),
        platform: Some(get_platform_for_proto_on(platform)),
        channel: Some(convert_channel_to_proto(channel)),
        unknown_fields: Vec::new(),
    };
    ClientMetadata {
        platform_metadata: Some(ClientMetadata_PlatformMetadataOneof::ChromeClientMetadata(
            chrome_client_metadata,
        )),
        unknown_fields: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_channel_to_proto_maps_every_channel() {
        assert_eq!(
            convert_channel_to_proto(Channel::Stable),
            ChromeClientMetadata_Channel::CHANNEL_STABLE
        );
        assert_eq!(
            convert_channel_to_proto(Channel::Beta),
            ChromeClientMetadata_Channel::CHANNEL_BETA
        );
        assert_eq!(
            convert_channel_to_proto(Channel::Dev),
            ChromeClientMetadata_Channel::CHANNEL_DEV
        );
        assert_eq!(
            convert_channel_to_proto(Channel::Canary),
            ChromeClientMetadata_Channel::CHANNEL_CANARY
        );
        assert_eq!(
            convert_channel_to_proto(Channel::Unknown),
            ChromeClientMetadata_Channel::CHANNEL_UNKNOWN
        );
    }

    #[test]
    fn get_platform_for_proto_matches_each_build_platform() {
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Windows),
            ChromeClientMetadata_Platform::PLATFORM_WINDOWS
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Mac),
            ChromeClientMetadata_Platform::PLATFORM_MAC
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::ChromeOs),
            ChromeClientMetadata_Platform::PLATFORM_CHROMEOS
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Android),
            ChromeClientMetadata_Platform::PLATFORM_ANDROID
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Ios),
            ChromeClientMetadata_Platform::PLATFORM_IOS
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Linux),
            ChromeClientMetadata_Platform::PLATFORM_LINUX
        );
        assert_eq!(
            get_platform_for_proto_on(BuildPlatform::Other),
            ChromeClientMetadata_Platform::PLATFORM_UNKNOWN
        );
        assert_eq!(
            get_platform_for_proto(),
            ChromeClientMetadata_Platform::PLATFORM_LINUX
        );
    }

    #[test]
    fn create_client_metadata_sets_product_platform_and_channel() {
        let metadata = create_client_metadata(Channel::Beta, "Chromium");
        assert!(metadata.has_chrome_client_metadata());
        let chrome_metadata = metadata.chrome_client_metadata();
        assert_eq!(chrome_metadata.product_name(), "Chromium");
        assert_eq!(chrome_metadata.platform(), get_platform_for_proto());
        assert_eq!(
            chrome_metadata.channel(),
            ChromeClientMetadata_Channel::CHANNEL_BETA
        );
    }
}
