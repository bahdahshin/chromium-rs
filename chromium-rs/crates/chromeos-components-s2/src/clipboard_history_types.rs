// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ui/clipboard_history/clipboard_history_types.h`.

use chromium_base::token::UnguessableToken;

/// `clipboard_history::ShowSource`. The values are the ones of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ShowSource {
    /// Shown by the accelerator (search + v).
    Accelerator = 0,
    /// Shown by a render view's context menu.
    RenderViewContextMenu = 1,
    /// Shown by a textfield context menu.
    TextfieldContextMenu = 2,
    /// Shown by the virtual keyboard.
    VirtualKeyboard = 3,
    /// Deprecated: used as default value in case of version skew.
    Unknown = 4,
    /// Deprecated: shown by a toast.
    Toast = 5,
    /// Deprecated: shown by long-pressing Ctrl+V.
    ControlVLongpress = 6,
    /// Shown from the submenu embedded in a render view's context menu.
    RenderViewContextSubmenu = 7,
    /// Shown from the submenu embedded in a textfield context menu.
    TextfieldContextSubmenu = 8,
}

impl ShowSource {
    /// `kMinValue`.
    pub const MIN_VALUE: ShowSource = ShowSource::Accelerator;
    /// `kMaxValue`.
    pub const MAX_VALUE: ShowSource = ShowSource::TextfieldContextSubmenu;
}

/// `clipboard_history::DisplayFormat`. The values are the ones of the C++
/// enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum DisplayFormat {
    #[default]
    Unknown = -1,
    Text = 0,
    Png = 1,
    Html = 2,
    File = 3,
}

impl DisplayFormat {
    /// `kMinValue`.
    pub const MIN_VALUE: DisplayFormat = DisplayFormat::Unknown;
    /// `kMaxValue`.
    pub const MAX_VALUE: DisplayFormat = DisplayFormat::File;
}

/// `clipboard_history::ItemDescriptor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemDescriptor {
    /// The unique identifier of the item. `None` is the empty token.
    pub item_id: Option<UnguessableToken>,
    /// The format of the clipboard data.
    pub display_format: DisplayFormat,
    /// The text displayed in the clipboard history menu. `std::u16string`.
    pub display_text: Vec<u16>,
    /// The number of files in the item.
    pub file_count: usize,
    /// The number of links in the item.
    pub link_count: usize,
    /// Secondary text displayed below `display_text`, if any.
    pub secondary_label: Vec<u16>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn show_source_values_and_bounds() {
        assert_eq!(ShowSource::Accelerator as i32, 0);
        assert_eq!(ShowSource::Unknown as i32, 4);
        assert_eq!(ShowSource::TextfieldContextSubmenu as i32, 8);
        assert_eq!(ShowSource::MIN_VALUE, ShowSource::Accelerator);
        assert_eq!(ShowSource::MAX_VALUE, ShowSource::TextfieldContextSubmenu);
    }

    #[test]
    fn display_format_values_and_bounds() {
        assert_eq!(DisplayFormat::Unknown as i32, -1);
        assert_eq!(DisplayFormat::File as i32, 3);
        assert_eq!(DisplayFormat::MIN_VALUE, DisplayFormat::Unknown);
        assert_eq!(DisplayFormat::MAX_VALUE, DisplayFormat::File);
    }

    #[test]
    fn item_descriptor_defaults() {
        let item = ItemDescriptor::default();
        assert_eq!(item.item_id, None);
        assert_eq!(item.display_format, DisplayFormat::Unknown);
        assert!(item.display_text.is_empty());
        assert_eq!(item.file_count, 0);
        assert_eq!(item.link_count, 0);
        assert!(item.secondary_label.is_empty());
    }
}
