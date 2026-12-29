// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/common/bookmark_bar_visibility_state.h`.

/// `bookmarks::BookmarkBarVisibilityState`. The numbers are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BookmarkBarVisibilityState {
    AlwaysShow = 0,
    OnlyShowOnNtp = 1,
    AlwaysHide = 2,
}

impl BookmarkBarVisibilityState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AlwaysHide;
}
