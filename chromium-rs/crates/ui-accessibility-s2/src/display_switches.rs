// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/display/display_switches.h` and `.cc`.
//!
//! The two switches at the end are defined in C++ only for ChromeOS. They are
//! kept here, since they are plain names that a caller may test.

pub const ENABLE_SOFTWARE_MIRRORING: &str = "ash-enable-software-mirroring";
pub const ENSURE_FORCED_COLOR_PROFILE: &str = "ensure-forced-color-profile";
pub const FORCE_DISPLAY_COLOR_PROFILE: &str = "force-color-profile";
pub const FORCE_RASTER_COLOR_PROFILE: &str = "force-raster-color-profile";
pub const FORCE_DEVICE_SCALE_FACTOR: &str = "force-device-scale-factor";
pub const HOST_WINDOW_BOUNDS: &str = "ash-host-window-bounds";
pub const SECONDARY_DISPLAY_LAYOUT: &str = "secondary-display-layout";
pub const SCREEN_CONFIG: &str = "screen-config";
pub const USE_FIRST_DISPLAY_AS_INTERNAL: &str = "use-first-display-as-internal";

/// `switches::kDisplayProperties`, ChromeOS only in C++.
pub const DISPLAY_PROPERTIES: &str = "display-properties";
/// `switches::kEnableUnifiedDesktop`, ChromeOS only in C++.
pub const ENABLE_UNIFIED_DESKTOP: &str = "ash-enable-unified-desktop";
