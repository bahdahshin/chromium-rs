// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/mojo/mojom/video_aspect_ratio_mojom_traits.h`.
//!
//! The C++ traits read the private fields `type_` and `aspect_ratio_` of
//! `media::VideoAspectRatio`. `media-base-s3` has no accessors or constructor
//! from those parts, so these traits are written against
//! [`VideoAspectRatioParts`]. Its implementation for
//! `media_base_s3::video_aspect_ratio::VideoAspectRatio` is missing until that
//! crate has them.

use chromium_mojom::media::mojo::mojom::media_types::{
    VideoAspectRatio as MojomVideoAspectRatio, VideoAspectRatio_Type,
};

/// `media::VideoAspectRatio::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AspectRatioKind {
    /// `kDisplay`: the ratio of the display size.
    Display,
    /// `kPixel`: the ratio of a pixel.
    Pixel,
}

/// The fields of `media::VideoAspectRatio` that its mojom traits use.
pub trait VideoAspectRatioParts: Sized {
    /// `type_`.
    fn kind(&self) -> AspectRatioKind;

    /// `aspect_ratio_`.
    fn aspect_ratio(&self) -> f64;

    /// A value with the given fields. The C++ `Read` sets both fields of an
    /// output that the caller has default-constructed.
    fn from_parts(kind: AspectRatioKind, aspect_ratio: f64) -> Self;
}

/// `StructTraits<VideoAspectRatioDataView, VideoAspectRatio>::type`.
pub fn to_mojom_type<T: VideoAspectRatioParts>(input: &T) -> VideoAspectRatio_Type {
    match input.kind() {
        AspectRatioKind::Display => VideoAspectRatio_Type::kDisplay,
        AspectRatioKind::Pixel => VideoAspectRatio_Type::kPixel,
    }
}

/// `StructTraits<VideoAspectRatioDataView, VideoAspectRatio>::value`.
pub fn to_mojom_value<T: VideoAspectRatioParts>(input: &T) -> f64 {
    input.aspect_ratio()
}

/// `StructTraits<VideoAspectRatioDataView, VideoAspectRatio>` as a whole: the
/// mojom struct with the `type` and `value` of `input`.
pub fn to_mojom<T: VideoAspectRatioParts>(input: &T) -> MojomVideoAspectRatio {
    MojomVideoAspectRatio {
        r#type: to_mojom_type(input),
        value: to_mojom_value(input),
    }
}

/// `StructTraits<VideoAspectRatioDataView, VideoAspectRatio>::Read`. The
/// mojom enum is validated before it gets here, so every value has a kind.
/// Returns `true` as the C++ does.
pub fn from_mojom<T: VideoAspectRatioParts>(data: &MojomVideoAspectRatio) -> T {
    let kind = match data.r#type {
        VideoAspectRatio_Type::kDisplay => AspectRatioKind::Display,
        VideoAspectRatio_Type::kPixel => AspectRatioKind::Pixel,
    };
    T::from_parts(kind, data.value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for `media::VideoAspectRatio` with the same two fields.
    #[derive(Debug, PartialEq)]
    struct FakeAspectRatio {
        kind: AspectRatioKind,
        aspect_ratio: f64,
    }

    impl VideoAspectRatioParts for FakeAspectRatio {
        fn kind(&self) -> AspectRatioKind {
            self.kind
        }

        fn aspect_ratio(&self) -> f64 {
            self.aspect_ratio
        }

        fn from_parts(kind: AspectRatioKind, aspect_ratio: f64) -> Self {
            Self { kind, aspect_ratio }
        }
    }

    #[test]
    fn to_mojom_maps_each_kind() {
        let display = FakeAspectRatio {
            kind: AspectRatioKind::Display,
            aspect_ratio: 1.5,
        };
        let pixel = FakeAspectRatio {
            kind: AspectRatioKind::Pixel,
            aspect_ratio: 0.75,
        };

        assert_eq!(to_mojom_type(&display), VideoAspectRatio_Type::kDisplay);
        assert_eq!(to_mojom_type(&pixel), VideoAspectRatio_Type::kPixel);
        assert_eq!(to_mojom_value(&display), 1.5);
        assert_eq!(to_mojom_value(&pixel), 0.75);
    }

    #[test]
    fn round_trip_keeps_kind_and_value() {
        let input = FakeAspectRatio {
            kind: AspectRatioKind::Pixel,
            aspect_ratio: 4.0 / 3.0,
        };

        let output: FakeAspectRatio = from_mojom(&to_mojom(&input));

        assert_eq!(output, input);
    }

    #[test]
    fn from_mojom_reads_display_kind() {
        let data = MojomVideoAspectRatio {
            r#type: VideoAspectRatio_Type::kDisplay,
            value: 2.0,
        };

        let output: FakeAspectRatio = from_mojom(&data);

        assert_eq!(
            output,
            FakeAspectRatio {
                kind: AspectRatioKind::Display,
                aspect_ratio: 2.0,
            }
        );
    }
}
