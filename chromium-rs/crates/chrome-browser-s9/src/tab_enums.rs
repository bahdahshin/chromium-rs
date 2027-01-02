// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Enums of `chrome/browser/ui/tabs/tab_enums.h`: why a tab was muted, how a tab
//! was closed or added, and the states of tab groups, agents and freezing votes.
//! The discriminants are the C++ values.

/// `TabMutedReason`: why the mute state of a tab last changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TabMutedReason {
    /// The tab has never been muted or unmuted.
    None,
    /// Mute state changed via extension API.
    Extension,
    /// Mute toggled via tab-strip audio icon.
    AudioIndicator,
    /// The sound content setting was set to BLOCK.
    ContentSetting,
    /// Mute toggled on chrome:// URL.
    ContentSettingChrome,
    /// Mute state changed via AppleScript.
    AppleScript,
}

/// `CloseTabSource`: the kind of event that closed a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CloseTabSource {
    /// Tab was closed by a mouse event on the tab or its close button.
    FromMouse,
    /// Tab was closed by a touch event on the tab or its close button.
    FromTouch,
    /// Tab is closed by some means other than direct tab interaction.
    FromNonUiEvent,
}

/// `TabCloseTypes`: flags for closing a tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TabCloseTypes(pub u32);

impl TabCloseTypes {
    pub const CLOSE_NONE: Self = Self(0);
    /// The tab was closed by the user. If set,
    /// `WebContents::SetClosedByUserGesture(true)` is invoked.
    pub const CLOSE_USER_GESTURE: Self = Self(1 << 0);
    /// The history is recorded so that the tab can be reopened later.
    pub const CLOSE_CREATE_HISTORICAL_TAB: Self = Self(1 << 1);
    /// The side panel is expanded when the tab is closed.
    pub const CLOSE_EXPAND_SIDE_PANEL: Self = Self(1 << 2);
}

impl std::ops::BitOr for TabCloseTypes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// `AddTabTypes`: flags for inserting a tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AddTabTypes(pub u32);

impl AddTabTypes {
    /// Nothing special should happen to the newly inserted tab.
    pub const ADD_NONE: Self = Self(0);
    /// The tab should be active.
    pub const ADD_ACTIVE: Self = Self(1 << 0);
    /// The tab should be pinned.
    pub const ADD_PINNED: Self = Self(1 << 1);
    /// The index supplied is used. Otherwise the insertion index is left to the
    /// order controller, and the final index may differ.
    pub const ADD_FORCE_INDEX: Self = Self(1 << 2);
    /// The newly inserted tab's opener is set to the active tab.
    pub const ADD_INHERIT_OPENER: Self = Self(1 << 3);
}

impl std::ops::BitOr for AddTabTypes {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// `NewTabTypes`: the user action that opened a new tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NewTabTypes {
    /// New tab was opened using the new tab button on the tab strip.
    NewTabButton = 0,
    /// New tab was opened using the menu command, through the keyboard shortcut
    /// or the menu. Applies to both app menu and the File menu.
    NewTabCommand = 1,
    /// New tab was opened through the context menu on the tab strip.
    NewTabContextMenu = 2,
    /// New tab was opened through the new tab button in the toolbar for the
    /// WebUI touch-optimized tab strip.
    NewTabButtonInToolbarForTouch = 3,
    /// New tab was opened through the new tab button inside of the WebUI tab
    /// strip.
    NewTabButtonInWebuiTabStrip = 4,
    /// Value for opening tabs without specifying a user action.
    NoUserAction = 5,
}

impl NewTabTypes {
    /// `kNewTabEnumCount`: the number of entries, used for UMA histograms.
    pub const NEW_TAB_ENUM_COUNT: u32 = 6;
}

/// `TabActivationTypes`: the user action that activated a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TabActivationTypes {
    /// Switch to a tab.
    Tab = 0,
    /// Open the context menu of a tab.
    ContextMenu = 1,
}

impl TabActivationTypes {
    /// `kMaxValue`, which is `kContextMenu`.
    pub const MAX_VALUE: Self = Self::ContextMenu;
}

/// `VerticalTabStripCollapseState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VerticalTabStripCollapseState {
    Expanded = 0,
    Collapsed = 1,
}

impl VerticalTabStripCollapseState {
    /// `kMaxValue`, which is `kCollapsed`.
    pub const MAX_VALUE: Self = Self::Collapsed;
}

