// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/compositing/frame_interval_inputs_mojom_traits.{h,cc}`.
//!
//! C++ `EnumTraits` and `StructTraits` specialisations become free functions:
//! `ToMojom` is `*_to_mojom` and `Read` is `*_read`. The Rust wire types are
//! already typed, so reading an enum or a time cannot fail here. A negative
//! interval or speed, which C++ rejects, is rejected with
//! [`DeserializationError`].

use chromium_base::time::{TimeDelta, TimeTicks};
use chromium_mojom::services::viz::public::mojom::compositing::frame_interval_inputs as wire;
use components_viz_s2::frame_interval_inputs::{
    ContentFrameIntervalInfo, ContentFrameIntervalType, FrameIntervalInputs,
};

use crate::DeserializationError;

/// Whether `delta` is negative (`TimeDelta::is_negative`).
fn is_negative(delta: TimeDelta) -> bool {
    delta.in_micros() < 0
}

/// `EnumTraits<ContentFrameIntervalType>::ToMojom`.
pub fn content_frame_interval_type_to_mojom(
    input: ContentFrameIntervalType,
) -> wire::ContentFrameIntervalType {
    match input {
        ContentFrameIntervalType::Video => wire::ContentFrameIntervalType::kVideo,
        ContentFrameIntervalType::AnimatingImage => wire::ContentFrameIntervalType::kAnimatingImage,
        ContentFrameIntervalType::ScrollBarFadeOutAnimation => {
            wire::ContentFrameIntervalType::kScrollBarFadeOutAnimation
        }
        ContentFrameIntervalType::CompositorScroll => {
            wire::ContentFrameIntervalType::kCompositorScroll
        }
        ContentFrameIntervalType::SteppedCompositorAnimation => {
            wire::ContentFrameIntervalType::kSteppedCompositorAnimation
        }
    }
}

/// `EnumTraits<ContentFrameIntervalType>::FromMojom`.
pub fn content_frame_interval_type_from_mojom(
    input: wire::ContentFrameIntervalType,
) -> ContentFrameIntervalType {
    match input {
        wire::ContentFrameIntervalType::kVideo => ContentFrameIntervalType::Video,
        wire::ContentFrameIntervalType::kAnimatingImage => ContentFrameIntervalType::AnimatingImage,
        wire::ContentFrameIntervalType::kScrollBarFadeOutAnimation => {
            ContentFrameIntervalType::ScrollBarFadeOutAnimation
        }
        wire::ContentFrameIntervalType::kCompositorScroll => {
            ContentFrameIntervalType::CompositorScroll
        }
        wire::ContentFrameIntervalType::kSteppedCompositorAnimation => {
            ContentFrameIntervalType::SteppedCompositorAnimation
        }
    }
}

/// `StructTraits<ContentFrameIntervalInfoDataView, ContentFrameIntervalInfo>`
/// getters, with the message built from them.
///
/// # Panics
///
/// Panics if the frame interval is negative (`CHECK` in C++), so that a client
/// bug crashes in the client.
pub fn content_frame_interval_info_to_mojom(
    info: &ContentFrameIntervalInfo,
) -> wire::ContentFrameIntervalInfo {
    assert!(
        !is_negative(info.frame_interval),
        "frame interval is negative"
    );
    wire::ContentFrameIntervalInfo {
        r#type: content_frame_interval_type_to_mojom(info.r#type),
        frame_interval: info.frame_interval,
        duplicate_count: info.duplicate_count,
    }
}

/// `StructTraits<ContentFrameIntervalInfoDataView, ContentFrameIntervalInfo>::Read`.
///
/// Zero is a valid interval: compositor scroll always sends it, and video sends
/// it, for example while its frame rate is unknown. A negative interval is
/// rejected.
pub fn content_frame_interval_info_read(
    info: wire::ContentFrameIntervalInfo,
) -> Result<ContentFrameIntervalInfo, DeserializationError> {
    let frame_interval = info.frame_interval;
    if is_negative(frame_interval) {
        return Err(DeserializationError);
    }
    Ok(ContentFrameIntervalInfo {
        r#type: content_frame_interval_type_from_mojom(info.r#type),
        frame_interval,
        duplicate_count: info.duplicate_count,
    })
}

/// `StructTraits<FrameIntervalInputsDataView, FrameIntervalInputs>` getters,
/// with the message built from them.
pub fn frame_interval_inputs_to_mojom(inputs: &FrameIntervalInputs) -> wire::FrameIntervalInputs {
    wire::FrameIntervalInputs {
        frame_time: inputs.frame_time,
        has_user_input: inputs.has_user_input,
        has_input: inputs.has_input,
        major_scroll_speed_in_pixels_per_second: inputs.major_scroll_speed_in_pixels_per_second,
        content_interval_info: inputs
            .content_interval_info
            .iter()
            .map(content_frame_interval_info_to_mojom)
            .collect(),
        has_only_content_frame_interval_updates: inputs.has_only_content_frame_interval_updates,
    }
}

