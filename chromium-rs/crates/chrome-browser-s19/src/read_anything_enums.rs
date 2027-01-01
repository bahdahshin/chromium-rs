// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/read_anything/read_anything_enums.h`.
//!
//! `ReadAnythingOpenTrigger` is the enum of `chrome/common/read_anything/
//! read_anything.mojom`. The generated bindings are not in `chromium-mojom`,
//! so the enum is declared here with the values of the `.mojom` file.

use chrome_browser_s8::ui::side_panel::side_panel_enums::SidePanelOpenTrigger;

/// `read_anything::mojom::ReadAnythingOpenTrigger`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ReadAnythingOpenTrigger {
    AppMenu = 0,
    ReadAnythingContextMenu = 1,
    ReadAnythingNavigationThrottle = 2,
    PinnedSidePanelEntryToolbarButton = 3,
    OmniboxChip = 4,
    TabSwitch = 5,
    ReadAnythingTogglePresentationButton = 6,
    KeyboardShortcut = 7,
    ListenToThisPageContextMenu = 8,
    Unknown = 9,
    PdfTranslation = 10,
}

/// `ReadAnythingCloseReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ReadAnythingCloseReason {
    ClosedByUser = 0,
    TabSwitched = 1,
    PageChanged = 2,
    ToggledPresentation = 3,
    RendererCrashed = 4,
    ControllerDestroyed = 5,
    /// When Single Page Application "soft navigation" page change is detected.
    PageChangedSoftNavigation = 6,
    /// When PDF translation closes Reading Mode that it opened.
    ClosedByPdfTranslation = 7,
}

impl ReadAnythingCloseReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ClosedByPdfTranslation;
}

/// `ReadAnythingOmniboxChipDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum ReadAnythingOmniboxChipDecision {
    ShowArticle = 0,
    ShowPdf = 1,
    HideAppWindow = 2,
    HideNonHttp = 3,
    HideDenyList = 4,
    HideOptimizationGuide = 5,
    HideReadability = 6,
    HideShortPdf = 7,
    HideLowAlphabeticPdf = 8,
    HideOptimizationGuideUnknown = 9,
}

impl ReadAnythingOmniboxChipDecision {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::HideOptimizationGuideUnknown;
}

/// `read_anything::ReadAnythingToSidePanelOpenTrigger`.
pub fn read_anything_to_side_panel_open_trigger(
    trigger: ReadAnythingOpenTrigger,
) -> SidePanelOpenTrigger {
    use ReadAnythingOpenTrigger as R;
    match trigger {
        R::AppMenu => SidePanelOpenTrigger::AppMenu,
        R::ReadAnythingContextMenu => SidePanelOpenTrigger::ReadAnythingContextMenu,
        R::ReadAnythingNavigationThrottle => SidePanelOpenTrigger::ReadAnythingNavigationThrottle,
        R::PinnedSidePanelEntryToolbarButton => SidePanelOpenTrigger::PinnedEntryToolbarButton,
        R::OmniboxChip => SidePanelOpenTrigger::ReadAnythingOmniboxChip,
        R::TabSwitch => SidePanelOpenTrigger::TabChanged,
        R::ReadAnythingTogglePresentationButton => {
            SidePanelOpenTrigger::ReadAnythingTogglePresentationButton
        }
        R::KeyboardShortcut => SidePanelOpenTrigger::ReadAnythingKeyboardShortcut,
        R::ListenToThisPageContextMenu => {
            SidePanelOpenTrigger::ReadAnythingListenToThisPageContextMenu
        }
        R::Unknown => SidePanelOpenTrigger::ReadAnythingUnknown,
        R::PdfTranslation => SidePanelOpenTrigger::PdfTranslation,
    }
}

/// `read_anything::SidePanelToReadAnythingOpenTrigger`.
pub fn side_panel_to_read_anything_open_trigger(
    trigger: SidePanelOpenTrigger,
) -> ReadAnythingOpenTrigger {
    use SidePanelOpenTrigger as S;
    match trigger {
        S::AppMenu => ReadAnythingOpenTrigger::AppMenu,
        S::ReadAnythingContextMenu => ReadAnythingOpenTrigger::ReadAnythingContextMenu,
        S::ReadAnythingNavigationThrottle => {
            ReadAnythingOpenTrigger::ReadAnythingNavigationThrottle
        }
        S::ToolbarButton | S::PinnedEntryToolbarButton | S::OverflowMenu => {
            ReadAnythingOpenTrigger::PinnedSidePanelEntryToolbarButton
        }
        S::ReadAnythingOmniboxChip => ReadAnythingOpenTrigger::OmniboxChip,
        S::TabChanged => ReadAnythingOpenTrigger::TabSwitch,
        S::ReadAnythingTogglePresentationButton => {
            ReadAnythingOpenTrigger::ReadAnythingTogglePresentationButton
        }
        S::ReadAnythingKeyboardShortcut => ReadAnythingOpenTrigger::KeyboardShortcut,
        S::ReadAnythingListenToThisPageContextMenu => {
            ReadAnythingOpenTrigger::ListenToThisPageContextMenu
        }
        S::PdfTranslation => ReadAnythingOpenTrigger::PdfTranslation,
        S::ReadAnythingUnknown
        | S::SideSearchPageAction
        | S::NotesInPageContextMenu
        | S::ComboboxSelected
        | S::SidePanelEntryDeregistered
        | S::IphSideSearchAutoTrigger
        | S::ContextMenuSearchOption
        | S::ExtensionEntryRegistered
        | S::BookmarkBar
        | S::OpenedInNewTabFromSidePanel
        | S::Extension
        | S::NewTabPage
        | S::ReadingListToast
        | S::NewTabFooter
        | S::NewTabPageCustomizationPromo
        | S::NewTabPageAutomaticCustomizeChrome
        | S::GlicOpened
        | S::ContextualTasks
        | S::ActorTask
        | S::Unknown => ReadAnythingOpenTrigger::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_round_trip_for_mapped_values() {
        assert_eq!(
            side_panel_to_read_anything_open_trigger(read_anything_to_side_panel_open_trigger(
                ReadAnythingOpenTrigger::TabSwitch
            )),
            ReadAnythingOpenTrigger::TabSwitch
        );
        assert_eq!(
            side_panel_to_read_anything_open_trigger(SidePanelOpenTrigger::ToolbarButton),
            ReadAnythingOpenTrigger::PinnedSidePanelEntryToolbarButton
        );
        assert_eq!(
            side_panel_to_read_anything_open_trigger(SidePanelOpenTrigger::ActorTask),
            ReadAnythingOpenTrigger::Unknown
        );
    }

    #[test]
    fn max_values() {
        assert_eq!(ReadAnythingCloseReason::MAX_VALUE as i32, 7);
        assert_eq!(ReadAnythingOmniboxChipDecision::MAX_VALUE as i32, 9);
    }
}
