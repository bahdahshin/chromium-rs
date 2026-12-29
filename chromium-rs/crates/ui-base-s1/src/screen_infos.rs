// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/screen_infos.{h,cc}`: the screens that are relevant to a
//! widget, and which of them shows the widget.

use ui_gfx_s1::geometry::size::Size;

use crate::display_constants::INVALID_DISPLAY_ID;
use crate::screen_info::ScreenInfo;

/// `display::ScreenInfos`: a set of screens, and the one that is current.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenInfos {
    /// The screens.
    pub screen_infos: Vec<ScreenInfo>,
    /// The `display_id` of the current screen in `screen_infos`.
    pub current_display_id: i64,
    /// The cursor size in DIP, from the OS. It is set on Windows only.
    pub system_cursor_size: Size,
}

impl Default for ScreenInfos {
    /// `ScreenInfos::ScreenInfos()`: no screens, and no current display.
    fn default() -> Self {
        Self {
            screen_infos: Vec::new(),
            current_display_id: INVALID_DISPLAY_ID,
            system_cursor_size: Size::default(),
        }
    }
}

impl ScreenInfos {
    /// `ScreenInfos::ScreenInfos(const ScreenInfo&)`: one screen, which is the
    /// current one.
    pub fn from_screen_info(screen_info: ScreenInfo) -> Self {
        let current_display_id = screen_info.display_id;
        Self {
            screen_infos: vec![screen_info],
            current_display_id,
            system_cursor_size: Size::default(),
        }
    }

    /// `ScreenInfos::mutable_current`. The C++ `CHECK`s that the current screen
    /// is in the list. Here `None` means that it is not.
    pub fn mutable_current(&mut self) -> Option<&mut ScreenInfo> {
        let current_display_id = self.current_display_id;
        self.screen_infos
            .iter_mut()
            .find(|screen| screen.display_id == current_display_id)
    }

    /// `ScreenInfos::current`. The C++ `CHECK`s that the current screen is in the
    /// list. Here `None` means that it is not.
    pub fn current(&self) -> Option<&ScreenInfo> {
        self.screen_infos
            .iter()
            .find(|screen| screen.display_id == self.current_display_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A `ScreenInfo` needs a `DisplayColorSpaces`, and `ui-gfx-s3` has no
    // constructor for it yet. So these tests only use the empty list.

    #[test]
    fn default_has_no_current_screen() {
        let mut infos = ScreenInfos::default();
        assert!(infos.screen_infos.is_empty());
        assert_eq!(infos.current_display_id, INVALID_DISPLAY_ID);
        assert!(infos.current().is_none());
        assert!(infos.mutable_current().is_none());
    }

    #[test]
    fn no_screen_with_the_current_id() {
        let infos = ScreenInfos {
            screen_infos: Vec::new(),
            current_display_id: 5,
            system_cursor_size: Size::new(32, 32),
        };
        assert!(infos.current().is_none());
    }
}
