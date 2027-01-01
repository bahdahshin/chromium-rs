// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/tabs/tabs_constants.h`, for Linux and ChromeOS.
//! The Android messages are left out.

// 36 entries generated from the C++ header by a script.
pub const ACTIVE_KEY: &str = "active";
pub const FAVICON_URL_KEY: &str = "favIconUrl";
pub const IS_WINDOW_CLOSING_KEY: &str = "isWindowClosing";
pub const SELECTED_KEY: &str = "selected";
pub const STATUS_KEY: &str = "status";
pub const TITLE_KEY: &str = "title";
pub const URL_KEY: &str = "url";
pub const PENDING_URL_KEY: &str = "pendingUrl";
pub const WINDOW_ID_KEY: &str = "windowId";
pub const PINNED_KEY: &str = "pinned";
pub const GROUP_ID_KEY: &str = "groupId";
pub const CANNOT_ZOOM_DISABLED_TAB_ERROR: &str = "Cannot zoom a tab in disabled mode.";
pub const CANNOT_SET_ZOOM_THIS_TAB_ERROR: &str = "Cannot set zoom or zoom settings on this tab.";
pub const CANNOT_GET_ZOOM_THIS_TAB_ERROR: &str = "Cannot get zoom or zoom settings on this tab.";
pub const NO_LAST_FOCUSED_WINDOW_ERROR: &str = "No last-focused window";
pub const NO_TAB_IN_BROWSER_WINDOW_ERROR: &str = "There is no tab in browser window.";
pub const INVALID_TAB_INDEX_BREAKS_GROUP_CONTIGUITY: &str = "Tab operation is invalid as the specified input would disrupt group continuity in the tab strip.";
pub const PER_ORIGIN_ONLY_IN_AUTOMATIC_ERROR: &str =
    "Can only set scope to \"per-origin\" in \"automatic\" mode.";
pub const NOT_FOUND_NEXT_PAGE_ERROR: &str = "Cannot find a next page in history.";
pub const CANNOT_DISCARD_TAB: &str = "Cannot discard tab with id: *.";
pub const CANNOT_DUPLICATE_TAB: &str = "Cannot duplicate tab with id: *.";
pub const NO_SELECTED_TAB_ERROR: &str = "No selected tab";
pub const INCOGNITO_MODE_IS_DISABLED: &str = "Incognito mode is disabled.";
pub const INCOGNITO_MODE_IS_FORCED: &str = "Incognito mode is forced. Cannot open normal windows.";
pub const URLS_NOT_ALLOWED_IN_INCOGNITO_ERROR: &str =
    "Cannot open URL \"*\" in an incognito window.";
pub const INVALID_WINDOW_STATE_ERROR: &str = "Invalid value for state";
pub const INVALID_WINDOW_BOUNDS_ERROR: &str =
    "Invalid value for bounds. Bounds must be at least 50% within visible screen space.";
pub const SCREENSHOTS_DISABLED: &str = "Taking screenshots has been disabled";
pub const SCREENSHOTS_DISABLED_BY_DLP: &str =
    "Administrator policy disables screen capture when confidential content is visible";
pub const GROUP_PARAMS_ERROR: &str = "Cannot specify 'createProperties' along with a 'groupId'.";
pub const NOT_ALLOWED_FOR_DEV_TOOLS_ERROR: &str = "Operation not allowed for DevTools windows";
pub const NOT_ALLOWED_FOR_PICTURE_IN_PICTURE_ERROR: &str =
    "Operation not allowed for picture-in-picture windows";
pub const CANNOT_UNHIGHLIGHT_PICTURE_IN_PICTURE_TAB_ERROR: &str =
    "Cannot unhighlight the tab in a picture-in-picture window";
pub const SPLIT_WITH_TAB_ALREADY_IN_SPLIT_VIEW_ERROR: &str = "Tab ID * is already in a split view.";
pub const SPLIT_WITH_TAB_INDEX_NOT_ADJACENT_ERROR: &str =
    "Cannot create split view with non-adjacent tabs.";
pub const SPLIT_WITH_DUPLICATE_TABS_ERROR: &str =
    "Cannot create a split view with duplicate tab IDs.";
pub const SPLIT_WITH_TABS_MATCHING_STATE_ERROR: &str =
    "Cannot create split view with tabs of mismatching '*' states.";
pub const SPLIT_VIEW_CREATION_FAILED_ERROR: &str = "Failed to create split view.";
