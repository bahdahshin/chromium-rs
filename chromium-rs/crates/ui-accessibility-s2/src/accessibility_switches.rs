// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/accessibility_switches.h` and `.cc`.

use chromium_base::command_line::CommandLine;

pub const ENABLE_EXPERIMENTAL_ACCESSIBILITY_AUTOCLICK: &str =
    "enable-experimental-accessibility-autoclick";
pub const ENABLE_EXPERIMENTAL_ACCESSIBILITY_LABELS_DEBUGGING: &str =
    "enable-experimental-accessibility-labels-debugging";
pub const ENABLE_EXPERIMENTAL_ACCESSIBILITY_SWITCH_ACCESS_TEXT: &str =
    "enable-experimental-accessibility-switch-access-text";
pub const ENABLE_MAGNIFIER_DEBUG_DRAW_RECT: &str = "enable-magnifier-debug-draw-rect";
pub const ENABLE_MAC_ACCESSIBILITY_API_MIGRATION: &str = "enable-mac-accessibility-api-migration";
pub const GENERATE_ACCESSIBILITY_TEST_EXPECTATIONS: &str =
    "generate-accessibility-test-expectations";
pub const DISABLE_RENDERER_ACCESSIBILITY: &str = "disable-renderer-accessibility";
pub const FORCE_RENDERER_ACCESSIBILITY: &str = "force-renderer-accessibility";

/// `switches::IsExperimentalAccessibilitySwitchAccessTextEnabled()`. The C++
/// reads the process command line; here the caller passes it.
pub fn is_experimental_accessibility_switch_access_text_enabled(
    command_line: &CommandLine,
) -> bool {
    command_line.has_switch(ENABLE_EXPERIMENTAL_ACCESSIBILITY_SWITCH_ACCESS_TEXT)
}

/// `switches::IsMagnifierDebugDrawRectEnabled()`. The caller passes the
/// command line; see `is_experimental_accessibility_switch_access_text_enabled`.
pub fn is_magnifier_debug_draw_rect_enabled(command_line: &CommandLine) -> bool {
    command_line.has_switch(ENABLE_MAGNIFIER_DEBUG_DRAW_RECT)
}
