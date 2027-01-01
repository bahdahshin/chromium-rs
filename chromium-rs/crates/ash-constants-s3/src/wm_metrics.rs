// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Snap action sources and histogram names of `ash/wm/wm_metrics.h`, with the
//! text of `operator<<` from `ash/wm/wm_metrics.cc`.

use std::fmt;

/// `ash::WindowSnapActionSource`: what started a window snap. The C++ removed
/// the numbers 16 and 17, which are not used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum WindowSnapActionSource {
    NotSpecified = 0,
    DragWindowToEdgeToSnap = 1,
    LongPressCaptionButtonToSnap = 2,
    KeyboardShortcutToSnap = 3,
    DragOrSelectOverviewWindowToSnap = 4,
    LongPressOverviewButtonToSnap = 5,
    DragUpFromShelfToSnap = 6,
    DragDownFromTopToSnap = 7,
    DragTabToSnap = 8,
    AutoSnapInSplitView = 9,
    SnapByWindowStateRestore = 10,
    SnapByWindowLayoutMenu = 11,
    SnapByFullRestoreOrDeskTemplateOrSavedDesk = 12,
    SnapByClamshellTabletTransition = 13,
    SnapByDeskOrSessionChange = 14,
    SnapGroupWindowUpdate = 15,
    SnapBySwapWindowsInSnapGroup = 18,
}

impl WindowSnapActionSource {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SnapBySwapWindowsInSnapGroup;
}

impl fmt::Display for WindowSnapActionSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::NotSpecified => "NotSpecified",
            Self::DragWindowToEdgeToSnap => "DragWindowToEdgeToSnap",
            Self::LongPressCaptionButtonToSnap => "LongPressCaptionButtonToSnap",
            Self::KeyboardShortcutToSnap => "KeyboardShortcutToSnap",
            Self::DragOrSelectOverviewWindowToSnap => "DragOrSelectOverviewWindowToSnap",
            Self::LongPressOverviewButtonToSnap => "LongPressOverviewButtonToSnap",
            Self::DragUpFromShelfToSnap => "DragUpFromShelfToSnap",
            Self::DragDownFromTopToSnap => "DragDownFromTopToSnap",
            Self::DragTabToSnap => "DragTabToSnap",
            Self::AutoSnapInSplitView => "AutoSnapInSplitView",
            Self::SnapByWindowStateRestore => "SnapByWindowStateRestore",
            Self::SnapByWindowLayoutMenu => "SnapByWindowLayoutMenu",
            Self::SnapByFullRestoreOrDeskTemplateOrSavedDesk => {
                "SnapByFullRestoreOrDeskTemplateOrSavedDesk"
            }
            Self::SnapByClamshellTabletTransition => "SnapByClamshellTabletTransition",
            Self::SnapByDeskOrSessionChange => "SnapByDeskOrSessionChange",
            Self::SnapGroupWindowUpdate => "SnapGroupWindowUpdate",
            Self::SnapBySwapWindowsInSnapGroup => "SnapBySwapWindowsInSnapGroup",
        };
        f.write_str(text)
    }
}

pub const WINDOW_SNAP_ACTION_SOURCE_HISTOGRAM: &str = "Ash.Wm.WindowSnapActionSource2";
pub const MULTI_WINDOW_RESIZER_SHOW: &str = "MultiWindowResizerShow";
pub const MULTI_WINDOW_RESIZER_SHOW_TWO_WINDOWS_SNAPPED: &str =
    "MultiWindowResizerShow_TwoWindowsSnapped";
pub const MULTI_WINDOW_RESIZER_CLICK: &str = "MultiWindowResizerClick";
pub const MULTI_WINDOW_RESIZER_CLICK_TWO_WINDOWS_SNAPPED: &str =
    "MultiWindowResizerClick_TwoWindowsSnapped";
pub const MULTI_WINDOW_RESIZER_SHOW_HISTOGRAM_NAME: &str = "Ash.Wm.MultiWindowResizerShow";
pub const MULTI_WINDOW_RESIZER_SHOW_TWO_WINDOWS_SNAPPED_HISTOGRAM_NAME: &str =
    "Ash.Wm.MultiWindowResizerShowTwoWindowsSnapped";
pub const MULTI_WINDOW_RESIZER_CLICK_HISTOGRAM_NAME: &str = "Ash.Wm.MultiWindowResizerClick";
pub const MULTI_WINDOW_RESIZER_CLICK_TWO_WINDOWS_SNAPPED_HISTOGRAM_NAME: &str =
    "Ash.Wm.MultiWindowResizerClickTwoWindowsSnapped";
pub const WINDOW_SPLITTING_DRAG_TYPE_HISTOGRAM_NAME: &str = "Ash.Wm.WindowSplitting.DragType";
pub const WINDOW_SPLITTING_SPLIT_REGION_HISTOGRAM_NAME: &str = "Ash.Wm.WindowSplitting.SplitRegion";
pub const WINDOW_SPLITTING_DRAG_DURATION_PER_SPLIT_HISTOGRAM_NAME: &str =
    "Ash.Wm.WindowSplitting.DragDuration.PerSplit";
pub const WINDOW_SPLITTING_DRAG_DURATION_PER_NO_SPLIT_HISTOGRAM_NAME: &str =
    "Ash.Wm.WindowSplitting.DragDuration.PerNoSplit";
pub const WINDOW_SPLITTING_PREVIEWS_SHOWN_COUNT_PER_SPLIT_DRAG_HISTOGRAM_NAME: &str =
    "Ash.Wm.WindowSplitting.PreviewsShownCount.PerSplit";
pub const WINDOW_SPLITTING_PREVIEWS_SHOWN_COUNT_PER_NO_SPLIT_DRAG_HISTOGRAM_NAME: &str =
    "Ash.Wm.WindowSplitting.PreviewsShownCount.PerNoSplit";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_sources_keep_their_values_and_names() {
        assert_eq!(WindowSnapActionSource::NotSpecified as i32, 0);
        assert_eq!(
            WindowSnapActionSource::SnapBySwapWindowsInSnapGroup as i32,
            18
        );
        assert_eq!(
            WindowSnapActionSource::MAX_VALUE,
            WindowSnapActionSource::SnapBySwapWindowsInSnapGroup
        );
        assert_eq!(
            WindowSnapActionSource::NotSpecified.to_string(),
            "NotSpecified"
        );
        assert_eq!(
            WindowSnapActionSource::DragOrSelectOverviewWindowToSnap.to_string(),
            "DragOrSelectOverviewWindowToSnap"
        );
    }

    #[test]
    fn histogram_names_are_the_cpp_strings() {
        assert_eq!(
            WINDOW_SNAP_ACTION_SOURCE_HISTOGRAM,
            "Ash.Wm.WindowSnapActionSource2"
        );
        assert_eq!(
            WINDOW_SPLITTING_PREVIEWS_SHOWN_COUNT_PER_NO_SPLIT_DRAG_HISTOGRAM_NAME,
            "Ash.Wm.WindowSplitting.PreviewsShownCount.PerNoSplit"
        );
    }
}
