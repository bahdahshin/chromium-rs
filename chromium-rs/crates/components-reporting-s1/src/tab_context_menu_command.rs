// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/tabs/public/tab_context_menu_command.h`.

/// `tabs::TabContextMenuCommand`: the commands of the tab context menu. The
/// values are the C++ values, which count from zero in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TabContextMenuCommand {
    CommandNewTabToRight = 0,
    CommandReload = 1,
    CommandDuplicate = 2,
    CommandCloseTab = 3,
    CommandCloseOtherTabs = 4,
    CommandCloseTabsToRight = 5,
    CommandTogglePinned = 6,
    CommandToggleGrouped = 7,
    CommandToggleSiteMuted = 8,
    CommandSendTabToSelf = 9,
    CommandAddToReadLater = 10,
    CommandAddToNewGroup = 11,
    CommandAddToExistingGroup = 12,
    CommandAddToNewGroupFromMenuItem = 13,
    CommandAddToSplit = 14,
    CommandSwapWithActiveSplit = 15,
    CommandArrangeSplit = 16,
    CommandRemoveFromGroup = 17,
    CommandMoveToExistingWindow = 18,
    CommandMoveTabsToNewWindow = 19,
    CommandCopyURL = 20,
    CommandGoBack = 21,
    CommandCloseAllTabs = 22,
    CommandToggleVertical = 23,
    CommandGlicShare = 24,
    CommandGlicCreateNewChat = 25,
    CommandGlicSwitchToRecentConversation = 26,
    CommandGlicUnshare = 27,
    CommandAiModeShare = 28,
    CommandAiModeCreateNewThread = 29,
    CommandAiModeUnshare = 30,
    CommandToggleFocusGroup = 31,
    CommandCopyLinks = 32,
}

impl TabContextMenuCommand {
    /// Every command, in the order of the C++ enum.
    pub const ALL: [TabContextMenuCommand; 33] = [
        TabContextMenuCommand::CommandNewTabToRight,
        TabContextMenuCommand::CommandReload,
        TabContextMenuCommand::CommandDuplicate,
        TabContextMenuCommand::CommandCloseTab,
        TabContextMenuCommand::CommandCloseOtherTabs,
        TabContextMenuCommand::CommandCloseTabsToRight,
        TabContextMenuCommand::CommandTogglePinned,
        TabContextMenuCommand::CommandToggleGrouped,
        TabContextMenuCommand::CommandToggleSiteMuted,
        TabContextMenuCommand::CommandSendTabToSelf,
        TabContextMenuCommand::CommandAddToReadLater,
        TabContextMenuCommand::CommandAddToNewGroup,
        TabContextMenuCommand::CommandAddToExistingGroup,
        TabContextMenuCommand::CommandAddToNewGroupFromMenuItem,
        TabContextMenuCommand::CommandAddToSplit,
        TabContextMenuCommand::CommandSwapWithActiveSplit,
        TabContextMenuCommand::CommandArrangeSplit,
        TabContextMenuCommand::CommandRemoveFromGroup,
        TabContextMenuCommand::CommandMoveToExistingWindow,
        TabContextMenuCommand::CommandMoveTabsToNewWindow,
        TabContextMenuCommand::CommandCopyURL,
        TabContextMenuCommand::CommandGoBack,
        TabContextMenuCommand::CommandCloseAllTabs,
        TabContextMenuCommand::CommandToggleVertical,
        TabContextMenuCommand::CommandGlicShare,
        TabContextMenuCommand::CommandGlicCreateNewChat,
        TabContextMenuCommand::CommandGlicSwitchToRecentConversation,
        TabContextMenuCommand::CommandGlicUnshare,
        TabContextMenuCommand::CommandAiModeShare,
        TabContextMenuCommand::CommandAiModeCreateNewThread,
        TabContextMenuCommand::CommandAiModeUnshare,
        TabContextMenuCommand::CommandToggleFocusGroup,
        TabContextMenuCommand::CommandCopyLinks,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_order_of_the_enum() {
        assert_eq!(TabContextMenuCommand::ALL.len(), 33);
        for (index, command) in TabContextMenuCommand::ALL.iter().enumerate() {
            assert_eq!(*command as i32, index as i32);
        }
        assert_eq!(TabContextMenuCommand::CommandNewTabToRight as i32, 0);
        assert_eq!(TabContextMenuCommand::CommandCopyLinks as i32, 32);
    }
}
