// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/coordinate_converter.{h,cc}`.

use chromium_proto::remoting::proto::control::VideoLayout;
use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;

/// Scales a fraction in `[0, 1]` to a pixel of a monitor that starts at
/// `minimum` and is `size` pixels wide. The result is clamped to the monitor.
fn scale_and_clamp(fraction: f32, minimum: i32, size: i32) -> i32 {
    // base::ClampRound rounds half away from zero.
    let scaled = (fraction * size as f32).round() as i32;
    // std::clamp(scaled, 0, size - 1), without the panic for an empty monitor.
    let max = size.saturating_sub(1);
    let scaled = if scaled < 0 {
        0
    } else if scaled > max {
        max
    } else {
        scaled
    };
    scaled.saturating_add(minimum)
}

/// Converts fractional coordinates to global absolute coordinates, using the
/// video layout of the session.
#[derive(Default)]
pub struct CoordinateConverter {
    video_layout: VideoLayout,
}

impl CoordinateConverter {
    /// Creates a converter with an empty video layout.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the video layout to be used to convert fractional coordinates for
    /// injection.
    pub fn set_video_layout(&mut self, layout: VideoLayout) {
        self.video_layout = layout;
    }

    /// Converts the fractional coordinate to a global absolute coordinate. Returns
    /// `None` if the conversion fails, usually because the screen ID is not
    /// found.
    pub fn to_global_absolute_coordinate(
        &self,
        fractional: &FractionalCoordinate,
    ) -> Option<(i32, i32)> {
        if fractional.x.is_none() || fractional.y.is_none() {
            return None;
        }
        let screen_id = fractional.screen_id?;
        let monitor = self
            .video_layout
            .video_track
            .iter()
            .find(|track| track.screen_id.is_some() && track.screen_id == Some(screen_id))?;
        debug_assert!(monitor.position_x.is_some());
        debug_assert!(monitor.position_y.is_some());
        debug_assert!(monitor.width.is_some());
        debug_assert!(monitor.height.is_some());
        let bounds_x = monitor.position_x.unwrap_or(0);
        let bounds_y = monitor.position_y.unwrap_or(0);
        let bounds_width = monitor.width.unwrap_or(0);
        let bounds_height = monitor.height.unwrap_or(0);
        let new_x = scale_and_clamp(fractional.x.unwrap_or(0.0), bounds_x, bounds_width);
        let new_y = scale_and_clamp(fractional.y.unwrap_or(0.0), bounds_y, bounds_height);
        Some((new_x, new_y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::remoting::proto::control::VideoTrackLayout;

    /// A screen of the layout: id, x, y, width and height.
    struct Screen {
        id: i64,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    }

    const SIMPLE_LAYOUT: [Screen; 2] = [
        Screen {
            id: 1,
            x: 0,
            y: 0,
            width: 200,
            height: 100,
        },
        Screen {
            id: 2,
            x: 200,
            y: 100,
            width: 300,
            height: 200,
        },
    ];

    fn build_layout(screens: &[Screen]) -> VideoLayout {
        VideoLayout {
            video_track: screens
                .iter()
                .map(|screen| VideoTrackLayout {
                    screen_id: Some(screen.id),
                    position_x: Some(screen.x),
                    position_y: Some(screen.y),
                    width: Some(screen.width),
                    height: Some(screen.height),
                    ..VideoTrackLayout::default()
                })
                .collect(),
            ..VideoLayout::default()
        }
    }

    fn build_fractional_coordinates(id: Option<i64>, x: f32, y: f32) -> FractionalCoordinate {
        FractionalCoordinate {
            screen_id: id,
            x: Some(x),
            y: Some(y),
            ..FractionalCoordinate::default()
        }
    }

    fn converter() -> CoordinateConverter {
        let mut converter = CoordinateConverter::new();
        converter.set_video_layout(build_layout(&SIMPLE_LAYOUT));
        converter
    }

    #[test]
    fn basic_calculation() {
        let converter = converter();
        let convert = |id, x, y| {
            converter.to_global_absolute_coordinate(&build_fractional_coordinates(Some(id), x, y))
        };
        assert_eq!(convert(1, 0.0, 0.0), Some((0, 0)));
        assert_eq!(convert(1, 0.5, 0.5), Some((100, 50)));
        assert_eq!(convert(1, 1.0, 1.0), Some((199, 99)));
        assert_eq!(convert(2, 0.0, 0.0), Some((200, 100)));
        assert_eq!(convert(2, 0.5, 0.5), Some((350, 200)));
        assert_eq!(convert(2, 1.0, 1.0), Some((499, 299)));
    }

    #[test]
    fn invalid_screen_id() {
        let converter = converter();
        assert_eq!(
            converter.to_global_absolute_coordinate(&build_fractional_coordinates(
                Some(9),
                0.5,
                0.5
            )),
            None
        );
    }

    #[test]
    fn no_screen_id() {
        let converter = converter();
        assert_eq!(
            converter.to_global_absolute_coordinate(&build_fractional_coordinates(None, 0.5, 0.5)),
            None
        );
    }

    #[test]
    fn clamping() {
        let converter = converter();
        // Values outside [0, 1] are clamped.
        assert_eq!(
            converter.to_global_absolute_coordinate(&build_fractional_coordinates(
                Some(1),
                -0.1,
                -0.1
            )),
            Some((0, 0))
        );
        assert_eq!(
            converter.to_global_absolute_coordinate(&build_fractional_coordinates(
                Some(1),
                1.1,
                1.1
            )),
            Some((199, 99))
        );
    }
}
