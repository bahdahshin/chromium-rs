// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/slim/filter.h` and `.cc`: a filter that is applied to a layer.

use chromium_mojom::skia::public::mojom::tile_mode::TileMode;

/// `cc::slim::Filter`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    filter_type: FilterType,
    amount: f32,
    tile_mode: Option<TileMode>,
}

/// `cc::slim::Filter::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterType {
    Brightness,
    Saturation,
    Blur,
}

impl Filter {
    fn new(filter_type: FilterType, amount: f32) -> Self {
        Self {
            filter_type,
            amount,
            tile_mode: None,
        }
    }

    /// `amount` is on a scale from 0.0 to 1.0.
    pub fn create_brightness(amount: f32) -> Self {
        Self::new(FilterType::Brightness, amount)
    }

    /// `amount` is on a scale from 0.0 to 1.0.
    pub fn create_saturation(amount: f32) -> Self {
        Self::new(FilterType::Saturation, amount)
    }

    /// `amount` is the blur sigma, it exceeds 1.0.
    pub fn create_blur(amount: f32, tile_mode: TileMode) -> Self {
        let mut filter = Self::new(FilterType::Blur, amount);
        filter.tile_mode = Some(tile_mode);
        filter
    }

    /// `Filter::type`.
    pub fn filter_type(&self) -> FilterType {
        self.filter_type
    }

    /// `Filter::amount`.
    pub fn amount(&self) -> f32 {
        self.amount
    }

    /// `Filter::tile_mode`.
    ///
    /// # Panics
    ///
    /// Panics if the filter has no tile mode, as `std::optional::value` does
    /// in the C++ code. Only blur filters made by `create_blur` have one.
    pub fn tile_mode(&self) -> TileMode {
        match self.tile_mode {
            Some(tile_mode) => tile_mode,
            None => panic!("Filter has no tile mode"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_functions_set_type_amount_and_tile_mode() {
        let brightness = Filter::create_brightness(0.5);
        assert_eq!(brightness.filter_type(), FilterType::Brightness);
        assert_eq!(brightness.amount(), 0.5);

        let saturation = Filter::create_saturation(0.25);
        assert_eq!(saturation.filter_type(), FilterType::Saturation);
        assert_eq!(saturation.amount(), 0.25);

        let blur = Filter::create_blur(4.0, TileMode::CLAMP);
        assert_eq!(blur.filter_type(), FilterType::Blur);
        assert_eq!(blur.amount(), 4.0);
        assert_eq!(blur.tile_mode(), TileMode::CLAMP);
    }

    #[test]
    fn equality_compares_all_fields() {
        assert_eq!(
            Filter::create_brightness(0.5),
            Filter::create_brightness(0.5)
        );
        assert_ne!(
            Filter::create_brightness(0.5),
            Filter::create_saturation(0.5)
        );
        assert_ne!(
            Filter::create_blur(2.0, TileMode::CLAMP),
            Filter::create_blur(2.0, TileMode::REPEAT)
        );
    }
}
