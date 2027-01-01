// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/holding_space/holding_space_constants.h`.

use chromium_base::time::TimeDelta;
use ui_gfx_s1::geometry::insets::Insets;
use ui_gfx_s1::geometry::size::Size;

// Appearance.
pub const HOLDING_SPACE_SELECTED_OVERLAY_OPACITY: f32 = 0.3;
/// `kHoldingSpaceChildBubblePadding`: insets of 16 on every side.
pub fn holding_space_child_bubble_padding() -> Insets {
    Insets::new(16)
}
/// `kHoldingSpaceScreenCaptureSize`.
pub fn holding_space_screen_capture_size() -> Size {
    Size::new(104, 80)
}
pub const HOLDING_SPACE_BUBBLE_CONTAINER_CHILD_SPACING: i32 = 8;
pub const HOLDING_SPACE_CHILD_BUBBLE_CHILD_SPACING: i32 = 16;
pub const HOLDING_SPACE_CHIP_COUNT_PER_ROW: i32 = 2;
pub const HOLDING_SPACE_CHIP_ICON_SIZE: i32 = 24;
pub const HOLDING_SPACE_CORNER_RADIUS: i32 = 8;
pub const HOLDING_SPACE_FOCUS_CORNER_RADIUS: i32 = 11;
pub const HOLDING_SPACE_FOCUS_INSETS: i32 = -4;
pub const HOLDING_SPACE_ICON_SIZE: i32 = 20;
pub const HOLDING_SPACE_SECTION_CHEVRON_ICON_SIZE: i32 = 20;
pub const HOLDING_SPACE_SECTION_CHILD_SPACING: i32 = 16;
pub const HOLDING_SPACE_SECTION_CONTAINER_CHILD_SPACING: i32 = 8;
pub const HOLDING_SPACE_SECTION_HEADER_SPACING: i32 = 16;
pub const HOLDING_SPACE_TRAY_ICON_DEFAULT_PREVIEW_SIZE: i32 = 32;
pub const HOLDING_SPACE_TRAY_ICON_MAX_VISIBLE_PREVIEWS: i32 = 3;
pub const HOLDING_SPACE_TRAY_ICON_SIZE: i32 = 20;
pub const HOLDING_SPACE_TRAY_ICON_SMALL_PREVIEW_SIZE: i32 = 28;

/// `HoldingSpaceCommandId`: the context menu commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HoldingSpaceCommandId {
    // Core item commands.
    CopyImageToClipboard = 1,
    RemoveItem = 2,
    PinItem = 3,
    ShowInFolder = 4,
    UnpinItem = 5,
    // In-progress item commands.
    CancelItem = 6,
    OpenItem = 7,
    PauseItem = 8,
    ResumeItem = 9,
    ViewItemDetailsInBrowser = 10,
    // Tray commands.
    HidePreviews = 11,
    ShowPreviews = 12,
}

impl HoldingSpaceCommandId {
    /// `kMinValue`. Zero is used when the command id is unset.
    pub const MIN_VALUE: Self = Self::CopyImageToClipboard;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ShowPreviews;
}

// View IDs.
pub const HOLDING_SPACE_DOWNLOADS_SECTION_HEADER_ID: i32 = 1;
pub const HOLDING_SPACE_ITEM_CANCEL_BUTTON_ID: i32 = 2;
pub const HOLDING_SPACE_ITEM_CHECKMARK_ID: i32 = 3;
pub const HOLDING_SPACE_ITEM_IMAGE_ID: i32 = 4;
pub const HOLDING_SPACE_ITEM_PAUSE_BUTTON_ID: i32 = 5;
pub const HOLDING_SPACE_ITEM_PIN_BUTTON_ID: i32 = 6;
pub const HOLDING_SPACE_ITEM_PRIMARY_ACTION_CONTAINER_ID: i32 = 7;
pub const HOLDING_SPACE_ITEM_PRIMARY_CHIP_LABEL_ID: i32 = 8;
pub const HOLDING_SPACE_ITEM_RESUME_BUTTON_ID: i32 = 9;
pub const HOLDING_SPACE_ITEM_SECONDARY_ACTION_CONTAINER_ID: i32 = 10;
pub const HOLDING_SPACE_ITEM_SECONDARY_CHIP_LABEL_ID: i32 = 11;
pub const HOLDING_SPACE_PINNED_FILES_BUBBLE_ID: i32 = 12;
pub const HOLDING_SPACE_PINNED_FILES_SECTION_ID: i32 = 13;
pub const HOLDING_SPACE_PINNED_FILES_SECTION_PLACEHOLDER_G_SUITE_ICONS_ID: i32 = 14;
pub const HOLDING_SPACE_PINNED_FILES_SECTION_PLACEHOLDER_LABEL_ID: i32 = 15;
pub const HOLDING_SPACE_RECENT_FILES_BUBBLE_ID: i32 = 16;
pub const HOLDING_SPACE_RECENT_FILES_PLACEHOLDER_ID: i32 = 17;
pub const HOLDING_SPACE_SCREEN_CAPTURE_OVERLAY_ICON_ID: i32 = 18;
pub const HOLDING_SPACE_SUGGESTIONS_CHEVRON_ICON_ID: i32 = 19;
pub const HOLDING_SPACE_SUGGESTIONS_SECTION_CONTAINER_ID: i32 = 20;
pub const HOLDING_SPACE_SUGGESTIONS_SECTION_HEADER_ID: i32 = 21;
pub const HOLDING_SPACE_SUGGESTIONS_SECTION_ID: i32 = 22;
pub const HOLDING_SPACE_TRAY_DEFAULT_ICON_ID: i32 = 23;
pub const HOLDING_SPACE_TRAY_DROP_TARGET_OVERLAY_ID: i32 = 24;
pub const HOLDING_SPACE_TRAY_PREVIEWS_ICON_ID: i32 = 25;

/// The maximum allowed age of files restored into the holding space model.
/// This is not enforced for pinned items.
pub const MAX_FILE_AGE: TimeDelta = TimeDelta::from_days(1);

/// Mime type with a wildcard that matches all image types.
pub const MIME_TYPE_IMAGE: &str = "image/*";
