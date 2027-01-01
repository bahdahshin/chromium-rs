// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/browser_apis/bookmarks/bookmark_event_translator.h` and
//! its `.cc`.
//!
//! The translator turns bookmark nodes and model changes into the events of
//! the bookmarks API. It keeps a snapshot of the UUIDs of the children of each
//! folder, so that a reorder or a removal can be reported as events.
//!
//! The C++ translator is owned by its view and keeps a raw pointer back to it.
//! Here the view is passed to each call instead, and the snapshot is behind a
//! `RefCell`, so that the view can hand out a shared reference to its
//! translator. See [`BookmarksView::get_event_translator`].

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr;

use components_bookmarks_s2::base_uuid::Uuid;
use components_bookmarks_s2::bookmark_node::{BookmarkNode as ModelNode, Type};

use crate::bookmarks_api_mojom::{
    BookmarkNode, BookmarkNodeChanged, BookmarkNodeCreated, BookmarkNodeMoved, BookmarkNodeRemoved,
    BookmarksEvent, Folder, LegacyFields, PermanentFolderType, RootNode, Url,
};
use crate::bookmarks_view::BookmarksView;

/// `FolderSnapshot`: the UUIDs of the children of each folder, keyed by the
/// address of the folder node.
#[derive(Debug, Default)]
struct FolderSnapshot {
    snapshot: HashMap<*const ModelNode, Vec<Uuid>>,
}

/// The key of a node in the snapshot.
fn key_of(node: &ModelNode) -> *const ModelNode {
    ptr::from_ref(node)
}

impl FolderSnapshot {
    /// `Clear()`.
    fn clear(&mut self) {
        self.snapshot.clear();
    }

    /// `Refresh(view)`: clears the snapshot and records every folder of the
    /// view.
    fn refresh(&mut self, view: &dyn BookmarksView) {
        self.clear();
        if let Some(root) = view.get_root_node() {
            self.populate(&root, view);
        }
    }

    /// `UpdateFolder(parent, view)`: records the current children of `parent`.
    ///
    /// # Panics
    ///
    /// Panics when `parent` is not a folder, as the C++ `CHECK` does.
    fn update_folder(&mut self, parent: &ModelNode, view: &dyn BookmarksView) {
        assert!(parent.is_folder(), "UpdateFolder needs a folder");
        let children: Vec<Uuid> = view
            .get_children(parent)
            .iter()
            .map(|child| view.get_uuid(child))
            .collect();
        self.snapshot.insert(key_of(parent), children);
    }

    /// `RemoveFolderSubtree(node)`: forgets `node` and its folder descendants.
    fn remove_folder_subtree(&mut self, node: &ModelNode) {
        if !node.is_folder() {
            return;
        }
        let children: Vec<_> = node.children().clone();
        for child in &children {
            self.remove_folder_subtree(child);
        }
        self.snapshot.remove(&key_of(node));
    }

    /// `DiffReorderedFolder(parent, view)`: one `Moved` event for each child
    /// that is not at its place in the snapshot, then updates the snapshot.
    ///
    /// # Panics
    ///
    /// Panics when a child is not in the snapshot, as the C++ `CHECK` does.
    fn diff_reordered_folder(
        &mut self,
        parent: &ModelNode,
        view: &dyn BookmarksView,
    ) -> Vec<BookmarksEvent> {
        let mut events = Vec::new();
        let new_ordering = view.get_children(parent);
        let Some(previous) = self.snapshot.get(&key_of(parent)) else {
            return events;
        };
        let mut current_view = previous.clone();
        for (i, target) in new_ordering.iter().enumerate() {
            let target_uuid = view.get_uuid(target);
            let current_index = current_view
                .iter()
                .position(|uuid| *uuid == target_uuid)
                .unwrap_or_else(|| {
                    panic!("a reordered node could not be found in the current folder snapshot")
                });
            if current_index != i {
                current_view.remove(current_index);
                current_view.insert(i, target_uuid);
                events.push(BookmarksEvent::Moved(BookmarkNodeMoved {
                    old_parent_id: view.get_uuid(parent),
                    old_index: to_i32(current_index),
                    new_parent_id: view.get_uuid(parent),
                    new_index: to_i32(i),
                }));
            }
        }
        self.update_folder(parent, view);
        events
    }

