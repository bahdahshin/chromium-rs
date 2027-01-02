// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/delegated_ink_metadata_mojom_traits.h` and `.cc`: the mojom
//! conversions of `gfx::DelegatedInkMetadata`.
//!
//! A null metadata is `None` in the field that holds it (the mojom field is
//! `DelegatedInkMetadata?`), as `IsNull` and `SetToNull` say in C++. A struct
//! that is present and invalid is rejected, as C++ `Read` rejects it.

use chromium_base::time::TimeTicks;
use chromium_mojom::ui::gfx::mojom::delegated_ink_metadata as mojom;
use third_party_api::skia::Color as SkColor;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s2::geometry::rect_f::RectF;

use crate::delegated_ink_metadata::DelegatedInkMetadata;
use crate::geometry_mojom::{point_f_to_mojom, read_point_f, read_rect_f, rect_f_to_mojom};

/// `StructTraits<DelegatedInkMetadataDataView, ...>::Read`. Returns `None` when
/// the message is invalid: a negative diameter, or a point or rectangle that is
/// not finite. C++ `Read` returns false for these, and the message is rejected.
/// A null metadata never reaches this function, since the field is optional.
pub fn read_delegated_ink_metadata(
    input: &mojom::DelegatedInkMetadata,
) -> Option<DelegatedInkMetadata> {
    if input.diameter < 0.0 {
        return None;
    }
    let point = read_point_f(&input.point)?;
    let presentation_area = read_rect_f(&input.presentation_area)?;
    Some(DelegatedInkMetadata::with_frame_time(
        point,
        input.diameter,
        input.color.value,
        input.timestamp,
        presentation_area,
        input.frame_time,
        input.is_hovering,
        0,
    ))
}

/// `IsNull`: a null metadata is `None`.
pub fn is_null(value: &Option<DelegatedInkMetadata>) -> bool {
    value.is_none()
}

/// `SetToNull`.
pub fn set_to_null(value: &mut Option<DelegatedInkMetadata>) {
    *value = None;
}

/// `point` accessor of the mojom struct.
pub fn point(input: &DelegatedInkMetadata) -> PointF {
    *input.point()
}

/// `diameter` accessor of the mojom struct.
pub fn diameter(input: &DelegatedInkMetadata) -> f64 {
    input.diameter()
}

/// `color` accessor of the mojom struct.
pub fn color(input: &DelegatedInkMetadata) -> SkColor {
    input.color()
}

/// `timestamp` accessor of the mojom struct.
pub fn timestamp(input: &DelegatedInkMetadata) -> TimeTicks {
    input.timestamp()
}

/// `presentation_area` accessor of the mojom struct.
pub fn presentation_area(input: &DelegatedInkMetadata) -> RectF {
    *input.presentation_area()
}

/// `frame_time` accessor of the mojom struct.
pub fn frame_time(input: &DelegatedInkMetadata) -> TimeTicks {
    input.frame_time()
}

/// `is_hovering` accessor of the mojom struct.
pub fn is_hovering(input: &DelegatedInkMetadata) -> bool {
    input.is_hovering()
}

/// `StructTraits<...>` of the nullable field: `None` is a null pointer on the
/// wire, and a present metadata is the mojom struct. The render pass id is not
/// sent, as in C++.
pub fn delegated_ink_metadata_to_mojom(
    input: Option<&DelegatedInkMetadata>,
) -> Option<mojom::DelegatedInkMetadata> {
    input.map(|metadata| mojom::DelegatedInkMetadata {
        point: point_f_to_mojom(metadata.point()),
        diameter: metadata.diameter(),
        color: chromium_mojom::skia::public::mojom::skcolor::SkColor {
            value: metadata.color(),
        },
        timestamp: metadata.timestamp(),
        presentation_area: rect_f_to_mojom(metadata.presentation_area()),
        frame_time: metadata.frame_time(),
        is_hovering: metadata.is_hovering(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeTicks;
    use ui_gfx_s1::geometry::point_f::PointF;
    use ui_gfx_s2::geometry::rect_f::RectF;

    #[test]
    fn null_is_not_sent_as_a_struct() {
        assert!(delegated_ink_metadata_to_mojom(None).is_none());
    }

    #[test]
    fn negative_diameter_is_rejected() {
        let metadata = DelegatedInkMetadata::new(
            PointF::new(1.0, 2.0),
            -1.0,
            0,
            TimeTicks::default(),
            RectF::default(),
            false,
        );
        let mojom_metadata = delegated_ink_metadata_to_mojom(Some(&metadata)).expect("present");
        assert!(read_delegated_ink_metadata(&mojom_metadata).is_none());
    }

    #[test]
    fn round_trips_the_fields() {
        let metadata = DelegatedInkMetadata::new(
            PointF::new(10.0, 40.0),
            2.5,
            0x0001_0203,
            TimeTicks::from_origin(chromium_base::time::TimeDelta::from_micros(7)),
            RectF::from_xywh(0.0, 0.0, 5.0, 6.0),
            true,
        );
        let mojom_metadata = delegated_ink_metadata_to_mojom(Some(&metadata)).expect("present");
        assert_eq!(Some(metadata), read_delegated_ink_metadata(&mojom_metadata));
    }
}