/// `StructTraits<FrameIntervalInputsDataView, FrameIntervalInputs>::Read`.
///
/// A negative major scroll speed is rejected. A NaN speed is accepted, as in
/// C++, since `NaN < 0` is false there too.
pub fn frame_interval_inputs_read(
    inputs: wire::FrameIntervalInputs,
) -> Result<FrameIntervalInputs, DeserializationError> {
    let frame_time: TimeTicks = inputs.frame_time;
    let major_scroll_speed_in_pixels_per_second = inputs.major_scroll_speed_in_pixels_per_second;
    if major_scroll_speed_in_pixels_per_second < 0.0 {
        return Err(DeserializationError);
    }
    let content_interval_info = inputs
        .content_interval_info
        .into_iter()
        .map(content_frame_interval_info_read)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(FrameIntervalInputs {
        frame_time,
        has_user_input: inputs.has_user_input,
        has_input: inputs.has_input,
        major_scroll_speed_in_pixels_per_second,
        content_interval_info,
        has_only_content_frame_interval_updates: inputs.has_only_content_frame_interval_updates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_TYPES: [ContentFrameIntervalType; 5] = [
        ContentFrameIntervalType::Video,
        ContentFrameIntervalType::AnimatingImage,
        ContentFrameIntervalType::ScrollBarFadeOutAnimation,
        ContentFrameIntervalType::CompositorScroll,
        ContentFrameIntervalType::SteppedCompositorAnimation,
    ];

    fn info(frame_interval: TimeDelta) -> ContentFrameIntervalInfo {
        ContentFrameIntervalInfo {
            r#type: ContentFrameIntervalType::Video,
            frame_interval,
            duplicate_count: 2,
        }
    }

    #[test]
    fn enum_round_trips_every_type() {
        for t in ALL_TYPES {
            assert_eq!(
                content_frame_interval_type_from_mojom(content_frame_interval_type_to_mojom(t)),
                t
            );
        }
    }

    #[test]
    fn enum_maps_each_variant_to_its_wire_value() {
        assert_eq!(
            content_frame_interval_type_to_mojom(ContentFrameIntervalType::CompositorScroll),
            wire::ContentFrameIntervalType::kCompositorScroll
        );
        assert_eq!(
            content_frame_interval_type_to_mojom(
                ContentFrameIntervalType::SteppedCompositorAnimation
            ),
            wire::ContentFrameIntervalType::kSteppedCompositorAnimation
        );
    }

    #[test]
    fn info_read_accepts_zero_interval() {
        let wire_info = content_frame_interval_info_to_mojom(&info(TimeDelta::from_micros(0)));
        let read = content_frame_interval_info_read(wire_info);
        assert_eq!(read, Ok(info(TimeDelta::from_micros(0))));
    }

    #[test]
    fn info_read_rejects_negative_interval() {
        let wire_info = wire::ContentFrameIntervalInfo {
            r#type: wire::ContentFrameIntervalType::kVideo,
            frame_interval: TimeDelta::from_micros(-1),
            duplicate_count: 0,
        };
        assert_eq!(
            content_frame_interval_info_read(wire_info),
            Err(DeserializationError)
        );
    }

    #[test]
    #[should_panic(expected = "frame interval is negative")]
    fn info_to_mojom_panics_on_negative_interval() {
        let _ = content_frame_interval_info_to_mojom(&info(TimeDelta::from_micros(-5)));
    }

    #[test]
    fn info_round_trip_keeps_duplicate_count_and_type() {
        let original = ContentFrameIntervalInfo {
            r#type: ContentFrameIntervalType::AnimatingImage,
            frame_interval: TimeDelta::from_millis(16),
            duplicate_count: 7,
        };
        let read =
            content_frame_interval_info_read(content_frame_interval_info_to_mojom(&original));
        assert_eq!(read, Ok(original));
    }

    #[test]
    fn inputs_read_rejects_negative_speed() {
        let inputs = wire::FrameIntervalInputs {
            frame_time: TimeTicks::default(),
            has_user_input: false,
            has_input: false,
            major_scroll_speed_in_pixels_per_second: -0.5,
            content_interval_info: vec![],
            has_only_content_frame_interval_updates: false,
        };
        assert_eq!(
            frame_interval_inputs_read(inputs),
            Err(DeserializationError)
        );
    }

    #[test]
    fn inputs_read_accepts_zero_and_nan_speed() {
        for speed in [0.0f32, f32::NAN] {
            let inputs = wire::FrameIntervalInputs {
                frame_time: TimeTicks::default(),
                has_user_input: true,
                has_input: true,
                major_scroll_speed_in_pixels_per_second: speed,
                content_interval_info: vec![],
                has_only_content_frame_interval_updates: true,
            };
            let Ok(read) = frame_interval_inputs_read(inputs) else {
                panic!("a zero or NaN speed must be accepted");
            };
            assert!(read.has_user_input);
            assert!(read.has_only_content_frame_interval_updates);
        }
    }

    #[test]
    fn inputs_read_rejects_when_any_content_info_is_negative() {
        let bad = wire::ContentFrameIntervalInfo {
            r#type: wire::ContentFrameIntervalType::kVideo,
            frame_interval: TimeDelta::from_micros(-1),
            duplicate_count: 0,
        };
        let inputs = wire::FrameIntervalInputs {
            frame_time: TimeTicks::default(),
            has_user_input: false,
            has_input: false,
            major_scroll_speed_in_pixels_per_second: 1.0,
            content_interval_info: vec![bad],
            has_only_content_frame_interval_updates: false,
        };
        assert_eq!(
            frame_interval_inputs_read(inputs),
            Err(DeserializationError)
        );
    }

    #[test]
    fn inputs_round_trip() {
        let original = FrameIntervalInputs {
            frame_time: TimeTicks::from_origin(TimeDelta::from_millis(100)),
            has_input: true,
            has_user_input: false,
            major_scroll_speed_in_pixels_per_second: 240.0,
            content_interval_info: vec![info(TimeDelta::from_millis(33))],
            has_only_content_frame_interval_updates: true,
        };
        let read = frame_interval_inputs_read(frame_interval_inputs_to_mojom(&original));
        assert_eq!(read, Ok(original));
    }

    /// `CompositingStructTraitsTest.FrameIntervalInputs`: the C++ input, sent
    /// and read back field by field. The Mojo message encoding is not in Rust,
    /// so the message is the `wire` struct itself.
    #[test]
    fn frame_interval_inputs_round_trip_keeps_every_field() {
        let frame_time = TimeTicks::from_origin(TimeDelta::from_millis(5_000));
        let input = FrameIntervalInputs {
            frame_time,
            has_input: true,
            has_user_input: false,
            major_scroll_speed_in_pixels_per_second: 100.5,
            content_interval_info: vec![ContentFrameIntervalInfo {
                r#type: ContentFrameIntervalType::Video,
                frame_interval: TimeDelta::from_millis(16),
                duplicate_count: 2,
            }],
            has_only_content_frame_interval_updates: true,
        };
        let output = frame_interval_inputs_read(frame_interval_inputs_to_mojom(&input))
            .expect("a valid message is read");
        assert_eq!(output.frame_time, input.frame_time);
        assert_eq!(output.has_input, input.has_input);
        assert_eq!(output.has_user_input, input.has_user_input);
        assert_eq!(
            output.major_scroll_speed_in_pixels_per_second,
            input.major_scroll_speed_in_pixels_per_second
        );
        assert_eq!(output.content_interval_info.len(), 1);
        assert_eq!(
            output.content_interval_info[0].r#type,
            input.content_interval_info[0].r#type
        );
        assert_eq!(
            output.content_interval_info[0].frame_interval,
            input.content_interval_info[0].frame_interval
        );
        assert_eq!(
            output.content_interval_info[0].duplicate_count,
            input.content_interval_info[0].duplicate_count
        );
        assert_eq!(
            output.has_only_content_frame_interval_updates,
            input.has_only_content_frame_interval_updates
        );
    }

    /// `CompositingStructTraitsTest.ContentFrameIntervalInfoRejectsNegativeInterval`:
    /// zero and positive intervals are read for every type, and negative ones are
    /// rejected. The negative case is built as the wire struct directly, as the
    /// C++ test does, because the sender side panics on it.
    #[test]
    fn content_frame_interval_info_rejects_negative_interval() {
        let types = [
            ContentFrameIntervalType::Video,
            ContentFrameIntervalType::AnimatingImage,
            ContentFrameIntervalType::ScrollBarFadeOutAnimation,
            ContentFrameIntervalType::CompositorScroll,
            ContentFrameIntervalType::SteppedCompositorAnimation,
        ];
        let finite_max = TimeDelta::from_micros(i64::MAX - 1);
        let finite_min = TimeDelta::from_micros(i64::MIN + 1);
        let deserializes = |t: ContentFrameIntervalType, interval: TimeDelta| {
            let wire_info = wire::ContentFrameIntervalInfo {
                r#type: content_frame_interval_type_to_mojom(t),
                frame_interval: interval,
                duplicate_count: 0,
            };
            content_frame_interval_info_read(wire_info)
        };
        for t in types {
            // Zero and positive intervals are valid, however large.
            for interval in [
                TimeDelta::from_micros(0),
                TimeDelta::from_micros(1),
                TimeDelta::from_millis(100),
                finite_max,
                TimeDelta::MAX,
            ] {
                let read = deserializes(t, interval).expect("a valid interval is read");
                assert_eq!(read.r#type, t);
                assert_eq!(read.frame_interval, interval);
            }
            // Negative intervals are rejected.
            for interval in [
                TimeDelta::from_micros(-1),
                TimeDelta::from_millis(-100),
                finite_min,
                TimeDelta::MIN,
            ] {
                assert_eq!(deserializes(t, interval), Err(DeserializationError));
            }
        }
    }
}
