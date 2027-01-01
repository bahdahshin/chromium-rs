// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/split_tabs/split_tab_visual_data.{h,cc}`.

/// `split_tabs::SplitTabLayout`: how the two tabs of a split view are placed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SplitTabLayout {
    /// Two tabs next to each other, side by side.
    #[default]
    SideBySide,
    /// Two tabs stacked, one above the other.
    Stacked,
}

impl SplitTabLayout {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::Stacked;
}

/// `split_tabs::SplitTabVisualData`: the layout of a split tab and the
/// proportional width of the first tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitTabVisualData {
    split_layout: SplitTabLayout,
    /// Ratio of the first split tab's width to the available width.
    split_ratio: f64,
}

impl Default for SplitTabVisualData {
    fn default() -> Self {
        Self::with_layout(SplitTabLayout::SideBySide)
    }
}

impl SplitTabVisualData {
    pub const fn with_layout(split_layout: SplitTabLayout) -> Self {
        Self {
            split_layout,
            split_ratio: 0.5,
        }
    }

    pub const fn new(split_layout: SplitTabLayout, split_ratio: f64) -> Self {
        Self {
            split_layout,
            split_ratio,
        }
    }

    pub fn set_split_layout(&mut self, split_layout: SplitTabLayout) {
        self.split_layout = split_layout;
    }

    pub fn set_split_ratio(&mut self, split_ratio: f64) {
        self.split_ratio = split_ratio;
    }

    pub const fn split_layout(&self) -> SplitTabLayout {
        self.split_layout
    }

    pub const fn split_ratio(&self) -> f64 {
        self.split_ratio
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_side_by_side_at_half() {
        let data = SplitTabVisualData::default();
        assert_eq!(data.split_layout(), SplitTabLayout::SideBySide);
        assert_eq!(data.split_ratio(), 0.5);
    }

    #[test]
    fn max_value_is_stacked() {
        assert_eq!(SplitTabLayout::K_MAX_VALUE, SplitTabLayout::Stacked);
        assert_eq!(SplitTabLayout::SideBySide as i32, 0);
        assert_eq!(SplitTabLayout::Stacked as i32, 1);
    }

    #[test]
    fn setters_change_the_values() {
        let mut data = SplitTabVisualData::new(SplitTabLayout::Stacked, 0.25);
        assert_eq!(data.split_layout(), SplitTabLayout::Stacked);
        assert_eq!(data.split_ratio(), 0.25);
        data.set_split_ratio(0.75);
        data.set_split_layout(SplitTabLayout::SideBySide);
        assert_eq!(
            data,
            SplitTabVisualData::new(SplitTabLayout::SideBySide, 0.75)
        );
    }
}
