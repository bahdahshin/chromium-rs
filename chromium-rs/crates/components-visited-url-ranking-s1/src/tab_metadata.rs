// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/visited_url_ranking/public/tab_metadata.h` and `.cc`.

use chromium_base::time::Time;
use chromium_base::token::Token;
use services_metrics_s1::ukm_source_id::{SourceId, INVALID_SOURCE_ID};

/// `visited_url_ranking::TabMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabMetadata {
    /// Whether the tab is the currently active one.
    pub is_currently_active: bool,
    /// Origin of the tab, whether it was opened by an user action.
    pub tab_origin: TabOrigin,
    /// Parent ID of the tab that opened the current tab.
    pub parent_tab_id: i32,
    /// The original creation time of the tab, tracked across sessions.
    pub tab_creation_time: Time,
    /// The group ID that the tab belongs to. `None` if it is not in a group.
    pub local_tab_group_id: Option<Token>,
    /// The UKM source ID of the current WebContents of the tab.
    pub ukm_source_id: SourceId,
    /// Android only: the int value TabLaunchType of the tab.
    pub tab_android_launch_type: i32,
    /// Android only: the package name of the app that created the tab.
    pub launch_package_name: Option<String>,
    /// Android only: index of the tab in the current tab model.
    pub tab_model_index: i32,
    /// Android only: whether this tab is at the last position in the tab model.
    pub is_last_tab_in_tab_model: bool,
}

/// `TabMetadata::TabOrigin`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TabOrigin {
    #[default]
    Invalid = 0,
    OpenedByUserAction = 1,
    OpenedWithoutUserAction = 2,
}

impl Default for TabMetadata {
    fn default() -> Self {
        Self {
            is_currently_active: false,
            tab_origin: TabOrigin::Invalid,
            parent_tab_id: -1,
            tab_creation_time: Time::default(),
            local_tab_group_id: None,
            ukm_source_id: INVALID_SOURCE_ID,
            tab_android_launch_type: -1,
            launch_package_name: None,
            tab_model_index: -1,
            is_last_tab_in_tab_model: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_cpp() {
        let metadata = TabMetadata::default();
        assert!(!metadata.is_currently_active);
        assert_eq!(metadata.tab_origin, TabOrigin::Invalid);
        assert_eq!(metadata.parent_tab_id, -1);
        assert_eq!(metadata.local_tab_group_id, None);
        assert_eq!(metadata.ukm_source_id, INVALID_SOURCE_ID);
        assert_eq!(metadata.tab_android_launch_type, -1);
        assert_eq!(metadata.launch_package_name, None);
        assert_eq!(metadata.tab_model_index, -1);
        assert!(!metadata.is_last_tab_in_tab_model);
    }

    #[test]
    fn origin_values_match_cpp() {
        assert_eq!(TabOrigin::Invalid as i32, 0);
        assert_eq!(TabOrigin::OpenedByUserAction as i32, 1);
        assert_eq!(TabOrigin::OpenedWithoutUserAction as i32, 2);
    }

    #[test]
    fn copy_is_independent() {
        let mut metadata = TabMetadata::default();
        let copy = metadata.clone();
        metadata.parent_tab_id = 7;
        assert_eq!(copy.parent_tab_id, -1);
    }
}
