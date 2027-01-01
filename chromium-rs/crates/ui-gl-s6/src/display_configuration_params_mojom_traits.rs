// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/display/mojom/display_configuration_params_mojom_traits.h` and `.cc`:
//! the mojom `StructTraits` of `display::DisplayConfigurationParams`.
//!
//! The generated data view of `display_configuration_params.mojom` is not in
//! this crate. Its reads are the trait [`DisplayConfigurationParamsDataView`].
//! A read that fails gives `None`, as the C++ `Read` returns false.

use ui_base_s5::display_configuration_params::DisplayConfigurationParams;
use ui_display_s1::display_mode::DisplayMode;
use ui_gfx_s1::geometry::point::Point;

/// The reads of `display::mojom::DisplayConfigurationParamsDataView` that
/// `Read` makes.
pub trait DisplayConfigurationParamsDataView {
    /// `ReadOrigin(&origin)`. `None` if the field is invalid.
    fn read_origin(&self) -> Option<Point>;

    /// `ReadMode(&mode)`. `Some(None)` is a message with no mode, and `None` is
    /// an invalid field.
    fn read_mode(&self) -> Option<Option<DisplayMode>>;

    /// `id()`.
    fn id(&self) -> i64;

    /// `enable_vrr()`.
    fn enable_vrr(&self) -> bool;
}

/// `StructTraits<display::mojom::DisplayConfigurationParamsDataView,
/// display::DisplayConfigurationParams>::Read`.
pub fn read_display_configuration_params(
    data: &impl DisplayConfigurationParamsDataView,
) -> Option<DisplayConfigurationParams> {
    let origin = data.read_origin()?;
    let mode = data.read_mode()?;
    Some(DisplayConfigurationParams {
        id: data.id(),
        origin,
        mode: mode.map(Box::new),
        enable_vrr: data.enable_vrr(),
    })
}

/// `StructTraits<display::mojom::DisplayConfigurationParamsDataView,
/// display::DisplayConfigurationParams>::id`: the field that is written to the
/// message.
pub fn id(input: &DisplayConfigurationParams) -> i64 {
    input.id
}

/// The `origin` that is written to the message.
pub fn origin(input: &DisplayConfigurationParams) -> Point {
    input.origin
}

/// The `mode` that is written to the message: `None` when no mode is set.
pub fn mode(input: &DisplayConfigurationParams) -> Option<&DisplayMode> {
    input.mode.as_deref()
}

/// The `enable_vrr` that is written to the message.
pub fn enable_vrr(input: &DisplayConfigurationParams) -> bool {
    input.enable_vrr
}

#[cfg(test)]
mod tests;
