// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/side_panel/side_panel_enums_utils.h`: the
//! `ToString` overloads of the side panel enums, as `to_string_name`.
//!
//! The Android-only values are left out, as they are not in
//! `chrome_browser_s8::ui::side_panel::side_panel_enums`.

use chrome_browser_s8::ui::side_panel::side_panel_enums::{
    SidePanelContentState, SidePanelEntryHideReason, SidePanelOpenTrigger, SidePanelState,
    SidePanelType,
};

/// The `ToString` overloads of C++, one method for each enum.
pub trait ToStringName {
    /// `ToString(value)`: the name of the value, as used in logs.
    fn to_string_name(&self) -> String;
}

impl ToStringName for SidePanelOpenTrigger {
    fn to_string_name(&self) -> String {
        use SidePanelOpenTrigger as T;
        let name = match self {
            T::ToolbarButton => "ToolbarButton",
            T::SideSearchPageAction => "SideSearchPageAction",
            T::NotesInPageContextMenu => "NotesInPageContextMenu",
            T::ComboboxSelected => "ComboboxSelected",
            T::TabChanged => "TabChanged",
            T::SidePanelEntryDeregistered => "SidePanelEntryDeregistered",
            T::IphSideSearchAutoTrigger => "IPHSideSearchAutoTrigger",
            T::ContextMenuSearchOption => "ContextMenuSearchOption",
            T::ReadAnythingContextMenu => "ReadAnythingContextMenu",
            T::ExtensionEntryRegistered => "ExtensionEntryRegistered",
            T::BookmarkBar => "BookmarkBar",
            T::PinnedEntryToolbarButton => "PinnedEntryToolbarButton",
            T::AppMenu => "AppMenu",
            T::OpenedInNewTabFromSidePanel => "OpenedInNewTabFromSidePanel",
            T::ReadAnythingNavigationThrottle => "ReadAnythingNavigationThrottle",
            T::OverflowMenu => "OverflowMenu",
            T::Extension => "Extension",
            T::NewTabPage => "NewTabPage",
            T::ReadingListToast => "ReadingListToast",
            T::NewTabFooter => "NewTabFooter",
            T::NewTabPageCustomizationPromo => "NewTabPageCustomizationPromo",
            T::NewTabPageAutomaticCustomizeChrome => "NewTabPageAutomaticCustomizeChrome",
            T::ReadAnythingOmniboxChip => "ReadAnythingOmniboxChip",
            T::ReadAnythingTogglePresentationButton => "ReadAnythingTogglePresentationButton",
            T::ReadAnythingKeyboardShortcut => "ReadAnythingKeyboardShortcut",
            T::GlicOpened => "GlicOpened",
            T::ContextualTasks => "ContextualTasks",
            T::ReadAnythingListenToThisPageContextMenu => "ReadAnythingListenToThisPageContextMenu",
            T::ReadAnythingUnknown => "ReadAnythingUnknown",
            T::PdfTranslation => "PdfTranslation",
            T::ActorTask => "ActorTask",
            T::Unknown => "Unknown",
        };
        name.to_owned()
    }
}

impl ToStringName for SidePanelContentState {
    fn to_string_name(&self) -> String {
        match self {
            Self::ReadyToShow => "ReadyToShow",
            Self::ReadyToHide => "ReadyToHide",
            Self::ShowImmediately => "ShowImmediately",
            Self::HideImmediately => "HideImmediately",
        }
        .to_owned()
    }
}

impl ToStringName for SidePanelEntryHideReason {
    fn to_string_name(&self) -> String {
        match self {
            Self::SidePanelClosed => "SidePanelClosed",
            Self::Replaced => "Replaced",
            Self::Backgrounded => "Backgrounded",
        }
        .to_owned()
    }
}

impl ToStringName for SidePanelType {
    fn to_string_name(&self) -> String {
        match self {
            Self::Content => "Content",
            Self::Toolbar => "Toolbar",
        }
        .to_owned()
    }
}

impl ToStringName for SidePanelState {
    fn to_string_name(&self) -> String {
        match self {
            Self::Closed => "Closed",
            Self::Opening => "Opening",
            Self::Shown => "Shown",
            Self::Closing => "Closing",
        }
        .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_trigger_names() {
        assert_eq!(
            SidePanelOpenTrigger::IphSideSearchAutoTrigger.to_string_name(),
            "IPHSideSearchAutoTrigger"
        );
        assert_eq!(SidePanelOpenTrigger::Unknown.to_string_name(), "Unknown");
    }

    #[test]
    fn other_names() {
        assert_eq!(
            SidePanelContentState::HideImmediately.to_string_name(),
            "HideImmediately"
        );
        assert_eq!(
            SidePanelEntryHideReason::Backgrounded.to_string_name(),
            "Backgrounded"
        );
        assert_eq!(SidePanelType::Toolbar.to_string_name(), "Toolbar");
        assert_eq!(SidePanelState::Closing.to_string_name(), "Closing");
    }
}
