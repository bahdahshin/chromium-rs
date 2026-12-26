// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_model_observer.h`.

use std::collections::BTreeSet;

use remoting_base_s1::loggable::Location;
use url_s2::gurl::GURL;

/// `bookmarks::BookmarkModelObserver`: observes the changes of a bookmark model.
///
/// `Node` is the type of `BookmarkNode` and `PermanentNode` the type of
/// `BookmarkPermanentNode`, which are not in this crate.
///
/// The methods take `&self`, because observers are called through the shared
/// references of an observer list. An observer that changes state uses interior
/// mutability.
pub trait BookmarkModelObserver {
    type Node: ?Sized;
    type PermanentNode: ?Sized;

    /// Invoked when the model has finished loading. `ids_reassigned` mirrors that
    /// of `BookmarkLoadDetails::ids_reassigned`.
    fn bookmark_model_loaded(&self, ids_reassigned: bool);

    /// Invoked from the destructor of the bookmark model.
    fn bookmark_model_being_deleted(&self) {}

    /// Invoked prior to moving a bookmark node.
    fn on_will_move_bookmark_node(
        &self,
        _old_parent: &Self::Node,
        _old_index: usize,
        _new_parent: &Self::Node,
        _new_index: usize,
    ) {
    }

    /// Invoked when a node has moved.
    fn bookmark_node_moved(
        &self,
        old_parent: &Self::Node,
        old_index: usize,
        new_parent: &Self::Node,
        new_index: usize,
    );

    /// Invoked when a node has been added. If the added node has any descendants,
    /// the model invokes this recursively for all these descendants.
    ///
    /// `added_by_user` is true when the user added a new bookmark, and false when
    /// sync added the node or it was duplicated.
    fn bookmark_node_added(&self, parent: &Self::Node, index: usize, added_by_user: bool);

    /// Invoked prior to removing a node from the model. Only the node itself is
    /// reported, not its descendants.
    fn on_will_remove_bookmarks(
        &self,
        _parent: &Self::Node,
        _old_index: usize,
        _node: &Self::Node,
        _location: &Location,
    ) {
    }

    /// Invoked after a node has been removed from the model. Only the node that
    /// the model's `remove` was called on is reported.
    ///
    /// `no_longer_bookmarked` contains the URLs of the nodes that are no longer
    /// bookmarked as a result of the removal.
    fn bookmark_node_removed(
        &self,
        parent: &Self::Node,
        old_index: usize,
        node: &Self::Node,
        no_longer_bookmarked: &BTreeSet<GURL>,
        location: &Location,
    );

    /// Invoked before the title or URL of a node is changed. The following
    /// `bookmark_node_changed` call contains the same node.
    fn on_will_change_bookmark_node(&self, _node: &Self::Node) {}

    /// Invoked when the title or URL of a node changes.
    fn bookmark_node_changed(&self, node: &Self::Node);

    /// Invoked before the meta info of a node is changed.
    fn on_will_change_bookmark_meta_info(&self, _node: &Self::Node) {}

    /// Invoked when the meta info of a node changes.
    fn bookmark_meta_info_changed(&self, _node: &Self::Node) {}

    /// Invoked when a favicon has been loaded or changed.
    fn bookmark_node_favicon_changed(&self, node: &Self::Node);

    /// Invoked before the direct children of `node` are reordered, such as by
    /// sorting.
    fn on_will_reorder_bookmark_node(&self, _node: &Self::Node) {}

    /// Invoked when the direct children of `node` have been reordered.
    fn bookmark_node_children_reordered(&self, node: &Self::Node);

    /// Invoked after the visibility of a permanent node has changed. The node has
    /// no children at this point.
    fn bookmark_permanent_node_visibility_changed(&self, _node: &Self::PermanentNode) {}

    /// Invoked before an extensive set of model changes begins, so that UI
    /// observers can wait until the updates finish.
    fn extensive_bookmark_changes_beginning(&self) {}

    /// Invoked after an extensive set of model changes has ended.
    fn extensive_bookmark_changes_ended(&self) {}

    /// Invoked before all non-permanent bookmark nodes that the user can edit are
    /// removed.
    fn on_will_remove_all_user_bookmarks(&self, _location: &Location) {}

    /// Invoked when all non-permanent bookmark nodes that the user can edit have
    /// been removed. `removed_urls` holds the URLs that no longer have any
    /// bookmark.
    fn bookmark_all_user_nodes_removed(&self, removed_urls: &BTreeSet<GURL>, location: &Location);

    /// Invoked before a set of model changes that one user action starts, such as
    /// pasting several bookmarks.
    fn grouped_bookmark_changes_beginning(&self) {}

    /// Invoked after a set of model changes that one user action started has
    /// ended.
    fn grouped_bookmark_changes_ended(&self) {}
}
