// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/display/mojom/display_mode_mojom_traits.h` and `.cc`: the struct
//! conversions of `display::DisplayMode`, which is owned through a
//! `std::unique_ptr`, so it is an `Option<Box<DisplayMode>>`.
//!
//! The generated `display::mojom::DisplayMode` and its data view are not in
//! `chromium-mojom`. The data view is the trait [`DisplayModeDataView`].

use ui_display_s1::display_mode::DisplayMode;
use ui_gfx_s1::geometry::size::Size;

/// The generated `display::mojom::DisplayModeDataView`.
pub trait DisplayModeDataView {
    /// `ReadSize`: the size, or `None` if the message does not carry a valid
    /// one.
    fn read_size(&self) -> Option<Size>;

    /// `is_interlaced()`.
    fn is_interlaced(&self) -> bool;

    /// `refresh_rate()`.
    fn refresh_rate(&self) -> f32;

    /// `vsync_rate_min()`.
    fn vsync_rate_min(&self) -> Option<f32>;
}

/// `StructTraits<...>::size`.
pub fn size(display_mode: &DisplayMode) -> Size {
    display_mode.size()
}

/// `StructTraits<...>::is_interlaced`.
pub fn is_interlaced(display_mode: &DisplayMode) -> bool {
    display_mode.is_interlaced()
}

/// `StructTraits<...>::refresh_rate`.
pub fn refresh_rate(display_mode: &DisplayMode) -> f32 {
    display_mode.refresh_rate()
}

/// `StructTraits<...>::vsync_rate_min`.
pub fn vsync_rate_min(display_mode: &DisplayMode) -> Option<f32> {
    display_mode.vsync_rate_min()
}

/// `StructTraits<...>::IsNull`.
pub fn is_null(display_mode: &Option<Box<DisplayMode>>) -> bool {
    display_mode.is_none()
}

/// `StructTraits<...>::SetToNull`.
pub fn set_to_null(output: &mut Option<Box<DisplayMode>>) {
    *output = None;
}

/// `StructTraits<...>::Read`. `None` when the size does not read. The C++
/// returns false and leaves `out` unchanged, so the caller keeps its value.
pub fn read(data: &impl DisplayModeDataView) -> Option<Box<DisplayMode>> {
    let size = data.read_size()?;
    Some(Box::new(DisplayMode::new(
        size,
        data.is_interlaced(),
        data.refresh_rate(),
        data.vsync_rate_min(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view whose size may be missing.
    struct FakeDataView {
        size: Option<Size>,
        is_interlaced: bool,
        refresh_rate: f32,
        vsync_rate_min: Option<f32>,
    }

    impl DisplayModeDataView for FakeDataView {
        fn read_size(&self) -> Option<Size> {
            self.size
        }

        fn is_interlaced(&self) -> bool {
            self.is_interlaced
        }

        fn refresh_rate(&self) -> f32 {
            self.refresh_rate
        }

        fn vsync_rate_min(&self) -> Option<f32> {
            self.vsync_rate_min
        }
    }

    #[test]
    fn read_copies_every_field() {
        let data = FakeDataView {
            size: Some(Size::new(1920, 1080)),
            is_interlaced: true,
            refresh_rate: 59.94,
            vsync_rate_min: Some(48.0),
        };
        let mode = read(&data).expect("valid data reads");
        assert_eq!(size(&mode), Size::new(1920, 1080));
        assert!(is_interlaced(&mode));
        assert_eq!(refresh_rate(&mode), 59.94);
        assert_eq!(vsync_rate_min(&mode), Some(48.0));
    }

    #[test]
    fn read_keeps_an_unset_vsync_rate_min() {
        let data = FakeDataView {
            size: Some(Size::new(800, 600)),
            is_interlaced: false,
            refresh_rate: 60.0,
            vsync_rate_min: None,
        };
        let mode = read(&data).expect("valid data reads");
        assert!(!is_interlaced(&mode));
        assert_eq!(vsync_rate_min(&mode), None);
    }

    #[test]
    fn read_fails_without_size() {
        let data = FakeDataView {
            size: None,
            is_interlaced: false,
            refresh_rate: 60.0,
            vsync_rate_min: None,
        };
        assert!(read(&data).is_none());
    }

    #[test]
    fn null_handling() {
        let mut output = read(&FakeDataView {
            size: Some(Size::new(10, 10)),
            is_interlaced: false,
            refresh_rate: 30.0,
            vsync_rate_min: None,
        });
        assert!(!is_null(&output));
        set_to_null(&mut output);
        assert!(is_null(&output));
    }
}
