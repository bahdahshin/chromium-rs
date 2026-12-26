// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The displays of the desktop. Ports `remoting/host/desktop_display_info.{h,cc}`.

use std::fmt::{self, Display};

use chromium_proto::remoting::proto::control::{
    VideoLayout, VideoLayout_PixelType, VideoTrackLayout,
};
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;
use remoting_base_s1::constants::DEFAULT_DPI;
use remoting_base_s2::protocol::coordinate_conversion::to_fractional_coordinate;

use crate::webrtc_types::{DesktopSize, DesktopVector, ScreenId, FULL_DESKTOP_SCREEN_ID};

/// `BUILDFLAG(IS_CHROMEOS)`. This crate is the Linux desktop build, so it is
/// false. The ChromeOS branch of `CalcDisplayOffset` is still ported, and the
/// tests run it.
const IS_CHROMEOS: bool = false;

/// `DisplayGeometry`: one display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayGeometry {
    pub id: ScreenId,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Pixels per logical inch.
    pub dpi: u32,
    /// Bits per pixel.
    pub bpp: u32,
    /// True if this is the default display.
    pub is_default: bool,
    /// Sent to the client, informational only.
    pub display_name: String,
}

impl DisplayGeometry {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: ScreenId,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        dpi: u32,
        bpp: u32,
        is_default: bool,
        display_name: String,
    ) -> Self {
        Self {
            id,
            x,
            y,
            width,
            height,
            dpi,
            bpp,
            is_default,
            display_name,
        }
    }

    /// True if `global_absolute_coordinate` is within the display. The C++
    /// computes `x + width` as an unsigned int, and this does the same.
    pub fn contains(&self, global_absolute_coordinate: &DesktopVector) -> bool {
        let end_x = (self.x as u32).wrapping_add(self.width) as i32;
        let end_y = (self.y as u32).wrapping_add(self.height) as i32;
        global_absolute_coordinate.x() >= self.x
            && global_absolute_coordinate.x() < end_x
            && global_absolute_coordinate.y() >= self.y
            && global_absolute_coordinate.y() < end_y
    }
}

/// `DesktopDisplayInfo::PixelType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelType {
    /// Measurements are in physical screen pixels.
    Physical,
    /// Measurements are in logical pixels (DIPs).
    Logical,
}

/// `DesktopDisplayInfo`: the layout of the displays.
#[derive(Clone, Debug, Default)]
pub struct DesktopDisplayInfo {
    displays: Vec<DisplayGeometry>,
    pixel_type: Option<PixelType>,
}

impl PartialEq for DesktopDisplayInfo {
    /// Compares the displays only, not the pixel type, as the C++ does.
    fn eq(&self, other: &Self) -> bool {
        self.displays == other.displays
    }
}

impl DesktopDisplayInfo {
    /// `CalcSizeDips`. A DPI of zero is replaced with the default DPI. The
    /// arithmetic is done in 64 bits and saturates to `i32`.
    pub fn calc_size_dips(size: DesktopSize, dpi_x: i32, dpi_y: i32) -> DesktopSize {
        // Guard against invalid input.
        let dpi_x = if dpi_x == 0 { DEFAULT_DPI } else { dpi_x };
        let dpi_y = if dpi_y == 0 { DEFAULT_DPI } else { dpi_y };
        DesktopSize::new(
            scale_to_default_dpi(size.width(), dpi_x),
            scale_to_default_dpi(size.height(), dpi_y),
        )
    }

    /// Clears the display info.
    pub fn reset(&mut self) {
        self.displays.clear();
        self.pixel_type = None;
    }

    pub fn num_displays(&self) -> usize {
        self.displays.len()
    }

    /// The display with index `id`, or `None`.
    pub fn get_display_info(&self, id: u32) -> Option<&DisplayGeometry> {
        self.displays.get(id as usize)
    }

