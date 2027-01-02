// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/context_hub/tab_group_store/tab_group_entry.h`.
//! The header has no crate of its own, and it is a plain data type, so it is
//! ported here for `tab_group_store`.

use chromium_base::time::{Time, TimeDelta};
use url_s2::gurl::GURL;

/// `context_hub::TabData`: a tab of a group, resolved for UI presentation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabData {
    pub id: i64,
    pub title: String,
    pub url: GURL,
    pub last_active_time: Time,
    pub last_foreground_duration: TimeDelta,
}

/// `context_hub::TabGroupEntry`: unconfirmed (Auto Group Suggestions) or
/// confirmed (user approved suggestions or native Chrome tab groups) tab group
/// data within Context Hub.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabGroupEntry {
    /// Key identifying the tab group, formatted as a UUID string.
    pub id: String,
    /// Descriptive label for tabs in the group.
    pub label: String,
    /// IDs of tabs belonging to this group.
    pub tab_ids: Vec<i64>,
    /// Fully resolved tab objects for UI presentation.
    pub tabs: Vec<TabData>,
    /// Timestamp when a tab within this group was activated or when it was
    /// created or modified.
    pub last_accessed_timestamp: Time,
    /// Timestamp when the group was initially created.
    pub created_timestamp: Time,
}
