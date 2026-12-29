// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/base_bookmark_model_observer.{h,cc}`.
//!
//! The C++ class is a base class: its overrides of `BookmarkModelObserver` call
//! the virtual `BookmarkModelChanged()`. Here the overrides are in
//! [`BaseBookmarkModelObserverImpl`], which wraps an implementation of
//! [`BaseBookmarkModelObserver`].

use std::collections::BTreeSet;

use remoting_base_s1::loggable::Location;
use url_s2::gurl::GURL;

use crate::bookmark_model_observer::BookmarkModelObserver;

/// `bookmarks::BaseBookmarkModelObserver`: the pure virtual method of the base
/// class. All mutations of the model funnel into `bookmark_model_changed`.
pub trait BaseBookmarkModelObserver {
    type Node: ?Sized;
    type PermanentNode: ?Sized;

    fn bookmark_model_changed(&self);
}

/// Implements the overrides of `BaseBookmarkModelObserver`, which call
/// `bookmark_model_changed` for every change except favicon changes.
///
/// Wrap the observer in an `Rc` and add the wrapper to an observer list.
pub struct BaseBookmarkModelObserverImpl<T> {
    observer: T,
}

impl<T> BaseBookmarkModelObserverImpl<T> {
    pub fn new(observer: T) -> Self {
        Self { observer }
    }

    pub fn observer(&self) -> &T {
        &self.observer
    }
}

impl<T: BaseBookmarkModelObserver> BookmarkModelObserver for BaseBookmarkModelObserverImpl<T> {
    type Node = <T as BaseBookmarkModelObserver>::Node;
    type PermanentNode = <T as BaseBookmarkModelObserver>::PermanentNode;

    fn bookmark_model_loaded(&self, _ids_reassigned: bool) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_model_being_deleted(&self) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_node_moved(
        &self,
        _old_parent: &Self::Node,
        _old_index: usize,
        _new_parent: &Self::Node,
        _new_index: usize,
    ) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_node_added(&self, _parent: &Self::Node, _index: usize, _added_by_user: bool) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_node_removed(
        &self,
        _parent: &Self::Node,
        _old_index: usize,
        _node: &Self::Node,
        _no_longer_bookmarked: &BTreeSet<GURL>,
        _location: &Location,
    ) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_all_user_nodes_removed(
        &self,
        _removed_urls: &BTreeSet<GURL>,
        _location: &Location,
    ) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_node_changed(&self, _node: &Self::Node) {
        self.observer.bookmark_model_changed();
    }

    fn bookmark_node_favicon_changed(&self, _node: &Self::Node) {
        // Report no change, as observers typically don't care as much about favicons.
    }

    fn bookmark_node_children_reordered(&self, _node: &Self::Node) {
        self.observer.bookmark_model_changed();
    }

    // `bookmark_permanent_node_visibility_changed` is not overridden here, as in
    // C++: it implies that one of the methods above has been called, or is about
    // to be, so this would call `bookmark_model_changed` twice.
}
