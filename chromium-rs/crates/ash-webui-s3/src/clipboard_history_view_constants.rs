// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/clipboard/views/clipboard_history_view_constants.h`: the sizes, margins
//! and radii of the clipboard history views.
//!
//! The C++ constants of `gfx::Insets` and `gfx::Size` are functions here, since
//! the constructors of those types are not `const`. The numbers are the same.

use ui_gfx_s1::geometry::insets::Insets;
use ui_gfx_s1::geometry::size::Size;

/// The insets within the contents view.
pub const CONTENTS_VERTICAL_INSET: i32 = 8;
/// `kContentsInsets`.
pub fn contents_insets() -> Insets {
    Insets::vh(CONTENTS_VERTICAL_INSET, 16)
}

/// The padding vertically separating the Ctrl+V label from the contents view.
pub const CTRL_V_LABEL_PADDING: i32 = 6;

/// The corner radius for the footer content v2 background.
pub const FOOTER_CONTENT_V2_BACKGROUND_CORNER_RADIUS: i32 = 8;

/// The child spacing for footer content v2.
pub const FOOTER_CONTENT_V2_CHILD_SPACING: i32 = 6;

/// The icon size for footer content v2.
pub const FOOTER_CONTENT_V2_ICON_SIZE: i32 = 20;

/// The inline icon size for footer content v2.
pub const FOOTER_CONTENT_V2_INLINE_ICON_SIZE: i32 = 16;

/// `kFooterContentV2Insets`.
pub fn footer_content_v2_insets() -> Insets {
    Insets::new(8)
}

/// `kFooterContentV2Margins`.
pub fn footer_content_v2_margins() -> Insets {
    Insets::tlbr(8, 12, 12, 12)
}

/// `kDeleteButtonSize`: the size of the delete button.
pub fn delete_button_size() -> Size {
    Size::new(16, 16)
}

/// `kDeleteButtonV2Size`: the size of the delete button v2.
pub fn delete_button_v2_size() -> Size {
    Size::new(20, 20)
}

/// The size of the delete button icon.
pub const DELETE_BUTTON_ICON_SIZE: i32 = 8;

/// The size of the delete button v2 icon.
pub const DELETE_BUTTON_V2_ICON_SIZE: i32 = 20;

/// The maximum number of lines allotted to a text item's label when the
/// clipboard history refresh is enabled.
pub const TEXT_ITEM_MAX_LINES: usize = 2;

/// `kTextItemDeleteButtonMargins`: the margins of the `DeleteButton` instance
/// showing on a `ClipboardHistoryTextItemView`.
pub fn text_item_delete_button_margins() -> Insets {
    Insets::tlbr(0, 8, 0, 4)
}

/// `kBitmapItemDeleteButtonMargins`: the margins of the `DeleteButton` instance
/// showing on `ClipboardHistoryBitmapItemView`.
pub fn bitmap_item_delete_button_margins() -> Insets {
    Insets::tlbr(4, 0, 0, 4)
}

/// The width and height of the placeholder icon for an unrendered HTML
/// preview.
pub const BITMAP_ITEM_PLACEHOLDER_ICON_SIZE: i32 = 32;

/// The preferred height of `ClipboardHistoryLabel`.
pub const LABEL_PREFERRED_HEIGHT: i32 = 20;

/// The maximum number of lines shown in the hover tooltip for a multi-link
/// `ClipboardHistoryItemView`. ChromeOS system tooltips render at most three
/// lines.
pub const MAX_TOOLTIP_LINES: usize = 3;

/// The preferred height of the image view showing on
/// `ClipboardHistoryBitmapItemView`.
pub const IMAGE_VIEW_PREFERRED_HEIGHT: i32 = 72;

/// The radius of the image view's rounded corners when offset by a background.
pub const IMAGE_BACKGROUND_CORNER_RADIUS: f32 = 12.0;

/// The radius of the image view's rounded corners when surrounded by a border.
pub const IMAGE_BORDER_CORNER_RADIUS: f32 = 4.0;

/// The height of the region cut out from a contents view when the refresh is
/// enabled and the menu item's delete button is showing.
pub const CORNER_CUTOUT_HEIGHT: f32 = 38.0;

/// The preferred size for an item's icon.
pub fn icon_size() -> Size {
    Size::new(20, 20)
}

/// The margins for an item's icon.
pub fn icon_margins() -> Insets {
    Insets::tlbr(0, 0, 0, 12)
}

/// The thickness of the image border.
pub const IMAGE_BORDER_THICKNESS: i32 = 1;

/// The margins for inline icons.
pub fn inline_icon_margins() -> Insets {
    Insets::tlbr(2, 4, 0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insets_and_sizes_have_the_header_values() {
        assert_eq!(Insets::vh(8, 16), contents_insets());
        assert_eq!(Insets::new(8), footer_content_v2_insets());
        assert_eq!(Insets::tlbr(8, 12, 12, 12), footer_content_v2_margins());
        assert_eq!(Size::new(16, 16), delete_button_size());
        assert_eq!(Size::new(20, 20), delete_button_v2_size());
        assert_eq!(Insets::tlbr(0, 8, 0, 4), text_item_delete_button_margins());
        assert_eq!(
            Insets::tlbr(4, 0, 0, 4),
            bitmap_item_delete_button_margins()
        );
        assert_eq!(Size::new(20, 20), icon_size());
        assert_eq!(Insets::tlbr(0, 0, 0, 12), icon_margins());
        assert_eq!(Insets::tlbr(2, 4, 0, 0), inline_icon_margins());
    }

    #[test]
    fn numbers_have_the_header_values() {
        assert_eq!(8, CONTENTS_VERTICAL_INSET);
        assert_eq!(6, CTRL_V_LABEL_PADDING);
        assert_eq!(8, FOOTER_CONTENT_V2_BACKGROUND_CORNER_RADIUS);
        assert_eq!(6, FOOTER_CONTENT_V2_CHILD_SPACING);
        assert_eq!(20, FOOTER_CONTENT_V2_ICON_SIZE);
        assert_eq!(16, FOOTER_CONTENT_V2_INLINE_ICON_SIZE);
        assert_eq!(8, DELETE_BUTTON_ICON_SIZE);
        assert_eq!(20, DELETE_BUTTON_V2_ICON_SIZE);
        assert_eq!(2, TEXT_ITEM_MAX_LINES);
        assert_eq!(32, BITMAP_ITEM_PLACEHOLDER_ICON_SIZE);
        assert_eq!(20, LABEL_PREFERRED_HEIGHT);
        assert_eq!(3, MAX_TOOLTIP_LINES);
        assert_eq!(72, IMAGE_VIEW_PREFERRED_HEIGHT);
        assert_eq!(12.0, IMAGE_BACKGROUND_CORNER_RADIUS);
        assert_eq!(4.0, IMAGE_BORDER_CORNER_RADIUS);
        assert_eq!(38.0, CORNER_CUTOUT_HEIGHT);
        assert_eq!(1, IMAGE_BORDER_THICKNESS);
    }
}
