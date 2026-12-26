// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_undo_provider.h`.

/// `bookmarks::BookmarkUndoProvider`: the interface for providing undo support.
pub trait BookmarkUndoProvider {
    /// The type of `BookmarkNode`, which is not in this crate.
    type Node: ?Sized;

    /// Restores the previously removed `node` at `parent` in the given `index`.
    fn restore_removed_node(&mut self, parent: &Self::Node, index: usize, node: Box<Self::Node>);
}
