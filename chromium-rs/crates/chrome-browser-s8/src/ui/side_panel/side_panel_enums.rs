// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/side_panel/side_panel_enums.h`.
//!
//! The values are persisted to logs, so they keep their C++ numbers. The
//! Android-only values (`kWindowResized` of the open trigger and of the hide
//! reason) are left out.

use std::collections::BTreeSet;

/// `SidePanelOpenTrigger`. Value 15 is deprecated in the C++ and not listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SidePanelOpenTrigger {
    ToolbarButton = 0,
    SideSearchPageAction = 2,
    NotesInPageContextMenu = 3,
    ComboboxSelected = 4,
    TabChanged = 5,
    SidePanelEntryDeregistered = 6,
    IphSideSearchAutoTrigger = 7,
    ContextMenuSearchOption = 8,
    ReadAnythingContextMenu = 9,
    ExtensionEntryRegistered = 10,
    BookmarkBar = 11,
    PinnedEntryToolbarButton = 12,
    AppMenu = 13,
    OpenedInNewTabFromSidePanel = 14,
    ReadAnythingNavigationThrottle = 16,
    OverflowMenu = 17,
    Extension = 18,
    NewTabPage = 19,
    ReadingListToast = 20,
    NewTabFooter = 21,
    NewTabPageCustomizationPromo = 22,
    NewTabPageAutomaticCustomizeChrome = 23,
    ReadAnythingOmniboxChip = 24,
    ReadAnythingTogglePresentationButton = 25,
    ReadAnythingKeyboardShortcut = 26,
    GlicOpened = 28,
    ContextualTasks = 29,
    ReadAnythingListenToThisPageContextMenu = 30,
    ReadAnythingUnknown = 31,
    Unknown = 32,
    PdfTranslation = 33,
    ActorTask = 34,
}

impl SidePanelOpenTrigger {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::ToolbarButton;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ActorTask;
}

/// `SidePanelContentState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SidePanelContentState {
    /// Content is ready to show and will influence side panel visibility.
    ReadyToShow = 0,
    /// Side panel content should be hidden, either immediately if other content
    /// is causing the side panel to remain open or after the side panel has
    /// been closed.
    ReadyToHide = 1,
    /// Content is ready to show, will influence side panel visibility, and show
    /// immediately without any animations.
    ShowImmediately = 2,
    /// Side panel content should be hidden immediately with no animations.
    HideImmediately = 3,
}

/// `SidePanelEntryHideReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SidePanelEntryHideReason {
    /// Side panel entry was hidden because the side panel was closed.
    SidePanelClosed = 0,
    /// Side panel entry was hidden because another entry was loaded into the
    /// side panel.
    Replaced = 1,
    /// Side panel entry was hidden because it is tab-scoped and the user
    /// switched tabs.
    Backgrounded = 2,
}

/// `SidePanelType`: the UI component that the panel height is aligned with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SidePanelType {
    /// Panel aligned with the primary web contents.
    Content,
    /// Panel aligned with the toolbar.
    Toolbar,
}

impl SidePanelType {
    /// `kMinValue`.
    pub const MIN_VALUE: Self = Self::Content;
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Toolbar;
}

/// `SidePanelTypes`: `base::EnumSet<SidePanelType>`.
pub type SidePanelTypes = BTreeSet<SidePanelType>;

/// `SidePanelState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SidePanelState {
    Closed = 0,
    Opening = 1,
    Shown = 2,
    Closing = 3,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_trigger_values_are_persisted() {
        assert_eq!(SidePanelOpenTrigger::ToolbarButton as i32, 0);
        assert_eq!(SidePanelOpenTrigger::SideSearchPageAction as i32, 2);
        assert_eq!(
            SidePanelOpenTrigger::ReadAnythingNavigationThrottle as i32,
            16
        );
        assert_eq!(SidePanelOpenTrigger::GlicOpened as i32, 28);
        assert_eq!(SidePanelOpenTrigger::ActorTask as i32, 34);
        assert_eq!(
            SidePanelOpenTrigger::MIN_VALUE,
            SidePanelOpenTrigger::ToolbarButton
        );
        assert_eq!(
            SidePanelOpenTrigger::MAX_VALUE,
            SidePanelOpenTrigger::ActorTask
        );
    }

    #[test]
    fn content_state_and_hide_reason_values() {
        assert_eq!(SidePanelContentState::ReadyToShow as i32, 0);
        assert_eq!(SidePanelContentState::HideImmediately as i32, 3);
        assert_eq!(SidePanelEntryHideReason::SidePanelClosed as i32, 0);
        assert_eq!(SidePanelEntryHideReason::Backgrounded as i32, 2);
    }

    #[test]
    fn panel_types_form_an_ordered_set() {
        assert_eq!(SidePanelType::MIN_VALUE, SidePanelType::Content);
        assert_eq!(SidePanelType::MAX_VALUE, SidePanelType::Toolbar);
        let mut types: SidePanelTypes = SidePanelTypes::new();
        types.insert(SidePanelType::Toolbar);
        types.insert(SidePanelType::Content);
        assert_eq!(
            types.into_iter().collect::<Vec<_>>(),
            vec![SidePanelType::Content, SidePanelType::Toolbar]
        );
    }

    #[test]
    fn state_values() {
        assert_eq!(SidePanelState::Closed as i32, 0);
        assert_eq!(SidePanelState::Closing as i32, 3);
    }
}
