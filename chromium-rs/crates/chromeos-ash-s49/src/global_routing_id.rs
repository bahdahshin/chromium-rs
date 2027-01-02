// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `base::Pickle` conversions of `GlobalRenderFrameHostToken` in
//! `content/browser/renderer_host/global_routing_id.cc`.
//!
//! `GlobalRenderFrameHostId::WriteIntoTrace` is not ported: it writes a
//! Perfetto trace proto, which is tracing output.

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoUnguessableToken;
use chromium_mojom::third_party::blink::public::mojom::tokens::tokens::LocalFrameToken;
use content_public_s1::global_routing_id::GlobalRenderFrameHostToken;

/// The `base::Pickle` conversions of `GlobalRenderFrameHostToken`.
pub trait GlobalRenderFrameHostTokenPickle: Sized {
    /// `GlobalRenderFrameHostToken::ToPickle`: writes the child ID as an int,
    /// then the high and the low half of the frame token.
    fn to_pickle(&self) -> Pickle;

    /// `GlobalRenderFrameHostToken::FromPickle`. Returns `None` when the
    /// pickle is too short or the frame token is zero.
    fn from_pickle(pickle: &Pickle) -> Option<Self>;
}

impl GlobalRenderFrameHostTokenPickle for GlobalRenderFrameHostToken {
    fn to_pickle(&self) -> Pickle {
        let mut pickle = Pickle::new();
        pickle.write_int(self.child_id);
        pickle.write_u64(self.frame_token.value.high);
        pickle.write_u64(self.frame_token.value.low);
        pickle
    }

    fn from_pickle(pickle: &Pickle) -> Option<Self> {
        let mut iterator: PickleIterator<'_> = pickle.iter();
        let child_id = iterator.read_int()?;
        let high = iterator.read_u64()?;
        let low = iterator.read_u64()?;
        // A zero token is not a valid frame token.
        let deserialized = UnguessableToken::deserialize(high, low)?;
        let token = deserialized.token();
        Some(GlobalRenderFrameHostToken {
            child_id,
            frame_token: LocalFrameToken {
                value: MojoUnguessableToken {
                    high: token.high,
                    low: token.low,
                },
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::token::TestRandom;

    use super::*;

    fn random_local_frame_token() -> LocalFrameToken {
        // `blink::LocalFrameToken()` creates a new random token.
        let random = TestRandom(Cell::new(0x1234_5678));
        let token = UnguessableToken::create(&random).token();
        LocalFrameToken {
            value: MojoUnguessableToken {
                high: token.high,
                low: token.low,
            },
        }
    }

    #[test]
    fn rfh_token_pickle_conversions() {
        let token_1 = GlobalRenderFrameHostToken {
            child_id: 0xfedc_ba09_u32 as i32,
            frame_token: random_local_frame_token(),
        };
        let pickle_1 = token_1.to_pickle();
        let token_2 = GlobalRenderFrameHostToken::from_pickle(&pickle_1);
        assert!(token_2.is_some());
        let token_2 = token_2.expect("token_2 was checked above");
        assert_eq!(token_1, token_2);

        let pickle_2 = token_2.to_pickle();
        let token_3 = GlobalRenderFrameHostToken::from_pickle(&pickle_2);
        assert!(token_3.is_some());
        assert_eq!(Some(token_2), token_3);
    }

    #[test]
    fn invalid_pickle_conversion_missing_child_id() {
        let mut pickle = Pickle::new();
        pickle.write_u64(1_234_567_890);
        pickle.write_u64(9_876_543_210);
        assert!(GlobalRenderFrameHostToken::from_pickle(&pickle).is_none());
    }

    #[test]
    fn invalid_pickle_conversion_missing_frame_token() {
        let mut pickle = Pickle::new();
        pickle.write_int(0xfedc_ba09_u32 as i32);
        assert!(GlobalRenderFrameHostToken::from_pickle(&pickle).is_none());
    }

    #[test]
    fn invalid_pickle_conversion_half_frame_token() {
        let mut pickle = Pickle::new();
        pickle.write_int(0xfedc_ba09_u32 as i32);
        pickle.write_u64(1_234_567_890);
        assert!(GlobalRenderFrameHostToken::from_pickle(&pickle).is_none());
    }

    #[test]
    fn invalid_pickle_conversion_zero_frame_token() {
        let mut pickle = Pickle::new();
        pickle.write_int(0xfedc_ba09_u32 as i32);
        pickle.write_u64(0);
        pickle.write_u64(0);
        assert!(GlobalRenderFrameHostToken::from_pickle(&pickle).is_none());
    }
}
