// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/find_bar/find_bar_platform_helper.{h,cc}`.
//!
//! The platform helpers are created only on macOS, and `create()` returns no
//! helper on the other platforms, as the C++ does.

/// `FindBarPlatformHelper`: handles all platform specific operations on behalf
/// of the `FindBarController`.
pub trait FindBarPlatformHelper {
    /// Called when the user changes the find text to `text`.
    fn on_user_changed_find_text(&mut self, text: &[u16]);
}

/// `FindBarPlatformHelper::Create()`: returns no helper outside macOS.
pub fn create<C: ?Sized>(_find_bar_controller: &C) -> Option<Box<dyn FindBarPlatformHelper>> {
    None
}

/// The state that the C++ base class keeps: the controller that the helper
/// works for, which is not owned by it.
pub struct FindBarPlatformHelperBase<'a, C: ?Sized> {
    /// `find_bar_controller_`.
    pub find_bar_controller: &'a C,
}

impl<'a, C: ?Sized> FindBarPlatformHelperBase<'a, C> {
    /// `FindBarPlatformHelper(FindBarController*)`.
    pub fn new(find_bar_controller: &'a C) -> Self {
        Self {
            find_bar_controller,
        }
    }
}