/// `TabGroupFocusEntryPoint`: where the user started focusing a tab group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TabGroupFocusEntryPoint {
    EditorBubble = 0,
    TabContextMenu = 1,
    // 2 is deprecated: it was split into single and multi tab.
    BookmarksBarContextMenu = 3,
    AppMenu = 4,
    OrganizerPanel = 5,
    TabContextMenuSingleTab = 6,
    TabContextMenuMultiTab = 7,
}

impl TabGroupFocusEntryPoint {
    /// `kMaxValue`, which is `kTabContextMenuMultiTab`.
    pub const MAX_VALUE: Self = Self::TabContextMenuMultiTab;
}

/// `TabGroupFocusExitReason`: why the user stopped focusing a tab group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TabGroupFocusExitReason {
    EditorBubble = 0,
    // 1 is deprecated: it was replaced by HeaderUnfocusButton.
    GroupClosed = 2,
    GroupUngrouped = 3,
    LastTabClosed = 4,
    UnpinActiveTab = 5,
    GroupHeaderDraggedIn = 6,
    ActiveTabGroupOperation = 7,
    // 8 is deprecated and unused.
    TabContextMenu = 9,
    GroupCreated = 10,
    BookmarksBarContextMenu = 11,
    AppMenu = 12,
    OrganizerPanel = 13,
    HeaderUnfocusButton = 14,
    TabOutsideGroupActivated = 15,
    GroupDetached = 16,
    LastTabRemovedFromGroup = 17,
}

impl TabGroupFocusExitReason {
    /// `kMaxValue`, which is `kLastTabRemovedFromGroup`.
    pub const MAX_VALUE: Self = Self::LastTabRemovedFromGroup;
}

/// `FreezingVoteReason`: why a tab votes to be frozen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FreezingVoteReason {
    /// For the tabs inside a collapsed tab group.
    CollapsedGroup,
    /// For the unpinned tabs outside a focused tab group.
    FocusedGroup,
}

/// Enums of the C++ `tabs` namespace.
pub mod tabs {
    /// `tabs::AgentActivityState`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum AgentActivityState {
        None = 0,
        Viewing = 1,
        Working = 2,
        Paused = 3,
    }

    /// `tabs::AgentIndicatorState`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum AgentIndicatorState {
        None = 0,
        Working = 1,
        NeedsAttention = 2,
        Done = 3,
    }

    /// `tabs::AgentTabIndicatorStyle`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum AgentTabIndicatorStyle {
        RightOfTab = 0,
        LeftOfFavicon = 1,
        AroundFavicon = 2,
        AroundTab = 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_and_add_flags_combine_as_bits() {
        assert_eq!(TabCloseTypes::CLOSE_NONE.0, 0);
        assert_eq!(
            (TabCloseTypes::CLOSE_USER_GESTURE | TabCloseTypes::CLOSE_EXPAND_SIDE_PANEL).0,
            5
        );
        assert_eq!(TabCloseTypes::CLOSE_CREATE_HISTORICAL_TAB.0, 1 << 1);
        assert_eq!(AddTabTypes::ADD_NONE.0, 0);
        assert_eq!(
            (AddTabTypes::ADD_ACTIVE | AddTabTypes::ADD_PINNED | AddTabTypes::ADD_INHERIT_OPENER).0,
            11
        );
        assert_eq!(AddTabTypes::ADD_FORCE_INDEX.0, 4);
    }

    #[test]
    fn enum_values_match_the_cpp() {
        assert_eq!(NewTabTypes::NoUserAction as u32, 5);
        assert_eq!(NewTabTypes::NEW_TAB_ENUM_COUNT, 6);
        assert_eq!(TabActivationTypes::MAX_VALUE as i32, 1);
        assert_eq!(VerticalTabStripCollapseState::MAX_VALUE as i32, 1);
        assert_eq!(TabGroupFocusEntryPoint::MAX_VALUE as i32, 7);
        assert_eq!(TabGroupFocusEntryPoint::BookmarksBarContextMenu as i32, 3);
        assert_eq!(TabGroupFocusExitReason::GroupClosed as i32, 2);
        assert_eq!(TabGroupFocusExitReason::TabContextMenu as i32, 9);
        assert_eq!(TabGroupFocusExitReason::MAX_VALUE as i32, 17);
        assert_eq!(FreezingVoteReason::FocusedGroup as i32, 1);
        assert_eq!(TabMutedReason::AppleScript as i32, 5);
        assert_eq!(CloseTabSource::FromNonUiEvent as i32, 2);
        assert_eq!(tabs::AgentActivityState::Paused as i32, 3);
        assert_eq!(tabs::AgentIndicatorState::Done as i32, 3);
        assert_eq!(tabs::AgentTabIndicatorStyle::AroundTab as i32, 3);
    }
}