    /// The offset of the origin (upper left) of a display, for the Linux build.
    /// Unknown ids give offset 0. The C++ also logs.
    pub fn calc_display_offset(&self, disp_id: ScreenId) -> DesktopVector {
        self.calc_display_offset_for(disp_id, IS_CHROMEOS)
    }

    /// `CalcDisplayOffset`, with the platform branch as a parameter so that both
    /// branches can be tested. ChromeOS gives the display origin relative to the
    /// primary display, and the other systems give it relative to the top left
    /// of the desktop.
    fn calc_display_offset_for(&self, disp_id: ScreenId, is_chromeos: bool) -> DesktopVector {
        // On Linux and ChromeOS, the origin of the full desktop is 0,0. (The
        // Apple branch, which uses the default display, is not ported.)
        if disp_id == FULL_DESKTOP_SCREEN_ID {
            return DesktopVector::default();
        }
        // The C++ converts the id to `unsigned int`, which keeps 32 bits.
        let disp_index = (disp_id as u32) as usize;
        let Some(disp_info) = self.displays.get(disp_index) else {
            return DesktopVector::default();
        };
        let origin = DesktopVector::new(disp_info.x, disp_info.y);

        // Find the top-left-most display coordinate. This is the top left of the desktop.
        let mut dx = 0;
        let mut dy = 0;
        for display in &self.displays {
            if display.x < dx {
                dx = display.x;
            }
            if display.y < dy {
                dy = display.y;
            }
        }
        let topleft = DesktopVector::new(dx, dy);

        if is_chromeos {
            // ChromeOS offsets are relative to the origin of the primary display,
            // which is stored in the display's x and y.
            return origin;
        }
        // Offset to this screen, relative to the top left.
        origin.subtract(&topleft)
    }

    /// Adds a display to the list.
    pub fn add_display(&mut self, display: DisplayGeometry) {
        self.displays.push(display);
    }

    /// Adds the display of a video track. Its bits per pixel is 24.
    pub fn add_display_from(&mut self, track: &VideoTrackLayout) {
        self.displays.push(DisplayGeometry::new(
            track.screen_id(),
            track.position_x(),
            track.position_y(),
            track.width() as u32,
            track.height() as u32,
            track.x_dpi() as u32,
            24,
            false,
            track.display_name().to_string(),
        ));
    }

    /// The displays, in order.
    pub fn displays(&self) -> &[DisplayGeometry] {
        &self.displays
    }

    pub fn set_pixel_type(&mut self, pixel_type: Option<PixelType>) {
        self.pixel_type = pixel_type;
    }

    pub fn pixel_type(&self) -> Option<PixelType> {
        self.pixel_type
    }

    /// Converts a global absolute coordinate to a fractional coordinate. Returns
    /// `None` if it is not within any display.
    pub fn to_fractional_coordinate(
        &self,
        global_absolute_coordinate: &DesktopVector,
    ) -> Option<FractionalCoordinate> {
        let display = self
            .displays
            .iter()
            .find(|display| display.contains(global_absolute_coordinate))?;
        Some(to_fractional_coordinate(
            display.id,
            (display.width as i32, display.height as i32),
            (
                global_absolute_coordinate.x().wrapping_sub(display.x),
                global_absolute_coordinate.y().wrapping_sub(display.y),
            ),
        ))
    }

    /// The layout as a protocol message. The C++ logs a warning when two
    /// displays are the default; the last one wins here too.
    pub fn get_video_layout_proto(&self) -> Box<VideoLayout> {
        let mut layout = VideoLayout::default();
        for display in self.displays() {
            layout.video_track.push(VideoTrackLayout {
                position_x: Some(display.x),
                position_y: Some(display.y),
                width: Some(display.width as i32),
                height: Some(display.height as i32),
                x_dpi: Some(display.dpi as i32),
                y_dpi: Some(display.dpi as i32),
                screen_id: Some(display.id),
                display_name: Some(display.display_name.clone()),
                ..VideoTrackLayout::default()
            });
            if display.is_default {
                layout.primary_screen_id = Some(display.id);
            }
        }
        if let Some(pixel_type) = self.pixel_type {
            layout.pixel_type = Some(match pixel_type {
                PixelType::Logical => VideoLayout_PixelType::LOGICAL,
                PixelType::Physical => VideoLayout_PixelType::PHYSICAL,
            });
        }
        Box::new(layout)
    }

