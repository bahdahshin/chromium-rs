// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `platform/graphics/scrollbar_theme_settings.h` and `.cc`.
//!
//! The C++ keeps these settings in process-wide globals, and limits access to
//! a list of friend classes. Here each setting is a thread-local value, so
//! tests on different threads do not see each other's settings. The friend
//! list is not enforced; the functions are public.

use std::cell::Cell;

thread_local! {
    static MOCK_SCROLLBARS_ENABLED: Cell<bool> = const { Cell::new(false) };
    static OVERLAY_SCROLLBARS_ENABLED: Cell<bool> = const { Cell::new(false) };
    static FLUENT_SCROLLBARS_ENABLED: Cell<bool> = const { Cell::new(false) };
    static DESKTOP_ANDROID_SCROLLBARS_ENABLED: Cell<bool> = const { Cell::new(false) };
}

/// `ScrollbarThemeSettings`: the global scrollbar settings. It has no
/// instances; all functions are associated functions.
pub struct ScrollbarThemeSettings;

impl ScrollbarThemeSettings {
    pub fn set_mock_scrollbars_enabled(flag: bool) {
        MOCK_SCROLLBARS_ENABLED.with(|c| c.set(flag));
    }

    pub fn mock_scrollbars_enabled() -> bool {
        MOCK_SCROLLBARS_ENABLED.with(Cell::get)
    }

    pub fn set_overlay_scrollbars_enabled(flag: bool) {
        OVERLAY_SCROLLBARS_ENABLED.with(|c| c.set(flag));
    }

    /// This is the global overlay scrollbars setting. A page can override it
    /// for Android overlay scrollbars.
    pub fn overlay_scrollbars_enabled() -> bool {
        OVERLAY_SCROLLBARS_ENABLED.with(Cell::get)
    }

    pub fn set_fluent_scrollbars_enabled(flag: bool) {
        FLUENT_SCROLLBARS_ENABLED.with(|c| c.set(flag));
    }

    pub fn fluent_scrollbars_enabled() -> bool {
        FLUENT_SCROLLBARS_ENABLED.with(Cell::get)
    }

    pub fn set_desktop_android_scrollbars_enabled(flag: bool) {
        DESKTOP_ANDROID_SCROLLBARS_ENABLED.with(|c| c.set(flag));
    }

    pub fn desktop_android_scrollbars_enabled() -> bool {
        DESKTOP_ANDROID_SCROLLBARS_ENABLED.with(Cell::get)
    }
}
