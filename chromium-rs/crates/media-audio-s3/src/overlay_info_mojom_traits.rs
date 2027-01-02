// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/overlay_info_mojom_traits.h` and `.cc`.
//!
//! The C++ `StructTraits` getters become [`to_mojom`], and `Read` becomes
//! [`from_mojom`]. The C++ `Read` fails when the routing token is present but
//! all zero. The Rust version returns `None` then, and the caller rejects the
//! message, as the C++ does.

use chromium_base::token::UnguessableToken;
use chromium_mojom::media::mojo::mojom::media_types::OverlayInfo as MojomOverlayInfo;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojomUnguessableToken;
use media_base_s4::overlay_info::OverlayInfo;

/// The mojom form of `OverlayInfo`, written from the C++ getters.
pub fn to_mojom(input: &OverlayInfo) -> MojomOverlayInfo {
    MojomOverlayInfo {
        routing_token: input.routing_token.map(|token| {
            let token = token.token();
            MojomUnguessableToken {
                high: token.high,
                low: token.low,
            }
        }),
        is_fullscreen: input.is_fullscreen,
        is_persistent_video: input.is_persistent_video,
    }
}

/// `StructTraits::Read`. `None` if the routing token is all zero.
pub fn from_mojom(input: &MojomOverlayInfo) -> Option<OverlayInfo> {
    let routing_token = match &input.routing_token {
        None => None,
        Some(token) => Some(UnguessableToken::deserialize(token.high, token.low)?),
    };
    Some(OverlayInfo {
        routing_token,
        is_fullscreen: input.is_fullscreen,
        is_persistent_video: input.is_persistent_video,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_and_deserialize() {
        let input = OverlayInfo {
            routing_token: UnguessableToken::deserialize(0x1234, 0x5678),
            is_fullscreen: true,
            is_persistent_video: true,
        };
        let output = from_mojom(&to_mojom(&input));
        assert_eq!(Some(input), output);
    }

    #[test]
    fn serialize_and_deserialize_no_token() {
        let input = OverlayInfo {
            routing_token: None,
            is_fullscreen: false,
            is_persistent_video: false,
        };
        let output = from_mojom(&to_mojom(&input));
        assert_eq!(Some(input), output);
    }

    #[test]
    fn zero_token_is_rejected() {
        let input = MojomOverlayInfo {
            routing_token: Some(MojomUnguessableToken { high: 0, low: 0 }),
            is_fullscreen: false,
            is_persistent_video: false,
        };
        assert_eq!(None, from_mojom(&input));
    }
}
