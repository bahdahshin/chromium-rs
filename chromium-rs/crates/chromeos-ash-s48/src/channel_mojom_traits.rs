// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/mojom/channel_mojom_traits.h`: the enum traits
//! between `extensions::mojom::Channel` and `version_info::Channel`.
//!
//! The generated `extensions::mojom::Channel` is not in `chromium-mojom`, so
//! [`MojomChannel`] stands for it, with the five values of the C++ switch.
//! Every value of each side maps to the other side, so the C++ `NOTREACHED`
//! branches are not needed.

use components_variations_s2::channel::Channel;

/// `extensions::mojom::Channel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MojomChannel {
    Unknown,
    Canary,
    Dev,
    Beta,
    Stable,
}

/// `EnumTraits::ToMojom`.
pub fn channel_to_mojom(input: Channel) -> MojomChannel {
    match input {
        Channel::Unknown => MojomChannel::Unknown,
        Channel::Canary => MojomChannel::Canary,
        Channel::Dev => MojomChannel::Dev,
        Channel::Beta => MojomChannel::Beta,
        Channel::Stable => MojomChannel::Stable,
    }
}

/// `EnumTraits::FromMojom`.
pub fn channel_from_mojom(input: MojomChannel) -> Channel {
    match input {
        MojomChannel::Unknown => Channel::Unknown,
        MojomChannel::Canary => Channel::Canary,
        MojomChannel::Dev => Channel::Dev,
        MojomChannel::Beta => Channel::Beta,
        MojomChannel::Stable => Channel::Stable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_channel_round_trips() {
        for channel in [
            Channel::Unknown,
            Channel::Canary,
            Channel::Dev,
            Channel::Beta,
            Channel::Stable,
        ] {
            assert_eq!(channel, channel_from_mojom(channel_to_mojom(channel)));
        }
    }

    #[test]
    fn values_map_to_their_names() {
        assert_eq!(MojomChannel::Unknown, channel_to_mojom(Channel::Unknown));
        assert_eq!(MojomChannel::Canary, channel_to_mojom(Channel::Canary));
        assert_eq!(MojomChannel::Dev, channel_to_mojom(Channel::Dev));
        assert_eq!(MojomChannel::Beta, channel_to_mojom(Channel::Beta));
        assert_eq!(MojomChannel::Stable, channel_to_mojom(Channel::Stable));
    }
}
