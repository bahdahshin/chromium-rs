// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/bookmark_pref_names.h`.
//!
//! The Android-only names (`#if BUILDFLAG(IS_ANDROID)`) are not here, as
//! that condition does not hold on Linux or ChromeOS.

/// `bookmarks::prefs::kEditBookmarksEnabled`.
pub const K_EDIT_BOOKMARKS_ENABLED: &str = "bookmarks.editing_enabled";
/// `bookmarks::prefs::kManagedBookmarks`.
pub const K_MANAGED_BOOKMARKS: &str = "bookmarks.managed_bookmarks";
/// `bookmarks::prefs::kManagedBookmarksFolderName`.
pub const K_MANAGED_BOOKMARKS_FOLDER_NAME: &str = "bookmarks.managed_bookmarks_folder_name";
/// `bookmarks::prefs::kBookmarkStorageComputationLastUpdatePref`.
pub const K_BOOKMARK_STORAGE_COMPUTATION_LAST_UPDATE_PREF: &str =
    "bookmark.storage_computation_last_update";
/// `bookmarks::prefs::kShowAppsShortcutInBookmarkBar`.
pub const K_SHOW_APPS_SHORTCUT_IN_BOOKMARK_BAR: &str = "bookmark_bar.show_apps_shortcut";
/// `bookmarks::prefs::kShowTabGroupsInBookmarkBar`.
pub const K_SHOW_TAB_GROUPS_IN_BOOKMARK_BAR: &str = "bookmark_bar.show_tab_groups";
/// `bookmarks::prefs::kShowManagedBookmarksInBookmarkBar`.
pub const K_SHOW_MANAGED_BOOKMARKS_IN_BOOKMARK_BAR: &str = "bookmark_bar.show_managed_bookmarks";
/// `bookmarks::prefs::kShowBookmarkBar`.
pub const K_SHOW_BOOKMARK_BAR: &str = "bookmark_bar.show_on_all_tabs";
/// `bookmarks::prefs::kBookmarkBarVisibilityState`.
pub const K_BOOKMARK_BAR_VISIBILITY_STATE: &str = "bookmark_bar.visibility_state";
