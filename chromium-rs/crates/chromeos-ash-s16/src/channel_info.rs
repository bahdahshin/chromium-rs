// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/channel/channel_info.{h,cc}` and of
//! `channel_to_enum.{h,cc}`, which `channel_info.cc` uses in its branded build.
//!
//! The Chromium build is not branded, so [`GOOGLE_CHROME_BRANDING`] is `false`:
//! the channel is [`Channel::Unknown`] and the name is empty. The branded code
//! is written and compiled, but is not run.

use std::cell::Cell;

use crate::sys_info::get_lsb_release_value;
use crate::version_info_channel::Channel;

/// `BUILDFLAG(GOOGLE_CHROME_BRANDING)`. The Chromium build is not branded.
pub const GOOGLE_CHROME_BRANDING: bool = false;

/// The key of the release track in the lsb-release file.
pub const CHROMEOS_RELEASE_TRACK: &str = "CHROMEOS_RELEASE_TRACK";
/// The value of the canary channel in the release track.
pub const RELEASE_CHANNEL_CANARY: &str = "canary-channel";
/// The value of the dev channel in the release track.
pub const RELEASE_CHANNEL_DEV: &str = "dev-channel";
/// The value of the beta channel in the release track.
pub const RELEASE_CHANNEL_BETA: &str = "beta-channel";
/// The value of the stable channel in the release track.
pub const RELEASE_CHANNEL_STABLE: &str = "stable-channel";
/// The value of the long-term-candidate channel in the release track.
pub const RELEASE_CHANNEL_LTC: &str = "ltc-channel";
/// The value of the long-term-support channel in the release track.
pub const RELEASE_CHANNEL_LTS: &str = "lts-channel";

thread_local! {
    /// `g_chromeos_channel` with `is_channel_set`: `Some` once it was set.
    static CHROMEOS_CHANNEL: Cell<Option<Channel>> = const { Cell::new(None) };
}

/// `ChannelToEnum`: maps the release track to a channel.
pub fn channel_to_enum(channel: &str) -> Channel {
    if channel == RELEASE_CHANNEL_STABLE {
        Channel::Stable
    } else if channel == RELEASE_CHANNEL_BETA {
        Channel::Beta
    } else if channel == RELEASE_CHANNEL_DEV {
        Channel::Dev
    } else if channel == RELEASE_CHANNEL_CANARY {
        Channel::Canary
    } else if channel == RELEASE_CHANNEL_LTC || channel == RELEASE_CHANNEL_LTS {
        Channel::Stable
    } else {
        Channel::Unknown
    }
}

/// `ash::GetChannelName()`. For a branded build this is the modifier of the
/// channel (`"canary"`, `"dev"` or `"beta"`, `""` for stable and `"unknown"`
/// when the channel is not known). For a build that is not branded it is `""`.
pub fn get_channel_name() -> String {
    if GOOGLE_CHROME_BRANDING {
        channel_name_of(get_channel())
    } else {
        String::new()
    }
}

/// The name of the modifier of `channel`, as the branded `GetChannelName` gives
/// it.
fn channel_name_of(channel: Channel) -> String {
    match channel {
        Channel::Stable => String::new(),
        Channel::Beta => "beta".to_string(),
        Channel::Dev => "dev".to_string(),
        Channel::Canary => "canary".to_string(),
        _ => "unknown".to_string(),
    }
}

/// `ash::GetChannel()`. For a build that is not branded, or a branded build
/// whose channel cannot be determined, this is [`Channel::Unknown`]. The
/// channel is read once, when it is first known.
pub fn get_channel() -> Channel {
    if let Some(channel) = CHROMEOS_CHANNEL.with(Cell::get) {
        return channel;
    }
    if GOOGLE_CHROME_BRANDING {
        if let Some(track) = get_lsb_release_value(CHROMEOS_RELEASE_TRACK) {
            let channel = channel_to_enum(&track);
            CHROMEOS_CHANNEL.with(|cell| cell.set(Some(channel)));
            return channel;
        }
    }
    Channel::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_channel_is_unknown_when_not_branded() {
        // The C++ test sets the track to canary. A build that is not branded
        // never reads the release file, so the expected value is UNKNOWN, as in
        // the C++ `#else` branch.
        crate::sys_info::set_lsb_release_for_test("CHROMEOS_RELEASE_TRACK=canary-channel");
        assert_eq!(get_channel(), Channel::Unknown);
    }

    #[test]
    fn get_channel_name_is_empty_when_not_branded() {
        // The C++ test sets the track to dev. A build that is not branded
        // never reads the release file, so the expected name is empty, as in
        // the C++ `#else` branch.
        crate::sys_info::set_lsb_release_for_test("CHROMEOS_RELEASE_TRACK=dev-channel");
        assert_eq!(get_channel_name(), "");
    }

    #[test]
    fn channel_to_enum_maps_each_track() {
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_CANARY), Channel::Canary);
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_DEV), Channel::Dev);
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_BETA), Channel::Beta);
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_STABLE), Channel::Stable);
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_LTC), Channel::Stable);
        assert_eq!(channel_to_enum(RELEASE_CHANNEL_LTS), Channel::Stable);
        assert_eq!(channel_to_enum("unknown-track"), Channel::Unknown);
    }

    #[test]
    fn channel_name_of_each_channel() {
        assert_eq!(channel_name_of(Channel::Stable), "");
        assert_eq!(channel_name_of(Channel::Beta), "beta");
        assert_eq!(channel_name_of(Channel::Dev), "dev");
        assert_eq!(channel_name_of(Channel::Canary), "canary");
        assert_eq!(channel_name_of(Channel::Unknown), "unknown");
    }
}