    /// `ClearAllUserBookmarks(view)`: a `Removed` event for each child of each
    /// permanent folder that is not managed, then refreshes the snapshot.
    fn clear_all_user_bookmarks(&mut self, view: &dyn BookmarksView) -> Vec<BookmarksEvent> {
        let mut events = Vec::new();
        if let Some(root) = view.get_root_node() {
            for permanent_node in view.get_children(&root) {
                if !view.is_permanent_node(&permanent_node)
                    || view.get_permanent_folder_type(&permanent_node)
                        == PermanentFolderType::Managed
                {
                    continue;
                }
                if let Some(child_uuids) = self.snapshot.get(&key_of(&permanent_node)) {
                    events.reserve(child_uuids.len());
                    for child_uuid in child_uuids {
                        events.push(BookmarksEvent::Removed(BookmarkNodeRemoved {
                            id: *child_uuid,
                        }));
                    }
                }
            }
        }
        self.refresh(view);
        events
    }

    /// `Populate(node, view)`: records each folder below `node`, `node` included.
    fn populate(&mut self, node: &ModelNode, view: &dyn BookmarksView) {
        if node.is_folder() {
            let view_children = view.get_children(node);
            let mut children = Vec::with_capacity(view_children.len());
            for child in &view_children {
                children.push(view.get_uuid(child));
                self.populate(child, view);
            }
            self.snapshot.insert(key_of(node), children);
        }
    }
}

/// An index of the view as the `int32` of the mojom events.
fn to_i32(index: usize) -> i32 {
    // `static_cast<int32_t>` in C++ wraps the value, as `as` does.
    index as i32
}

/// `bookmarks_api::BookmarkEventTranslator`.
#[derive(Debug, Default)]
pub struct BookmarkEventTranslator {
    snapshot: RefCell<FolderSnapshot>,
}

impl BookmarkEventTranslator {
    /// `BookmarkEventTranslator(view)`. The view is passed to each call.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Init()`: records the folders of `view`.
    pub fn init(&self, view: &dyn BookmarksView) {
        self.snapshot.borrow_mut().refresh(view);
    }

    /// `ConvertRootNode(node)`: the root with its top-level folders.
    pub fn convert_root_node(&self, view: &dyn BookmarksView, node: &ModelNode) -> RootNode {
        RootNode {
            id: view.get_uuid(node),
            children: view
                .get_children(node)
                .iter()
                .map(|child| self.convert_folder_node(view, child))
                .collect(),
        }
    }

    /// `ConvertFolderNode(node)`: the folder with all its children.
    pub fn convert_folder_node(&self, view: &dyn BookmarksView, node: &ModelNode) -> Folder {
        let mut folder_node = self.convert_folder_node_without_children(view, node);
        folder_node.children = view
            .get_children(node)
            .iter()
            .map(|child| self.convert_node(view, child))
            .collect();
        folder_node
    }

    /// `ConvertNode(node)`: a URL or a folder, with all its children.
    pub fn convert_node(&self, view: &dyn BookmarksView, node: &ModelNode) -> BookmarkNode {
        match node.node_type() {
            Type::Url => {
                let url_node = Url {
                    id: Some(view.get_uuid(node)),
                    legacy: Some(LegacyFields::new(node.id())),
                    title: String::from_utf16_lossy(&node.get_title()),
                    url: node.url(),
                    favicon_url: node.icon_url(),
                    is_synced: view.is_synced(node),
                };
                BookmarkNode::Url(Box::new(url_node))
            }
            Type::Folder | Type::BookmarkBar | Type::OtherNode | Type::Mobile => {
                BookmarkNode::Folder(Box::new(self.convert_folder_node(view, node)))
            }
        }
    }

