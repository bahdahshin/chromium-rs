// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/common/surfaces/region_capture_bounds.{h,cc}`.

use chromium_base::token::Token;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use ui_gfx_s2::geometry::rect::Rect;

/// `viz::RegionCaptureCropId`.
pub type RegionCaptureCropId = Token;

/// `viz::RegionCaptureBounds`: the region of the viewport to crop to, per crop
/// id. The C++ `flat_map` is sorted by key, and a `BTreeMap` has the same order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionCaptureBounds {
    bounds: BTreeMap<RegionCaptureCropId, Rect>,
}

impl RegionCaptureBounds {
    pub const fn new() -> Self {
        Self {
            bounds: BTreeMap::new(),
        }
    }

    pub fn from_map(bounds: BTreeMap<RegionCaptureCropId, Rect>) -> Self {
        Self { bounds }
    }

    /// `RegionCaptureBounds::Empty()`: a shared empty value, for functions that
    /// return a reference.
    pub fn empty() -> &'static RegionCaptureBounds {
        static EMPTY: OnceLock<RegionCaptureBounds> = OnceLock::new();
        EMPTY.get_or_init(RegionCaptureBounds::new)
    }

    /// `Set`: a second call with the same crop id replaces the bounds.
    pub fn set(&mut self, crop_id: RegionCaptureCropId, bounds: Rect) {
        self.bounds.insert(crop_id, bounds);
    }

    pub fn is_empty(&self) -> bool {
        self.bounds.is_empty()
    }

    /// `Reset`: sets the bounds to empty.
    pub fn reset(&mut self) {
        self.bounds.clear();
    }

    pub fn bounds(&self) -> &BTreeMap<RegionCaptureCropId, Rect> {
        &self.bounds
    }

    /// `ToString`: `{{id, rect},{id, rect}}`.
    pub fn to_string_plain(&self) -> String {
        let entries: Vec<String> = self
            .bounds
            .iter()
            .map(|(id, rect)| format!("{{{}, {}}}", id, rect))
            .collect();
        format!("{{{}}}", entries.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(low: u64) -> Token {
        Token { high: 0, low }
    }

    #[test]
    fn set_replaces_bounds_for_the_same_id() {
        let mut bounds = RegionCaptureBounds::new();
        assert!(bounds.is_empty());
        bounds.set(token(1), Rect::from_xywh(0, 0, 10, 10));
        bounds.set(token(1), Rect::from_xywh(1, 2, 3, 4));
        assert_eq!(bounds.bounds().len(), 1);
        assert_eq!(bounds.bounds()[&token(1)], Rect::from_xywh(1, 2, 3, 4));
    }

    #[test]
    fn reset_empties_the_bounds() {
        let mut bounds = RegionCaptureBounds::new();
        bounds.set(token(2), Rect::from_xywh(0, 0, 1, 1));
        bounds.reset();
        assert!(bounds.is_empty());
        assert_eq!(bounds, *RegionCaptureBounds::empty());
    }

    #[test]
    fn empty_is_shared_and_empty() {
        assert!(RegionCaptureBounds::empty().is_empty());
        assert_eq!(RegionCaptureBounds::empty().to_string_plain(), "{}");
    }

    #[test]
    fn to_string_lists_entries_in_key_order() {
        let mut bounds = RegionCaptureBounds::new();
        bounds.set(token(5), Rect::from_xywh(0, 0, 2, 2));
        bounds.set(token(3), Rect::from_xywh(1, 1, 2, 2));
        let text = bounds.to_string_plain();
        let first = text.find(&token(3).to_string());
        let second = text.find(&token(5).to_string());
        assert!(first.is_some() && second.is_some());
        assert!(first < second);
        assert!(text.starts_with("{{") && text.ends_with("}}"));
    }
}
