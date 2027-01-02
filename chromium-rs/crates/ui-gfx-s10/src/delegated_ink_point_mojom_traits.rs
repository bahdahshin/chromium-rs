// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/mojom/delegated_ink_point_mojom_traits.h` and `.cc`: the struct
//! conversions of `gfx::DelegatedInkPoint`.
//!
//! The generated `gfx::mojom::DelegatedInkPoint` and its data view are not in
//! `chromium-mojom`. The data view is the trait [`DelegatedInkPointDataView`],
//! and the getters and [`read`] are written against it.

use chromium_base::time::TimeTicks;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s9::delegated_ink_point::DelegatedInkPoint;

/// The generated `gfx::mojom::DelegatedInkPointDataView`.
pub trait DelegatedInkPointDataView {
    /// `ReadPoint`: the point, or `None` if the message does not carry a valid
    /// one.
    fn read_point(&self) -> Option<PointF>;

    /// `ReadTimestamp`: the timestamp, or `None` if it is not valid.
    fn read_timestamp(&self) -> Option<TimeTicks>;

    /// `pointer_id()`.
    fn pointer_id(&self) -> i32;
}

/// `StructTraits<...>::point`.
pub fn point(input: &DelegatedInkPoint) -> &PointF {
    input.point()
}

/// `StructTraits<...>::timestamp`.
pub fn timestamp(input: &DelegatedInkPoint) -> TimeTicks {
    input.timestamp()
}

/// `StructTraits<...>::pointer_id`.
pub fn pointer_id(input: &DelegatedInkPoint) -> i32 {
    input.pointer_id()
}

/// `StructTraits<...>::Read`. `None` when the point or the timestamp does not
/// read; the C++ returns false then.
pub fn read(data: &impl DelegatedInkPointDataView) -> Option<DelegatedInkPoint> {
    let pointer_id = data.pointer_id();
    let point = data.read_point()?;
    let timestamp = data.read_timestamp()?;
    Some(DelegatedInkPoint::new(point, timestamp, pointer_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// A data view whose point and timestamp may be missing.
    struct FakeDataView {
        point: Option<PointF>,
        timestamp: Option<TimeTicks>,
        pointer_id: i32,
    }

    impl DelegatedInkPointDataView for FakeDataView {
        fn read_point(&self) -> Option<PointF> {
            self.point
        }

        fn read_timestamp(&self) -> Option<TimeTicks> {
            self.timestamp
        }

        fn pointer_id(&self) -> i32 {
            self.pointer_id
        }
    }

    #[test]
    fn read_copies_every_field() {
        let timestamp = TimeTicks::from_origin(TimeDelta::from_micros(12_345));
        let data = FakeDataView {
            point: Some(PointF::new(1.5, -2.0)),
            timestamp: Some(timestamp),
            pointer_id: 7,
        };
        let read_point = read(&data).expect("valid data reads");
        assert_eq!(read_point.point(), &PointF::new(1.5, -2.0));
        assert_eq!(read_point.timestamp(), timestamp);
        assert_eq!(read_point.pointer_id(), 7);
        assert_eq!(read_point.paint_timestamp(), None);
        assert_eq!(
            read_point,
            DelegatedInkPoint::new(PointF::new(1.5, -2.0), timestamp, 7)
        );
    }

    #[test]
    fn read_fails_without_point_or_timestamp() {
        let without_point = FakeDataView {
            point: None,
            timestamp: Some(TimeTicks::from_origin(TimeDelta::from_micros(1))),
            pointer_id: 1,
        };
        assert_eq!(read(&without_point), None);

        let without_timestamp = FakeDataView {
            point: Some(PointF::new(0.0, 0.0)),
            timestamp: None,
            pointer_id: 1,
        };
        assert_eq!(read(&without_timestamp), None);
    }

    #[test]
    fn getters_return_the_fields() {
        let timestamp = TimeTicks::from_origin(TimeDelta::from_micros(99));
        let point_value = DelegatedInkPoint::new(PointF::new(3.0, 4.0), timestamp, -5);
        assert_eq!(super::point(&point_value), &PointF::new(3.0, 4.0));
        assert_eq!(super::timestamp(&point_value), timestamp);
        assert_eq!(super::pointer_id(&point_value), -5);
    }
}