    /// Replaces the display info with the one in `layout`.
    pub fn copy_from_video_layout_proto(&mut self, layout: &VideoLayout) {
        self.reset();
        if let Some(pixel_type) = layout.pixel_type {
            if pixel_type == VideoLayout_PixelType::LOGICAL {
                self.pixel_type = Some(PixelType::Logical);
            } else if pixel_type == VideoLayout_PixelType::PHYSICAL {
                self.pixel_type = Some(PixelType::Physical);
            }
        }
        for track in &layout.video_track {
            self.add_display_from(track);
        }
    }
}

/// `value * kDefaultDpi / dpi`, saturated to `i32`. `dpi` is not zero.
fn scale_to_default_dpi(value: i32, dpi: i32) -> i32 {
    let scaled = i64::from(value) * i64::from(DEFAULT_DPI) / i64::from(dpi);
    scaled.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

impl Display for DisplayGeometry {
    /// `operator<<`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Display {}{}: {}+{}-{}x{} @ {} - {}",
            self.id,
            if self.is_default { " (primary)" } else { "" },
            self.x,
            self.y,
            self.width,
            self.height,
            self.dpi,
            self.display_name
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The Linux branch of the C++ tests, where the origin is the top left of
    // the desktop and not the primary display.
    struct Fixture {
        info: DesktopDisplayInfo,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                info: DesktopDisplayInfo::default(),
            }
        }

        fn add_display(&mut self, x: i32, y: i32, width: u32, height: u32) {
            let id = self.info.num_displays() as ScreenId;
            self.info.add_display(DisplayGeometry::new(
                id,
                x,
                y,
                width,
                height,
                96,
                24,
                false,
                "test display".to_string(),
            ));
        }

        fn verify_display_offset(&self, id: ScreenId, x: i32, y: i32) {
            let offset = self.info.calc_display_offset(id);
            assert_eq!(x, offset.x());
            assert_eq!(y, offset.y());
        }
    }

    #[test]
    fn single_display() {
        let mut f = Fixture::new();
        f.add_display(0, 0, 300, 200);
        f.verify_display_offset(0, 0, 0);
    }

    #[test]
    fn dual_display_right() {
        let mut f = Fixture::new();
        f.add_display(0, 0, 300, 200);
        f.add_display(300, 0, 500, 400);
        f.verify_display_offset(0, 0, 0);
        f.verify_display_offset(1, 300, 0);
    }

    #[test]
    fn dual_display_right_reverse_order() {
        let mut f = Fixture::new();
        f.add_display(300, 0, 500, 400);
        f.add_display(0, 0, 300, 200);
        f.verify_display_offset(0, 300, 0);
        f.verify_display_offset(1, 0, 0);
    }

    #[test]
    fn dual_display_left() {
        let mut f = Fixture::new();
        f.add_display(0, 0, 500, 400);
        f.add_display(-300, 0, 300, 200);
        f.verify_display_offset(0, 300, 0);
        f.verify_display_offset(1, 0, 0);
    }

    #[test]
    fn dual_display_left_reverse_order() {
        let mut f = Fixture::new();
        f.add_display(-300, 0, 300, 200);
        f.add_display(0, 0, 500, 400);
        f.verify_display_offset(0, 0, 0);
        f.verify_display_offset(1, 300, 0);
    }

    #[test]
    fn triple_display_middle() {
        let mut f = Fixture::new();
        f.add_display(-300, 0, 300, 200);
        f.add_display(0, 0, 500, 400); // Default display.
        f.add_display(500, 50, 400, 350);
        f.verify_display_offset(0, 0, 0);
        f.verify_display_offset(1, 300, 0);
        f.verify_display_offset(2, 800, 50);
    }

    #[test]
    fn multimon3() {
        let mut f = Fixture::new();
        f.add_display(0, 0, 500, 400); // Default display.
        f.add_display(300, 400, 600, 450);
        f.add_display(-300, 350, 300, 200);
        f.verify_display_offset(0, 300, 0);
        f.verify_display_offset(1, 600, 400);
        f.verify_display_offset(2, 0, 350);
    }

    #[test]
    fn multimon7() {
        let mut f = Fixture::new();
        f.add_display(80, -10, 70, 60);
        f.add_display(60, -50, 60, 40);
        f.add_display(-70, 40, 30, 60);
        f.add_display(135, 50, 55, 65);
        f.add_display(-40, -20, 40, 70);
        f.add_display(70, 100, 65, 20);
        f.add_display(0, 0, 80, 55); // Default display.
        f.verify_display_offset(0, 150, 40);
        f.verify_display_offset(1, 130, 0);
        f.verify_display_offset(2, 0, 90);
        f.verify_display_offset(3, 205, 100);
        f.verify_display_offset(4, 30, 30);
        f.verify_display_offset(5, 140, 150);
        f.verify_display_offset(6, 70, 50);
    }

    // The C++ tests use the ChromeOS origin (the primary display) instead of
    // the top left of the desktop when `OS_USES_PRIMARY_DISPLAY_AS_ORIGIN` is
    // set. These are the expected values of that branch.
    fn verify_chromeos_offset(f: &Fixture, id: ScreenId, x: i32, y: i32) {
        let offset = f.info.calc_display_offset_for(id, true);
        assert_eq!((offset.x(), offset.y()), (x, y), "display {id}");
    }

    #[test]
    fn chromeos_origin_is_primary_display() {
        let mut f = Fixture::new();
        f.add_display(0, 0, 500, 400);
        f.add_display(-300, 0, 300, 200);
        verify_chromeos_offset(&f, 0, 0, 0);
        verify_chromeos_offset(&f, 1, -300, 0);

        let mut f = Fixture::new();
        f.add_display(-300, 0, 300, 200);
        f.add_display(0, 0, 500, 400);
        verify_chromeos_offset(&f, 0, -300, 0);
        verify_chromeos_offset(&f, 1, 0, 0);

        let mut f = Fixture::new();
        f.add_display(-300, 0, 300, 200);
        f.add_display(0, 0, 500, 400); // Default display.
        f.add_display(500, 50, 400, 350);
        verify_chromeos_offset(&f, 0, -300, 0);
        verify_chromeos_offset(&f, 1, 0, 0);
        verify_chromeos_offset(&f, 2, 500, 50);

        let mut f = Fixture::new();
        f.add_display(0, 0, 500, 400); // Default display.
        f.add_display(300, 400, 600, 450);
        f.add_display(-300, 350, 300, 200);
        verify_chromeos_offset(&f, 0, 0, 0);
        verify_chromeos_offset(&f, 1, 300, 400);
        verify_chromeos_offset(&f, 2, -300, 350);

        let mut f = Fixture::new();
        f.add_display(80, -10, 70, 60);
        f.add_display(60, -50, 60, 40);
        f.add_display(-70, 40, 30, 60);
        f.add_display(135, 50, 55, 65);
        f.add_display(-40, -20, 40, 70);
        f.add_display(70, 100, 65, 20);
        f.add_display(0, 0, 80, 55); // Default display.
        verify_chromeos_offset(&f, 0, 80, -10);
        verify_chromeos_offset(&f, 1, 60, -50);
        verify_chromeos_offset(&f, 2, -70, 40);
        verify_chromeos_offset(&f, 3, 135, 50);
        verify_chromeos_offset(&f, 4, -40, -20);
        verify_chromeos_offset(&f, 5, 70, 100);
        verify_chromeos_offset(&f, 6, 0, 0);
    }

    #[test]
    fn to_fractional_coordinate_single_display() {
        let mut f = Fixture::new();
        let (width, height) = (300, 200);
        f.add_display(0, 0, width as u32, height as u32);

        // Top-left.
        let fractional = f.info.to_fractional_coordinate(&DesktopVector::new(0, 0));
        let fractional = fractional.expect("top-left is in the display");
        assert_eq!(fractional.screen_id(), 0);
        assert_eq!(fractional.x(), 0.0);
        assert_eq!(fractional.y(), 0.0);

        // Bottom-right.
        let fractional = f
            .info
            .to_fractional_coordinate(&DesktopVector::new(width - 1, height - 1));
        let fractional = fractional.expect("bottom-right is in the display");
        assert_eq!(fractional.screen_id(), 0);
        assert_eq!(fractional.x(), 1.0);
        assert_eq!(fractional.y(), 1.0);

        // Outside.
        assert!(f
            .info
            .to_fractional_coordinate(&DesktopVector::new(width, height))
            .is_none());
        assert!(f
            .info
            .to_fractional_coordinate(&DesktopVector::new(-1, -1))
            .is_none());
    }

    #[test]
    fn to_fractional_coordinate_multi_display() {
        let mut f = Fixture::new();
        let (width1, height1) = (300, 200);
        f.add_display(0, 0, width1 as u32, height1 as u32);
        let (width2, height2) = (500, 400);
        f.add_display(width1, 0, width2 as u32, height2 as u32);

        // Bottom-right pixel in the first display.
        let fractional = f
            .info
            .to_fractional_coordinate(&DesktopVector::new(width1 - 1, height1 - 1))
            .expect("in the first display");
        assert_eq!(fractional.screen_id(), 0);
        assert_eq!(fractional.x(), 1.0);
        assert_eq!(fractional.y(), 1.0);

        // Bottom-right pixel in the second display.
        let fractional = f
            .info
            .to_fractional_coordinate(&DesktopVector::new(width1 + width2 - 1, height2 - 1))
            .expect("in the second display");
        assert_eq!(fractional.screen_id(), 1);
        assert_eq!(fractional.x(), 1.0);
        assert_eq!(fractional.y(), 1.0);

        // Points outside of any display.
        assert!(f
            .info
            .to_fractional_coordinate(&DesktopVector::new(-1, -1))
            .is_none());
        assert!(f
            .info
            .to_fractional_coordinate(&DesktopVector::new(width1 + width2, 0))
            .is_none());
    }

    #[test]
    fn video_layout_round_trip() {
        let mut info = DesktopDisplayInfo::default();
        info.add_display(DisplayGeometry::new(
            7,
            -5,
            10,
            300,
            200,
            96,
            24,
            true,
            "primary".to_string(),
        ));
        info.set_pixel_type(Some(PixelType::Logical));
        let layout = info.get_video_layout_proto();
        assert_eq!(layout.primary_screen_id, Some(7));
        assert_eq!(layout.pixel_type, Some(VideoLayout_PixelType::LOGICAL));

        // AddDisplayFrom does not read the default flag, as in the C++, so the
        // copy has no primary display.
        let mut copy = DesktopDisplayInfo::default();
        copy.copy_from_video_layout_proto(&layout);
        assert_eq!(copy.num_displays(), 1);
        let display = copy.get_display_info(0).expect("one display");
        assert_eq!(display.id, 7);
        assert_eq!(display.x, -5);
        assert_eq!(display.bpp, 24);
        assert!(!display.is_default);
        assert_eq!(display.display_name, "primary");
        assert_eq!(copy.pixel_type(), Some(PixelType::Logical));
    }
}
