// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/bookmarks/bookmarks_view.h`.
//!
//! [`BookmarksView`] is a hierarchical view of bookmark nodes. It lets the
//! bookmarks API use different models (merged or interleaved surfaces) without
//! depending on one UI service.
//!
//! The C++ class is pure virtual, so it is a trait. Two of its parts are no
//! crate's: `base::Location`, which the removals take for their caller, and
//! `BookmarksViewObserver`, the header of which is in the tree but whose
//! methods these functions do not call. [`Location`] and
//! [`BookmarksViewObserver`] stand in for them.

use std::rc::Rc;

use components_bookmarks_s1::bookmark_metrics::BookmarkEditSource;
use components_bookmarks_s2::base_uuid::Uuid;
use components_bookmarks_s2::bookmark_node::BookmarkNode;
use url_s2::gurl::GURL;

use crate::bookmark_event_translator::BookmarkEventTranslator;
use crate::bookmarks_api_mojom::PermanentFolderType;

/// `base::Location`: where a removal was called from. No crate has the class,
/// so this holds the file and the line of the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    /// `file_name()`.
    pub file_name: &'static str,
    /// `line_number()`.
    pub line_number: u32,
}

/// `bookmarks_api::BookmarksViewObserver`. The header is in the tree, and this
/// slice never calls its methods, so it is an empty marker trait here.
pub trait BookmarksViewObserver {}

/// `bookmarks_api::BookmarksView`: a view of the bookmark nodes that supports
/// operations on the view.
///
/// Differences from the C++ interface:
/// - [`BookmarksView::get_uuid`] takes `&self`. An implementation that assigns
///   new API UUIDs keeps its mapper behind a `RefCell`, so that the event
///   translator can call the view while it holds only shared access.
/// - [`BookmarksView::get_event_translator`] returns a shared reference for the
///   same reason.
pub trait BookmarksView {
    /// `AddObserver(observer)`. The view keeps the observer and does not own it.
    fn add_observer(&mut self, observer: Rc<dyn BookmarksViewObserver>);
    /// `RemoveObserver(observer)`.
    fn remove_observer(&mut self, observer: &Rc<dyn BookmarksViewObserver>);
    /// `IsDoingExtensiveChanges()`.
    fn is_doing_extensive_changes(&self) -> bool;

    /// `GetRootNode()`. `None` when the view has no root.
    fn get_root_node(&self) -> Option<Rc<BookmarkNode>>;
    /// `GetChildren(parent)`: the visible children of `parent`, in order.
    fn get_children(&self, parent: &BookmarkNode) -> Vec<Rc<BookmarkNode>>;
    /// `FindNodeByUuid(uuid)`. The outer `None` means "not found", and the
    /// inner `None` is a null node, as in `std::optional<const BookmarkNode*>`.
    fn find_node_by_uuid(&self, uuid: &Uuid) -> Option<Option<Rc<BookmarkNode>>>;
    /// `IsPermanentNode(node)`.
    fn is_permanent_node(&self, node: &BookmarkNode) -> bool;
    /// `GetPermanentFolderType(node)`.
    fn get_permanent_folder_type(&self, node: &BookmarkNode) -> PermanentFolderType;
    /// `GetUuid(node)`: the API UUID of `node`. `node` must not be null.
    fn get_uuid(&self, node: &BookmarkNode) -> Uuid;
    /// `IsSynced(node)`.
    fn is_synced(&self, node: &BookmarkNode) -> bool;
    /// `GetEventTranslator()`.
    fn get_event_translator(&self) -> &BookmarkEventTranslator;

    /// `AddURL(parent, index, title, url)`: adds a bookmark at the visual index
    /// `index` of `parent`, and returns it.
    fn add_url(
        &mut self,
        parent: &BookmarkNode,
        index: usize,
        title: &[u16],
        url: &GURL,
    ) -> Option<Rc<BookmarkNode>>;
    /// `AddFolder(parent, index, title)`.
    fn add_folder(
        &mut self,
        parent: &BookmarkNode,
        index: usize,
        title: &[u16],
    ) -> Option<Rc<BookmarkNode>>;
    /// `Move(node, new_parent, index)`.
    fn move_node(&mut self, node: &BookmarkNode, new_parent: &BookmarkNode, index: usize);
    /// `SetTitle(node, title, source)`.
    fn set_title(&mut self, node: &BookmarkNode, title: &[u16], source: BookmarkEditSource);
    /// `SetURL(node, url, source)`.
    fn set_url(&mut self, node: &BookmarkNode, url: &GURL, source: BookmarkEditSource);
    /// `Remove(node, source, location)`.
    fn remove(&mut self, node: &BookmarkNode, source: BookmarkEditSource, location: Location);
    /// `RemoveNodes(nodes, source, location)`.
    fn remove_nodes(
        &mut self,
        nodes: &[Rc<BookmarkNode>],
        source: BookmarkEditSource,
        location: Location,
    );
}
