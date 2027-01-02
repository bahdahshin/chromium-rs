// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tab_list/tab_removed_reason.{h,cc}`.

/// What happens with a tab after it is removed. Used to specify what will
/// happen with the tab after it is removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabRemovedReason {
    /// The tab will be deleted.
    Deleted,
    /// The tab got detached from a tab strip and inserted into another tab strip.
    InsertedIntoOtherTabStrip,
    /// The WebContents are inserted into the side panel.
    InsertedIntoSidePanel,
    /// The tab will be deleted and the side panel will be expanded.
    DeletedAndExpandSidePanel,
}

/// `TabRemoveReasonUtils`.
pub struct TabRemoveReasonUtils;

impl TabRemoveReasonUtils {
    pub fn will_delete_tab(removed_reason: TabRemovedReason) -> bool {
        match removed_reason {
            TabRemovedReason::Deleted
            | TabRemovedReason::DeletedAndExpandSidePanel
            | TabRemovedReason::InsertedIntoSidePanel => true,
            TabRemovedReason::InsertedIntoOtherTabStrip => false,
        }
    }

    pub fn will_delete_web_contents(removed_reason: TabRemovedReason) -> bool {
        match removed_reason {
            TabRemovedReason::Deleted | TabRemovedReason::DeletedAndExpandSidePanel => true,
            TabRemovedReason::InsertedIntoSidePanel
            | TabRemovedReason::InsertedIntoOtherTabStrip => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn will_delete_tab() {
        assert!(TabRemoveReasonUtils::will_delete_tab(
            TabRemovedReason::Deleted
        ));
        assert!(TabRemoveReasonUtils::will_delete_tab(
            TabRemovedReason::DeletedAndExpandSidePanel
        ));
        assert!(TabRemoveReasonUtils::will_delete_tab(
            TabRemovedReason::InsertedIntoSidePanel
        ));
        assert!(!TabRemoveReasonUtils::will_delete_tab(
            TabRemovedReason::InsertedIntoOtherTabStrip
        ));
    }

    #[test]
    fn will_delete_web_contents() {
        assert!(TabRemoveReasonUtils::will_delete_web_contents(
            TabRemovedReason::Deleted
        ));
        assert!(TabRemoveReasonUtils::will_delete_web_contents(
            TabRemovedReason::DeletedAndExpandSidePanel
        ));
        assert!(!TabRemoveReasonUtils::will_delete_web_contents(
            TabRemovedReason::InsertedIntoSidePanel
        ));
        assert!(!TabRemoveReasonUtils::will_delete_web_contents(
            TabRemovedReason::InsertedIntoOtherTabStrip
        ));
    }
}
