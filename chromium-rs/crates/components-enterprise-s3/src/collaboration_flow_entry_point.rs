// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/collaboration/public/collaboration_flow_entry_point.{h,cc}`.

use ui_base_s1::page_transition_types::{page_transition_strip_qualifier, PageTransition};

/// `CollaborationServiceJoinEntryPoint`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationServiceJoinEntryPoint {
    Unknown = 0,
    LinkClick = 1,
    UserTyped = 2,
    ExternalApp = 3,
    ForwardBackButton = 4,
    Redirect = 5,
}

/// `CollaborationServiceShareOrManageEntryPoint`. The values are persisted. The
/// obsolete desktop entries (19, 20, 21) are not in the enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationServiceShareOrManageEntryPoint {
    Unknown = 0,
    DialogToolbarButton = 10,
    RecentActivity = 3,
    Notification = 6,
    TabGroupItemMenuShare = 8,
    // Android specific entry points.
    AndroidTabGridDialogShare = 1,
    AndroidTabGridDialogManage = 2,
    AndroidTabGroupContextMenuShare = 4,
    AndroidTabGroupContextMenuManage = 5,
    AndroidMessage = 7,
    AndroidShareSheetExtra = 9,
    // iOS specific entry points.
    IosTabGroupIndicatorShare = 11,
    IosTabGroupIndicatorManage = 12,
    IosTabGridShare = 13,
    IosTabGridManage = 14,
    IosTabStripShare = 15,
    IosTabStripManage = 16,
    IosTabGroupViewShare = 17,
    IosTabGroupViewManage = 18,
    IosMessage = 22,
}

/// `CollaborationServiceLeaveOrDeleteEntryPoint`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollaborationServiceLeaveOrDeleteEntryPoint {
    Unknown = 0,
    // Android specific entry points.
    AndroidTabGridDialogLeave = 1,
    AndroidTabGridDialogDelete = 2,
    AndroidTabGroupContextMenuLeave = 3,
    AndroidTabGroupContextMenuDelete = 4,
    AndroidTabGroupItemMenuLeave = 5,
    AndroidTabGroupItemMenuDelete = 6,
    AndroidTabGroupRow = 7,
}

/// `GetEntryPointFromPageTransition()`: the join entry point of a navigation.
pub fn get_entry_point_from_page_transition(
    transition_type: PageTransition,
) -> CollaborationServiceJoinEntryPoint {
    let core = page_transition_strip_qualifier(transition_type);
    if core == PageTransition::LINK {
        CollaborationServiceJoinEntryPoint::LinkClick
    } else if core == PageTransition::TYPED || core == PageTransition::FROM_ADDRESS_BAR {
        CollaborationServiceJoinEntryPoint::UserTyped
    } else if core == PageTransition::FROM_API {
        CollaborationServiceJoinEntryPoint::ExternalApp
    } else if core == PageTransition::FORWARD_BACK {
        CollaborationServiceJoinEntryPoint::ForwardBackButton
    } else if core == PageTransition::CHAIN_START
        || core == PageTransition::CHAIN_END
        || core == PageTransition::CLIENT_REDIRECT
        || core == PageTransition::SERVER_REDIRECT
        || core == PageTransition::IS_REDIRECT_MASK
    {
        CollaborationServiceJoinEntryPoint::Redirect
    } else {
        CollaborationServiceJoinEntryPoint::Unknown
    }
}
