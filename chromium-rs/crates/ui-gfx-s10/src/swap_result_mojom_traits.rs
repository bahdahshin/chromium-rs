// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/swap_result_mojom_traits.h`: the enum conversions of
//! `gfx::SwapResult`.
//!
//! The generated `gfx::mojom::SwapResult` is not in `chromium-mojom`. The
//! conversions are the default methods of [`SwapResultMojom`], and the
//! generated type supplies its four values as associated constants.

use std::fmt::Debug;

use ui_gfx_s3::swap_result::SwapResult;

/// The generated `gfx::mojom::SwapResult`, with its four values.
pub trait SwapResultMojom {
    /// `gfx::mojom::SwapResult`.
    type Mojom: Copy + Eq + Debug;
    /// `gfx::mojom::SwapResult::ACK`.
    const ACK: Self::Mojom;
    /// `gfx::mojom::SwapResult::FAILED`.
    const FAILED: Self::Mojom;
    /// `gfx::mojom::SwapResult::SKIPPED`.
    const SKIPPED: Self::Mojom;
    /// `gfx::mojom::SwapResult::NAK_RECREATE_BUFFERS`.
    const NAK_RECREATE_BUFFERS: Self::Mojom;

    /// `EnumTraits<gfx::mojom::SwapResult, gfx::SwapResult>::ToMojom`.
    fn to_mojom(input: SwapResult) -> Self::Mojom {
        match input {
            SwapResult::SwapAck => Self::ACK,
            SwapResult::SwapFailed => Self::FAILED,
            SwapResult::SwapSkipped => Self::SKIPPED,
            SwapResult::SwapNakRecreateBuffers => Self::NAK_RECREATE_BUFFERS,
        }
    }

    /// `EnumTraits<gfx::mojom::SwapResult, gfx::SwapResult>::FromMojom`. `None`
    /// for a value that is not one of the four.
    fn from_mojom(input: Self::Mojom) -> Option<SwapResult> {
        if input == Self::ACK {
            Some(SwapResult::SwapAck)
        } else if input == Self::FAILED {
            Some(SwapResult::SwapFailed)
        } else if input == Self::SKIPPED {
            Some(SwapResult::SwapSkipped)
        } else if input == Self::NAK_RECREATE_BUFFERS {
            Some(SwapResult::SwapNakRecreateBuffers)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for the generated enum: four distinct values.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FakeMojomSwapResult {
        Ack,
        Failed,
        Skipped,
        NakRecreateBuffers,
    }

    struct FakeSwapResultMojom;

    impl SwapResultMojom for FakeSwapResultMojom {
        type Mojom = FakeMojomSwapResult;
        const ACK: FakeMojomSwapResult = FakeMojomSwapResult::Ack;
        const FAILED: FakeMojomSwapResult = FakeMojomSwapResult::Failed;
        const SKIPPED: FakeMojomSwapResult = FakeMojomSwapResult::Skipped;
        const NAK_RECREATE_BUFFERS: FakeMojomSwapResult = FakeMojomSwapResult::NakRecreateBuffers;
    }

    #[test]
    fn to_mojom_maps_each_value() {
        assert_eq!(
            FakeSwapResultMojom::to_mojom(SwapResult::SwapAck),
            FakeMojomSwapResult::Ack
        );
        assert_eq!(
            FakeSwapResultMojom::to_mojom(SwapResult::SwapFailed),
            FakeMojomSwapResult::Failed
        );
        assert_eq!(
            FakeSwapResultMojom::to_mojom(SwapResult::SwapSkipped),
            FakeMojomSwapResult::Skipped
        );
        assert_eq!(
            FakeSwapResultMojom::to_mojom(SwapResult::SwapNakRecreateBuffers),
            FakeMojomSwapResult::NakRecreateBuffers
        );
    }

    #[test]
    fn round_trip_every_value() {
        for result in [
            SwapResult::SwapAck,
            SwapResult::SwapFailed,
            SwapResult::SwapSkipped,
            SwapResult::SwapNakRecreateBuffers,
        ] {
            assert_eq!(
                FakeSwapResultMojom::from_mojom(FakeSwapResultMojom::to_mojom(result)),
                Some(result)
            );
        }
    }
}
