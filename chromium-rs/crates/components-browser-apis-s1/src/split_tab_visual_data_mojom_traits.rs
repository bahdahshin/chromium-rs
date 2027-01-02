// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/tab_strip/types/split_tab_visual_data_mojom_traits.h`
//! and its `.cc`.
//!
//! The C++ specialises `mojo::EnumTraits` and `mojo::StructTraits` for the
//! generated `tabs_api::mojom::SplitTabVisualData`. The generated types are in
//! no crate, so [`MojoSplitLayout`] and [`MojoSplitTabVisualData`] hold the
//! wire values, and the traits are functions.

use components_viz_s3::split_tab_visual_data::{SplitTabLayout, SplitTabVisualData};

/// `tabs_api::mojom::SplitTabVisualData_Layout`, with the values of the mojom
/// enum (`kSideBySide` is 0 and `kStacked` is 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MojoSplitLayout {
    SideBySide = 0,
    Stacked = 1,
}

/// `tabs_api::mojom::SplitTabVisualData`: the message with its two fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MojoSplitTabVisualData {
    /// `Layout layout`.
    pub layout: MojoSplitLayout,
    /// `double split_ratio`.
    pub split_ratio: f64,
}

/// `mojo::EnumTraits<MojoSplitLayout, NativeSplitLayout>::ToMojom`.
pub fn split_layout_to_mojom(input: SplitTabLayout) -> MojoSplitLayout {
    match input {
        SplitTabLayout::SideBySide => MojoSplitLayout::SideBySide,
        SplitTabLayout::Stacked => MojoSplitLayout::Stacked,
    }
}

/// `mojo::EnumTraits<MojoSplitLayout, NativeSplitLayout>::FromMojom`.
pub fn split_layout_from_mojom(input: MojoSplitLayout) -> SplitTabLayout {
    match input {
        MojoSplitLayout::SideBySide => SplitTabLayout::SideBySide,
        MojoSplitLayout::Stacked => SplitTabLayout::Stacked,
    }
}

/// `mojo::StructTraits<...>::layout`.
pub fn split_tab_visual_data_layout(native: &SplitTabVisualData) -> SplitTabLayout {
    native.split_layout()
}

/// `mojo::StructTraits<...>::split_ratio`.
pub fn split_tab_visual_data_split_ratio(native: &SplitTabVisualData) -> f64 {
    native.split_ratio()
}

/// `mojo::StructTraits<...>::Read`. Reads the message into a native value.
///
/// `layout_value` is the number of the layout as it arrived, since a received
/// enum can hold a value that the mojom does not list. A value that is not a
/// layout makes the read fail, as `ReadLayout` does in C++, and gives `None`.
pub fn read_split_tab_visual_data(
    layout_value: i32,
    split_ratio: f64,
) -> Option<SplitTabVisualData> {
    let layout = match layout_value {
        0 => MojoSplitLayout::SideBySide,
        1 => MojoSplitLayout::Stacked,
        _ => return None,
    };
    Some(SplitTabVisualData::new(
        split_layout_from_mojom(layout),
        split_ratio,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_convert_both_ways() {
        assert_eq!(
            split_layout_to_mojom(SplitTabLayout::SideBySide),
            MojoSplitLayout::SideBySide
        );
        assert_eq!(
            split_layout_to_mojom(SplitTabLayout::Stacked),
            MojoSplitLayout::Stacked
        );
        assert_eq!(
            split_layout_from_mojom(MojoSplitLayout::SideBySide),
            SplitTabLayout::SideBySide
        );
        assert_eq!(
            split_layout_from_mojom(MojoSplitLayout::Stacked),
            SplitTabLayout::Stacked
        );
    }

    #[test]
    fn layout_values_match_the_mojom_enum() {
        assert_eq!(MojoSplitLayout::SideBySide as i32, 0);
        assert_eq!(MojoSplitLayout::Stacked as i32, 1);
    }

    #[test]
    fn struct_traits_read_the_fields() {
        let native = SplitTabVisualData::new(SplitTabLayout::Stacked, 0.25);
        assert_eq!(
            split_tab_visual_data_layout(&native),
            SplitTabLayout::Stacked
        );
        assert_eq!(split_tab_visual_data_split_ratio(&native), 0.25);
    }

    #[test]
    fn read_builds_the_native_value() {
        let read = read_split_tab_visual_data(1, 0.75);
        assert_eq!(
            read,
            Some(SplitTabVisualData::new(SplitTabLayout::Stacked, 0.75))
        );
        let read = read_split_tab_visual_data(0, 0.5);
        assert_eq!(
            read,
            Some(SplitTabVisualData::new(SplitTabLayout::SideBySide, 0.5))
        );
    }

    #[test]
    fn read_fails_for_a_value_that_is_not_a_layout() {
        assert_eq!(read_split_tab_visual_data(2, 0.5), None);
        assert_eq!(read_split_tab_visual_data(-1, 0.5), None);
    }
}
