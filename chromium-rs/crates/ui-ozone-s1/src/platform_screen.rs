// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/ozone/public/platform_screen.h` and `.cc`: `PlatformScreen`, the
//! platform's view of the displays, the cursor and the screensaver.
//!
//! `display::Display` and `display::DisplayObserver` are not in any crate, so
//! they are associated types of the trait. The `NOTIMPLEMENTED_LOG_ONCE()`
//! logging of the C++ defaults is not written.

use std::collections::BTreeSet;

use chromium_base::time::TimeDelta;
use chromium_base::value::{Dict, List, Value};
use ui_gfx_s1::geometry::Point;
use ui_gfx_s1::native_ui_types::{AcceleratedWidget, NULL_ACCELERATED_WIDGET};
use ui_gfx_s2::geometry::Rect;
use ui_gfx_s8::gpu_extra_info::GpuExtraInfo;

/// `PlatformScreen::PlatformScreenSaverSuspender`: while it exists, the
/// platform's screensaver stays suspended. Its drop un-suspends it if it is
/// the last one.
pub trait PlatformScreenSaverSuspender {}

/// `PlatformScreen`. The methods without a body are pure virtual in C++.
pub trait PlatformScreen {
    /// `display::Display`.
    type Display: Clone;

    /// `display::DisplayObserver`.
    type DisplayObserver: ?Sized;

    /// Provides a display for each physical display available to Chrome.
    fn get_all_displays(&self) -> &[Self::Display];

    /// The display whose origin is (0, 0) in the screen.
    fn get_primary_display(&self) -> Self::Display;

    /// The display that `widget` occupies.
    fn get_display_for_accelerated_widget(&self, widget: AcceleratedWidget) -> Self::Display;

    /// The cursor position in DIPs, relative to the screen's origin.
    fn get_cursor_screen_point(&self) -> Point;

    /// True if the cursor is over `widget`.
    fn is_accelerated_widget_under_cursor(&self, widget: AcceleratedWidget) -> bool {
        self.get_accelerated_widget_at_screen_point(self.get_cursor_screen_point()) == widget
    }

    /// The accelerated widget at `point_in_dip`.
    fn get_accelerated_widget_at_screen_point(&self, point_in_dip: Point) -> AcceleratedWidget;

    /// The top level accelerated widget at `point_in_dip`, not counting those
    /// in `ignore`. The default has none.
    fn get_local_process_widget_at_point(
        &self,
        _point_in_dip: Point,
        _ignore: &BTreeSet<AcceleratedWidget>,
    ) -> AcceleratedWidget {
        NULL_ACCELERATED_WIDGET
    }

    /// The display nearest `point_in_dip`.
    fn get_display_nearest_point(&self, point_in_dip: Point) -> Self::Display;

    /// The display that most closely intersects `match_rect`.
    fn get_display_matching(&self, match_rect: Rect) -> Self::Display;

    /// Suspends the screensaver until the returned suspender is dropped. The
    /// default returns `None`, as a failed suspension does.
    fn suspend_screen_saver(&mut self) -> Option<Box<dyn PlatformScreenSaverSuspender>> {
        None
    }

    /// True if the screensaver is running. The default is false.
    fn is_screen_saver_active(&self) -> bool {
        false
    }

    /// The idle time. The default is zero.
    fn calculate_idle_time(&self) -> TimeDelta {
        TimeDelta::from_secs(0)
    }

    /// Adds a display observer.
    fn add_observer(&mut self, observer: &Self::DisplayObserver);

    /// Removes a display observer.
    fn remove_observer(&mut self, observer: &Self::DisplayObserver);

    /// The current workspace. The default is the empty string, which means the
    /// platform does not support it.
    fn get_current_workspace(&self) -> String {
        String::new()
    }

    /// A description of the window manager, the desktop and other system
    /// properties related to compositing. The default is an empty list.
    fn get_gpu_extra_info(&self, _gpu_extra_info: &GpuExtraInfo) -> List {
        List::new()
    }

    /// The preferred scale factor for `widget`, if any. The default has none.
    fn get_preferred_scale_factor_for_accelerated_widget(
        &self,
        _widget: AcceleratedWidget,
    ) -> Option<f32> {
        None
    }

    /// True when running in headless mode. The default is false.
    fn is_headless(&self) -> bool {
        false
    }
}

/// `PlatformScreen::StorePlatformNameIntoListOfValues` (protected): appends a
/// dictionary with the description "Ozone platform" and the platform name.
pub fn store_platform_name_into_list_of_values(values: &mut List, platform_name: &str) {
    let mut dict = Dict::new();
    dict.insert(
        "description".to_owned(),
        Value::String("Ozone platform".to_owned()),
    );
    dict.insert("value".to_owned(), Value::String(platform_name.to_owned()));
    values.push(Value::Dict(dict));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_name_is_stored_as_a_dictionary() {
        let mut values = List::new();
        store_platform_name_into_list_of_values(&mut values, "wayland");
        let mut expected = Dict::new();
        expected.insert(
            "description".to_owned(),
            Value::String("Ozone platform".to_owned()),
        );
        expected.insert("value".to_owned(), Value::String("wayland".to_owned()));
        assert_eq!(values, vec![Value::Dict(expected)]);
    }
}
