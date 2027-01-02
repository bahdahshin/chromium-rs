// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/bookmarks/bookmark_merged_surface_service_observer.h`: the
//! observer of the merged bookmark surface, which reports the changes of the
//! bookmark nodes.
//!
//! `BookmarkParentFolder` is the type of the parent of a node. It has no crate
//! yet, so it is the associated type [`BookmarkMergedSurfaceServiceObserver::ParentFolder`].
//! The nodes are `components_bookmarks_s2::bookmark_node::BookmarkNode`.
//!
//! ## Differences from the C++
//! - `base::flat_set<const BookmarkNode*>` is a slice of references, in the
//!   order the caller gives.
//! - The observers are called through `&self`, as an `ObserverList` of `Rc`s
//!   calls them. An observer keeps its state in cells.

use components_bookmarks_s2::bookmark_node::BookmarkNode;

/// `BookmarkMergedSurfaceServiceObserver`.
pub trait BookmarkMergedSurfaceServiceObserver {
    /// `BookmarkParentFolder`: the parent of a node.
    type ParentFolder;

    /// Invoked when the service has finished loading.
    fn bookmark_merged_surface_service_loaded(&self);

    /// Invoked from the destructor of the `BookmarkMergedSurfaceService`.
    fn bookmark_merged_surface_service_being_deleted(&self) {}

    /// Invoked when a node has been added. If the added node has any
    /// descendants, `bookmark_node_added` is invoked for all of them.
    fn bookmark_node_added(&self, parent: &Self::ParentFolder, index: usize);

    /// Invoked when nodes have been removed from `parent`.
    fn bookmark_nodes_removed(&self, parent: &Self::ParentFolder, nodes: &[&BookmarkNode]);

    /// Invoked when a node has been moved.
    fn bookmark_node_moved(
        &self,
        old_parent: &Self::ParentFolder,
        old_index: usize,
        new_parent: &Self::ParentFolder,
        new_index: usize,
    );

    /// Invoked when the title or url of a node changes.
    fn bookmark_node_changed(&self, node: &BookmarkNode);

    /// Invoked when a favicon has been loaded or changed.
    fn bookmark_node_favicon_changed(&self, node: &BookmarkNode);

    /// Invoked when the children (just direct children, not descendants) of
    /// `folder` have been reordered in some way, such as sorted.
    fn bookmark_parent_folder_children_reordered(&self, folder: &Self::ParentFolder);

    /// Invoked when all non-permanent bookmark nodes that are editable by the
    /// user have been removed.
    fn bookmark_all_user_nodes_removed(&self);

    /// Invoked before an extensive set of model changes is about to begin, so
    /// that UI intensive observers wait for the updates to finish.
    /// Observers still respond to `bookmark_nodes_removed` immediately, to
    /// avoid holding onto stale node pointers.
    fn extensive_bookmark_changes_beginning(&self) {}

    /// Invoked after an extensive set of model changes has ended.
    fn extensive_bookmark_changes_ended(&self) {}
}
