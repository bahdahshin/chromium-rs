// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_form_factor.h`.

/// `bookmarks::BookmarkFormFactor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkFormFactor {
    Desktop,
    Mobile,
}