    /// `CreateAddedEvent(parent, index)`. The folder children are left out,
    /// because the view emits an `Added` event for each descendant of an
    /// inserted subtree.
    ///
    /// # Panics
    ///
    /// Panics when `index` is not a child of `parent`.
    pub fn create_added_event(
        &self,
        view: &dyn BookmarksView,
        parent: &ModelNode,
        index: usize,
    ) -> BookmarksEvent {
        let children = view.get_children(parent);
        let node = &children[index];
        let added_node = if node.is_folder() {
            BookmarkNode::Folder(Box::new(
                self.convert_folder_node_without_children(view, node),
            ))
        } else {
            self.convert_node(view, node)
        };
        BookmarksEvent::Added(BookmarkNodeCreated {
            parent_id: view.get_uuid(parent),
            index: to_i32(index),
            node: added_node,
        })
    }

    /// `CreateRemovedEvent(node)`.
    pub fn create_removed_event(
        &self,
        view: &dyn BookmarksView,
        node: &ModelNode,
    ) -> BookmarksEvent {
        BookmarksEvent::Removed(BookmarkNodeRemoved {
            id: view.get_uuid(node),
        })
    }

    /// `CreateMovedEvent(old_parent, old_index, new_parent, new_index)`.
    pub fn create_moved_event(
        &self,
        view: &dyn BookmarksView,
        old_parent: &ModelNode,
        old_index: usize,
        new_parent: &ModelNode,
        new_index: usize,
    ) -> BookmarksEvent {
        BookmarksEvent::Moved(BookmarkNodeMoved {
            old_parent_id: view.get_uuid(old_parent),
            old_index: to_i32(old_index),
            new_parent_id: view.get_uuid(new_parent),
            new_index: to_i32(new_index),
        })
    }

    /// `CreateChangedEvent(node)`. Unlike [`Self::create_added_event`], folder
    /// payloads include all descendants.
    pub fn create_changed_event(
        &self,
        view: &dyn BookmarksView,
        node: &ModelNode,
    ) -> BookmarksEvent {
        BookmarksEvent::Changed(BookmarkNodeChanged {
            node: self.convert_node(view, node),
        })
    }

    /// `OnNodeRemoved(node)`: forgets the folders below `node`, and returns the
    /// `Removed` event of `node`.
    pub fn on_node_removed(&self, view: &dyn BookmarksView, node: &ModelNode) -> BookmarksEvent {
        self.snapshot.borrow_mut().remove_folder_subtree(node);
        self.create_removed_event(view, node)
    }

    /// `OnWillReorderFolder(parent)`: records the order before a reorder.
    pub fn on_will_reorder_folder(&self, view: &dyn BookmarksView, parent: &ModelNode) {
        self.snapshot.borrow_mut().update_folder(parent, view);
    }

    /// `OnFolderReordered(parent)`: the `Moved` events of the reorder.
    pub fn on_folder_reordered(
        &self,
        view: &dyn BookmarksView,
        parent: &ModelNode,
    ) -> Vec<BookmarksEvent> {
        self.snapshot
            .borrow_mut()
            .diff_reordered_folder(parent, view)
    }

    /// `OnWillRemoveAllUserBookmarks()`: records the folders before the removal.
    pub fn on_will_remove_all_user_bookmarks(&self, view: &dyn BookmarksView) {
        self.snapshot.borrow_mut().refresh(view);
    }

    /// `OnAllUserBookmarksRemoved()`: the `Removed` events of the user nodes.
    pub fn on_all_user_bookmarks_removed(&self, view: &dyn BookmarksView) -> Vec<BookmarksEvent> {
        self.snapshot.borrow_mut().clear_all_user_bookmarks(view)
    }

    /// `ConvertFolderNodeWithoutChildren(node)`. The permanent folder type is
    /// set only when it is known.
    fn convert_folder_node_without_children(
        &self,
        view: &dyn BookmarksView,
        node: &ModelNode,
    ) -> Folder {
        let perm_type = view.get_permanent_folder_type(node);
        Folder {
            id: Some(view.get_uuid(node)),
            legacy: Some(LegacyFields::new(node.id())),
            title: String::from_utf16_lossy(&node.get_title()),
            children: Vec::new(),
            permanent_folder_type: (perm_type != PermanentFolderType::Unknown).then_some(perm_type),
            is_synced: view.is_synced(node),
        }
    }
}
