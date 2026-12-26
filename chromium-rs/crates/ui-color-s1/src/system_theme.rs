// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/color/system_theme.h`: the system theme that colours can come from.

/// `ui::SystemTheme`. The values are stored in prefs and logged in UMA, so they
/// must not change.
///
/// The GTK and Qt values exist on Linux. They are always present here, so the
/// enum has the Linux values in every build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SystemTheme {
    /// Classic theme, used in the default or users' chosen theme.
    #[default]
    Default = 0,
    /// GTK theme. Linux only in C++.
    Gtk = 1,
    /// Qt theme. Linux only in C++.
    Qt = 2,
}

/// `ui::SystemTheme::kMaxValue` with the Linux values (`kQt`).
pub const SYSTEM_THEME_MAX_VALUE: SystemTheme = SystemTheme::Qt;
