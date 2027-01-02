// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/widget/visual_properties_mojom_traits.cc`:
//! the `StructTraits::Read` of `blink::VisualProperties`.
//!
//! The mojom data view of `blink::mojom::VisualProperties` is not generated in
//! `chromium-mojom`. The fields of the data view are already typed here, so
//! the reads that C++ does with `Read...` (the screen infos, the sizes, the
//! rectangles and the enums) cannot fail. The read checks that remain are the
//! three scale checks.

use crate::visual_properties::VisualProperties;

/// `StructTraits<blink::mojom::VisualPropertiesDataView, blink::VisualProperties>::Read`.
///
/// Returns `None` when a scale factor is out of range, where the C++ returns
/// `false`. The comparisons are the C++ ones, so a NaN passes them, as it
/// does in C++.
pub fn read_visual_properties(data: &VisualProperties) -> Option<VisualProperties> {
    if data.page_scale_factor <= 0.0
        || data.compositing_scale_factor <= 0.0
        || data.cursor_accessibility_scale_factor < 1.0
    {
        return None;
    }
    Some(data.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_accepts_the_default_properties() {
        let data = VisualProperties::default();
        assert_eq!(Some(data.clone()), read_visual_properties(&data));
    }

    #[test]
    fn read_rejects_a_page_scale_that_is_not_positive() {
        let data = VisualProperties {
            page_scale_factor: 0.0,
            ..VisualProperties::default()
        };
        assert_eq!(None, read_visual_properties(&data));
    }

    #[test]
    fn read_rejects_a_compositing_scale_that_is_not_positive() {
        let data = VisualProperties {
            compositing_scale_factor: -1.0,
            ..VisualProperties::default()
        };
        assert_eq!(None, read_visual_properties(&data));
    }

    #[test]
    fn read_rejects_a_cursor_scale_below_one() {
        let data = VisualProperties {
            cursor_accessibility_scale_factor: 0.5,
            ..VisualProperties::default()
        };
        assert_eq!(None, read_visual_properties(&data));
    }

    #[test]
    fn read_accepts_a_cursor_scale_of_one() {
        let data = VisualProperties {
            cursor_accessibility_scale_factor: 1.0,
            ..VisualProperties::default()
        };
        assert_eq!(Some(data.clone()), read_visual_properties(&data));
    }
}
