// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/video_color_space_mojom_traits.h`.
//!
//! The C++ getters become [`to_mojom`], and `Read` becomes [`from_mojom`].
//! The mojom enums of the primaries, the transfer and the matrix are numbers
//! in the mojom type, so they are converted with [`VideoColorSpace::from_ints`],
//! which maps each number to its enum value as the C++ constructor does.

use chromium_mojom::media::mojo::mojom::media_types::{
    VideoColorSpace as MojomVideoColorSpace, VideoColorSpace_MatrixID, VideoColorSpace_PrimaryID,
    VideoColorSpace_TransferID,
};
use chromium_mojom::ui::gfx::mojom::color_space::ColorSpaceRangeID;
use media_base_s4::video_color_space::VideoColorSpace;
use ui_gfx_s3::color_space::RangeID;

/// The mojom form of a `VideoColorSpace`, written from its getters.
pub fn to_mojom(input: &VideoColorSpace) -> MojomVideoColorSpace {
    MojomVideoColorSpace {
        primaries: VideoColorSpace_PrimaryID(input.primaries() as i32),
        transfer: VideoColorSpace_TransferID(input.transfer() as i32),
        matrix: VideoColorSpace_MatrixID(input.matrix() as i32),
        range: range_to_mojom(input.range()),
    }
}

/// `StructTraits::Read`.
pub fn from_mojom(data: &MojomVideoColorSpace) -> VideoColorSpace {
    VideoColorSpace::from_ints(
        data.primaries.0,
        data.transfer.0,
        data.matrix.0,
        range_from_mojom(data.range),
    )
}

fn range_to_mojom(range: RangeID) -> ColorSpaceRangeID {
    match range {
        RangeID::Invalid => ColorSpaceRangeID::INVALID,
        RangeID::Limited => ColorSpaceRangeID::LIMITED,
        RangeID::Full => ColorSpaceRangeID::FULL,
        RangeID::Derived => ColorSpaceRangeID::DERIVED,
    }
}

fn range_from_mojom(range: ColorSpaceRangeID) -> RangeID {
    match range {
        ColorSpaceRangeID::INVALID => RangeID::Invalid,
        ColorSpaceRangeID::LIMITED => RangeID::Limited,
        ColorSpaceRangeID::FULL => RangeID::Full,
        ColorSpaceRangeID::DERIVED => RangeID::Derived,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rec709_round_trips() {
        let input = VideoColorSpace::rec709();
        assert_eq!(input, from_mojom(&to_mojom(&input)));
    }

    #[test]
    fn rec601_round_trips() {
        let input = VideoColorSpace::rec601();
        assert_eq!(input, from_mojom(&to_mojom(&input)));
    }

    #[test]
    fn every_range_round_trips() {
        for range in [
            RangeID::Invalid,
            RangeID::Limited,
            RangeID::Full,
            RangeID::Derived,
        ] {
            assert_eq!(range, range_from_mojom(range_to_mojom(range)));
        }
    }
}
