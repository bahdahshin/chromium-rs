// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/bookmarks/browser/bookmark_node.h` and
//! `bookmark_node.cc`.
//!
//! The tree is made of `Rc<BookmarkNode>`. A parent owns its children through
//! `Rc`, and each child keeps a `Weak` link to its parent, so the C++ parent
//! pointer can be kept without `unsafe` and without a reference cycle. The
//! mutable fields are in `Cell` and `RefCell`.
//!
//! Differences from the C++ are listed in the crate documentation.

use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeMap;
use std::ptr;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, Time};
use components_history_s1::bookmark_features::ALL_BOOKMARKS_BASELINE_FOLDER_VISIBILITY;
use components_history_s1::bookmark_uuids::{
    BANNED_UUID_DUE_TO_PAST_SYNC_BUG, BOOKMARK_BAR_NODE_UUID, MANAGED_NODE_UUID,
    MOBILE_BOOKMARKS_NODE_UUID, OTHER_BOOKMARKS_NODE_UUID,
};
use components_optimization_guide_s4::bookmark_form_factor::BookmarkFormFactor;
use ui_gfx_s1::image::Image;
use url_s2::gurl::GURL;

use crate::base_uuid::Uuid;

/// `BookmarkNode::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Url,
    Folder,
    BookmarkBar,
    OtherNode,
    Mobile,
}

/// `BookmarkNode::FaviconState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaviconState {
    InvalidFavicon,
    LoadingFavicon,
    LoadedFavicon,
}

/// `BookmarkNode::MetaInfoMap`. `base::flat_map` is sorted, as a `BTreeMap` is.
pub type MetaInfoMap = BTreeMap<String, String>;

/// The `kBadTaskId` of `CancelableTaskTracker`: the favicon load has no task.
pub const BAD_TASK_ID: i64 = 0;

/// The names of the permanent folders. The strings are
/// `IDS_BOOKMARK_BAR_FOLDER_NAME`, `IDS_BOOKMARK_BAR_OTHER_FOLDER_NAME` and
/// `IDS_BOOKMARK_BAR_MOBILE_FOLDER_NAME`, from the generated
/// `components/strings/grit/components_strings.h`, which no crate has. The
/// caller provides them.
pub trait PermanentFolderNames {
    /// `l10n_util::GetStringUTF16(IDS_BOOKMARK_BAR_FOLDER_NAME)`.
    fn bookmark_bar_folder_name(&self) -> Vec<u16>;
    /// `l10n_util::GetStringUTF16(IDS_BOOKMARK_BAR_OTHER_FOLDER_NAME)`.
    fn other_folder_name(&self) -> Vec<u16>;
    /// `l10n_util::GetStringUTF16(IDS_BOOKMARK_BAR_MOBILE_FOLDER_NAME)`.
    fn mobile_folder_name(&self) -> Vec<u16>;
}

/// `BookmarkNode`, with the permanent-node parts of `BookmarkPermanentNode`.
///
/// The C++ class is a base class of `BookmarkPermanentNode`. Here one struct
/// has both, and the permanent-node fields are set only for permanent nodes.
pub struct BookmarkNode {
    id: Cell<i64>,
    uuid: RefCell<Uuid>,
    url: RefCell<GURL>,
    node_type: Type,
    date_added: Cell<Time>,
    date_folder_modified: Cell<Time>,
    favicon: RefCell<Image>,
    icon_url: RefCell<Option<GURL>>,
    favicon_state: Cell<FaviconState>,
    favicon_load_task_id: Cell<i64>,
    meta_info_map: RefCell<Option<MetaInfoMap>>,
    is_permanent_node: bool,
    is_account_node: bool,
    is_visible: Cell<bool>,
    date_last_used: Cell<Time>,
    title: RefCell<Vec<u16>>,
    parent: RefCell<Weak<BookmarkNode>>,
    children: RefCell<Vec<Rc<BookmarkNode>>>,
}

/// The characters that `SanitizeTitle` replaces with a space.
const INVALID_CHARS: [u16; 5] = [
    b'\n' as u16,
    b'\r' as u16,
    b'\t' as u16,
    0x2028, // Line separator.
    0x2029, // Paragraph separator.
];

impl std::fmt::Debug for BookmarkNode {
    /// Shows the ID, the type and the UUID. The children are not shown, so that
    /// printing does not walk the tree.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BookmarkNode")
            .field("id", &self.id.get())
            .field("node_type", &self.node_type)
            .field("uuid", &self.uuid.borrow().as_lowercase_string())
            .finish()
    }
}

impl BookmarkNode {
    /// `BookmarkNode(id, uuid, url)`. The type is `URL` when `url` is not
    /// empty, and `FOLDER` otherwise.
    pub fn new(id: i64, uuid: Uuid, url: GURL, clock: &dyn Clock) -> Rc<BookmarkNode> {
        let node_type = if url.is_empty() {
            Type::Folder
        } else {
            Type::Url
        };
        Self::with_type(id, uuid, url, node_type, false, false, clock)
    }

    /// The protected constructor, with the type and the permanent flag.
    fn with_type(
        id: i64,
        uuid: Uuid,
        url: GURL,
        node_type: Type,
        is_permanent_node: bool,
        is_account_node: bool,
        clock: &dyn Clock,
    ) -> Rc<BookmarkNode> {
        debug_assert_ne!(node_type == Type::Url, url.is_empty());
        debug_assert!(uuid.is_valid());
        debug_assert_ne!(uuid.as_lowercase_string(), BANNED_UUID_DUE_TO_PAST_SYNC_BUG);
        Rc::new(BookmarkNode {
            id: Cell::new(id),
            uuid: RefCell::new(uuid),
            url: RefCell::new(url),
            node_type,
            date_added: Cell::new(clock.now()),
            date_folder_modified: Cell::new(Time::default()),
            favicon: RefCell::new(Image::default()),
            icon_url: RefCell::new(None),
            favicon_state: Cell::new(FaviconState::InvalidFavicon),
            favicon_load_task_id: Cell::new(BAD_TASK_ID),
            meta_info_map: RefCell::new(None),
            is_permanent_node,
            is_account_node,
            is_visible: Cell::new(true),
            date_last_used: Cell::new(Time::default()),
            title: RefCell::new(Vec::new()),
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(Vec::new()),
        })
    }

    /// `Add(node, index)`. `node` must be unparented, and `index` must be in
    /// `[0, children().len()]`. Returns the added node.
    ///
    /// # Panics
    ///
    /// If `index` is out of range, or `node` already has a parent (CHECK).
    pub fn add_at(self: &Rc<Self>, node: Rc<BookmarkNode>, index: usize) -> Rc<BookmarkNode> {
        let mut children = self.children.borrow_mut();
        assert!(index <= children.len(), "Add: index out of range");
        assert!(node.parent().is_none(), "Add: node already has a parent");
        *node.parent.borrow_mut() = Rc::downgrade(self);
        children.insert(index, Rc::clone(&node));
        node
    }

    /// `Add(node)`: adds `node` at the end.
    ///
    /// # Panics
    ///
    /// If `node` already has a parent (CHECK).
    pub fn add(self: &Rc<Self>, node: Rc<BookmarkNode>) -> Rc<BookmarkNode> {
        let index = self.children.borrow().len();
        self.add_at(node, index)
    }

    /// `Remove(index)`: removes the child at `index` and returns it.
    ///
    /// # Panics
    ///
    /// If `index` is not less than the number of children (CHECK).
    pub fn remove(&self, index: usize) -> Rc<BookmarkNode> {
        let node = {
            let mut children = self.children.borrow_mut();
            assert!(index < children.len(), "Remove: index out of range");
            children.remove(index)
        };
        *node.parent.borrow_mut() = Weak::new();
        node
    }

    /// `DeleteAll()`: removes all children.
    pub fn delete_all(&self) {
        let old = std::mem::take(&mut *self.children.borrow_mut());
        for child in &old {
            *child.parent.borrow_mut() = Weak::new();
        }
        drop(old);
    }

    /// `parent()`: the parent node, or `None` for the root.
    pub fn parent(&self) -> Option<Rc<BookmarkNode>> {
        self.parent.borrow().upgrade()
    }

    /// `is_root()`: true if the node has no parent.
    pub fn is_root(&self) -> bool {
        self.parent().is_none()
    }

    /// `children()`: a borrowed view of the direct children. The borrow ends
    /// when the returned guard is dropped, so the children cannot be changed
    /// meanwhile.
    pub fn children(&self) -> Ref<'_, Vec<Rc<BookmarkNode>>> {
        self.children.borrow()
    }

    /// `GetTotalNodeCount()`: the number of nodes in the subtree, including
    /// this node.
    pub fn get_total_node_count(&self) -> usize {
        let children: Vec<Rc<BookmarkNode>> = self.children.borrow().clone();
        1 + children
            .iter()
            .map(|child| child.get_total_node_count())
            .sum::<usize>()
    }

    /// `GetIndexOf(node)`. `node` must not be null, which a reference cannot be.
    pub fn get_index_of(&self, node: &BookmarkNode) -> Option<usize> {
        self.children
            .borrow()
            .iter()
            .position(|child| ptr::eq(child.as_ref(), node))
    }

    /// `HasAncestor(ancestor)`: true if `ancestor` is this node or one of its
    /// parents. A `None` ancestor gives false.
    pub fn has_ancestor(&self, ancestor: Option<&BookmarkNode>) -> bool {
        let Some(ancestor) = ancestor else {
            return false;
        };
        if ptr::eq(self, ancestor) {
            return true;
        }
        let mut current = self.parent();
        while let Some(node) = current {
            if ptr::eq(node.as_ref(), ancestor) {
                return true;
            }
            current = node.parent();
        }
        false
    }

    /// `ReorderChildren(new_order)`: `new_order[i]` is the new position of the
    /// child at `i`. It must be a permutation of the positions.
    ///
    /// # Panics
    ///
    /// If `new_order` does not have one entry per child, or is not a
    /// permutation (CHECK).
    pub fn reorder_children(&self, new_order: &[usize]) {
        let mut children = self.children.borrow_mut();
        let count = children.len();
        assert_eq!(count, new_order.len(), "ReorderChildren: size mismatch");
        let mut new_children: Vec<Option<Rc<BookmarkNode>>> = vec![None; count];
        for (old_index, child) in children.iter().enumerate() {
            let new_index = new_order[old_index];
            assert!(new_index < count, "ReorderChildren: index out of range");
            assert!(
                new_children[new_index].is_none(),
                "ReorderChildren: duplicate index"
            );
            new_children[new_index] = Some(Rc::clone(child));
        }
        *children = new_children.into_iter().flatten().collect();
    }

    /// `SortChildren(comp)`: a stable sort of the children by `comp`, which
    /// says whether its first argument comes before its second.
    pub fn sort_children<F>(&self, mut comp: F)
    where
        F: FnMut(&BookmarkNode, &BookmarkNode) -> bool,
    {
        // The comparator is a callback that may read this node's children, so
        // the list is sorted as a copy, without a borrow of the `RefCell`.
        let mut sorted: Vec<Rc<BookmarkNode>> = self.children.borrow().clone();
        sorted.sort_by(|a, b| {
            if comp(a, b) {
                std::cmp::Ordering::Less
            } else if comp(b, a) {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        });
        *self.children.borrow_mut() = sorted;
    }

    /// `is_permanent_node()`: true for the permanent folders, which excludes
    /// the root.
    pub fn is_permanent_node(&self) -> bool {
        self.is_permanent_node
    }

    /// `is_account_node()` of `BookmarkPermanentNode`. False for other nodes.
    pub fn is_account_node(&self) -> bool {
        self.is_account_node
    }

    /// `BookmarkPermanentNode::set_visibility`.
    ///
    /// # Panics
    ///
    /// In debug builds, if the node is not a permanent node (DCHECK).
    pub fn set_visibility(&self, is_visible: bool) {
        debug_assert!(self.is_permanent_node);
        self.is_visible.set(is_visible);
    }

    /// `SanitizeTitle(title)`: replaces newlines and the other invalid
    /// whitespace characters with spaces.
    pub fn sanitize_title(title: &[u16]) -> Vec<u16> {
        title
            .iter()
            .map(|&c| if INVALID_CHARS.contains(&c) { 0x20 } else { c })
            .collect()
    }

    /// `SetTitle(title)`: sets the title without notifying observers. The title
    /// is sanitized.
    pub fn set_title(&self, title: &[u16]) {
        *self.title.borrow_mut() = Self::sanitize_title(title);
    }

    /// `GetTitle()`: a copy of the title.
    pub fn get_title(&self) -> Vec<u16> {
        self.title.borrow().clone()
    }

    /// `id()`.
    pub fn id(&self) -> i64 {
        self.id.get()
    }

    /// `set_id(id)`.
    pub fn set_id(&self, id: i64) {
        self.id.set(id);
    }

    /// `uuid()`: a copy of the UUID.
    pub fn uuid(&self) -> Uuid {
        *self.uuid.borrow()
    }

    /// `SetNewRandomUuid()`, with the random bytes given by the caller.
    pub fn set_new_random_uuid(&self, random: [u8; 16]) {
        *self.uuid.borrow_mut() = Uuid::generate_random_v4(random);
    }

    /// `url()`: a copy of the URL.
    pub fn url(&self) -> GURL {
        self.url.borrow().clone()
    }

    /// `set_url(url)`.
    pub fn set_url(&self, url: GURL) {
        *self.url.borrow_mut() = url;
    }

    /// `icon_url()`: a copy of the favicon URL, or `None`.
    pub fn icon_url(&self) -> Option<GURL> {
        self.icon_url.borrow().clone()
    }

    /// `set_icon_url(icon_url)`.
    pub fn set_icon_url(&self, icon_url: GURL) {
        *self.icon_url.borrow_mut() = Some(icon_url);
    }

    /// `type()`. Rust has no method named `type`, so this is `node_type`.
    pub fn node_type(&self) -> Type {
        self.node_type
    }

    /// `date_added()`.
    pub fn date_added(&self) -> Time {
        self.date_added.get()
    }

    /// `set_date_added(date)`.
    pub fn set_date_added(&self, date: Time) {
        self.date_added.set(date);
    }

    /// `date_folder_modified()`.
    pub fn date_folder_modified(&self) -> Time {
        self.date_folder_modified.get()
    }

    /// `set_date_folder_modified(date)`.
    pub fn set_date_folder_modified(&self, date: Time) {
        self.date_folder_modified.set(date);
    }

    /// `is_folder()`: any node whose type is not `URL`.
    pub fn is_folder(&self) -> bool {
        self.node_type != Type::Url
    }

    /// `is_url()`.
    pub fn is_url(&self) -> bool {
        self.node_type == Type::Url
    }

    /// `is_favicon_loaded()`.
    pub fn is_favicon_loaded(&self) -> bool {
        self.favicon_state.get() == FaviconState::LoadedFavicon
    }

    /// `is_favicon_loading()`.
    pub fn is_favicon_loading(&self) -> bool {
        self.favicon_state.get() == FaviconState::LoadingFavicon
    }

    /// `IsVisible()`. A node is visible unless it is a permanent node that was
    /// hidden with `set_visibility`. The C++ checks the flag of the permanent
    /// node, and the other nodes always return true.
    pub fn is_visible(&self) -> bool {
        self.is_visible.get()
    }

    /// `date_last_used()`.
    pub fn date_last_used(&self) -> Time {
        self.date_last_used.get()
    }

    /// `set_date_last_used(date_last_used)`.
    pub fn set_date_last_used(&self, date_last_used: Time) {
        self.date_last_used.set(date_last_used);
    }

    /// `GetMetaInfo(key)`: the value for `key`, or `None`.
    pub fn get_meta_info(&self, key: &str) -> Option<String> {
        self.meta_info_map
            .borrow()
            .as_ref()
            .and_then(|map| map.get(key).cloned())
    }

    /// `SetMetaInfo(key, value)`. Returns true if the map changed.
    pub fn set_meta_info(&self, key: &str, value: &str) -> bool {
        let mut slot = self.meta_info_map.borrow_mut();
        let map = slot.get_or_insert_with(BTreeMap::new);
        match map.get_mut(key) {
            None => {
                map.insert(key.to_owned(), value.to_owned());
                true
            }
            Some(existing) => {
                if existing == value {
                    false
                } else {
                    *existing = value.to_owned();
                    true
                }
            }
        }
    }

    /// `DeleteMetaInfo(key)`. Returns true if the key was there. The map is
    /// dropped when it becomes empty.
    pub fn delete_meta_info(&self, key: &str) -> bool {
        let mut slot = self.meta_info_map.borrow_mut();
        let Some(map) = slot.as_mut() else {
            return false;
        };
        let erased = map.remove(key).is_some();
        if map.is_empty() {
            *slot = None;
        }
        erased
    }

    /// `SetMetaInfoMap(map)`. An empty map removes the meta info.
    pub fn set_meta_info_map(&self, meta_info_map: &MetaInfoMap) {
        *self.meta_info_map.borrow_mut() = if meta_info_map.is_empty() {
            None
        } else {
            Some(meta_info_map.clone())
        };
    }

    /// `GetMetaInfoMap()`: a copy of the map, or `None` if there are no
    /// values.
    pub fn get_meta_info_map(&self) -> Option<MetaInfoMap> {
        self.meta_info_map.borrow().clone()
    }

    /// `GetTitledUrlNodeTitle()`. `TitledUrlNode` returns references, which a
    /// `RefCell` cannot give, so the title is a copy.
    pub fn get_titled_url_node_title(&self) -> Vec<u16> {
        self.get_title()
    }

    /// `GetTitledUrlNodeUrl()`: a copy of the URL.
    pub fn get_titled_url_node_url(&self) -> GURL {
        self.url()
    }

    /// `GetTitledUrlNodeAncestorTitles()`: the titles of the parents, from the
    /// nearest to the root. This node's own title is not included.
    pub fn get_titled_url_node_ancestor_titles(&self) -> Vec<Vec<u16>> {
        let mut paths = Vec::new();
        let mut current = self.parent();
        while let Some(node) = current {
            paths.push(node.get_title());
            current = node.parent();
        }
        paths
    }

    /// `InvalidateFavicon()`.
    pub fn invalidate_favicon(&self) {
        *self.icon_url.borrow_mut() = None;
        *self.favicon.borrow_mut() = Image::default();
        self.favicon_state.set(FaviconState::InvalidFavicon);
    }

    /// `favicon()`: a copy of the favicon. The model reads it, so it is public
    /// here.
    pub fn favicon(&self) -> Image {
        self.favicon.borrow().clone()
    }

    /// `set_favicon(icon)`.
    pub fn set_favicon(&self, icon: Image) {
        *self.favicon.borrow_mut() = icon;
    }

    /// `favicon_state()`.
    pub fn favicon_state(&self) -> FaviconState {
        self.favicon_state.get()
    }

    /// `set_favicon_state(state)`.
    pub fn set_favicon_state(&self, state: FaviconState) {
        self.favicon_state.set(state);
    }

    /// `favicon_load_task_id()`.
    pub fn favicon_load_task_id(&self) -> i64 {
        self.favicon_load_task_id.get()
    }

    /// `set_favicon_load_task_id(id)`.
    pub fn set_favicon_load_task_id(&self, id: i64) {
        self.favicon_load_task_id.set(id);
    }

    /// `BookmarkPermanentNode::CreateManagedBookmarks(id)`.
    pub fn create_managed_bookmarks(id: i64, clock: &dyn Clock) -> Rc<BookmarkNode> {
        Self::create_permanent(
            id,
            Type::Folder,
            MANAGED_NODE_UUID,
            Vec::new(),
            false,
            clock,
        )
    }

    /// `BookmarkPermanentNode::CreateBookmarkBar(id, is_account_node)`.
    pub fn create_bookmark_bar(
        id: i64,
        is_account_node: bool,
        names: &dyn PermanentFolderNames,
        clock: &dyn Clock,
    ) -> Rc<BookmarkNode> {
        Self::create_permanent(
            id,
            Type::BookmarkBar,
            BOOKMARK_BAR_NODE_UUID,
            names.bookmark_bar_folder_name(),
            is_account_node,
            clock,
        )
    }

    /// `BookmarkPermanentNode::CreateOtherBookmarks(id, is_account_node)`.
    pub fn create_other_bookmarks(
        id: i64,
        is_account_node: bool,
        names: &dyn PermanentFolderNames,
        clock: &dyn Clock,
    ) -> Rc<BookmarkNode> {
        Self::create_permanent(
            id,
            Type::OtherNode,
            OTHER_BOOKMARKS_NODE_UUID,
            names.other_folder_name(),
            is_account_node,
            clock,
        )
    }

    /// `BookmarkPermanentNode::CreateMobileBookmarks(id, is_account_node)`.
    pub fn create_mobile_bookmarks(
        id: i64,
        is_account_node: bool,
        names: &dyn PermanentFolderNames,
        clock: &dyn Clock,
    ) -> Rc<BookmarkNode> {
        Self::create_permanent(
            id,
            Type::Mobile,
            MOBILE_BOOKMARKS_NODE_UUID,
            names.mobile_folder_name(),
            is_account_node,
            clock,
        )
    }

    /// The `BookmarkPermanentNode` constructor.
    fn create_permanent(
        id: i64,
        node_type: Type,
        uuid: &str,
        title: Vec<u16>,
        is_account_node: bool,
        clock: &dyn Clock,
    ) -> Rc<BookmarkNode> {
        assert_ne!(node_type, Type::Url, "permanent nodes are never URLs");
        let node = Self::with_type(
            id,
            Uuid::parse_lowercase(uuid),
            GURL::default(),
            node_type,
            true,
            is_account_node,
            clock,
        );
        node.set_title(&title);
        node
    }

    /// `BookmarkPermanentNode::IsTypeVisibleWhenEmpty(type, form_factor)`.
    /// `URL` is not a permanent type: here it asserts in a debug build and
    /// returns false otherwise.
    pub fn is_type_visible_when_empty(
        node_type: Type,
        form_factor: BookmarkFormFactor,
        features: &FeatureList,
    ) -> bool {
        let is_desktop = form_factor == BookmarkFormFactor::Desktop;
        match node_type {
            Type::Url => {
                debug_assert!(false, "URL is not a permanent node type");
                false
            }
            // Managed node.
            Type::Folder => false,
            Type::BookmarkBar => is_desktop,
            Type::OtherNode => {
                is_desktop || features.is_enabled(&ALL_BOOKMARKS_BASELINE_FOLDER_VISIBILITY)
            }
            // Either MOBILE or OTHER_NODE is visible when empty, but never both.
            Type::Mobile => {
                !Self::is_type_visible_when_empty(Type::OtherNode, form_factor, features)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TestClock;
    use chromium_base::time::TimeDelta;

    /// The clock of the tests. Its time is fixed, so that the dates are known.
    fn clock() -> TestClock {
        let clock = TestClock::default();
        clock.set_now(Time::from_time_t(1_700_000_000));
        clock
    }

    fn folder(id: i64, clock: &dyn Clock) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            GURL::default(),
            clock,
        )
    }

    fn url_node(id: i64, clock: &dyn Clock) -> Rc<BookmarkNode> {
        BookmarkNode::new(
            id,
            Uuid::generate_random_v4([id as u8; 16]),
            url_parse_s1::gurl("https://example.com/"),
            clock,
        )
    }

    fn ids(node: &BookmarkNode) -> Vec<i64> {
        node.children().iter().map(|c| c.id()).collect()
    }

    #[test]
    fn type_follows_the_url() {
        let clock = clock();
        assert_eq!(folder(1, &clock).node_type(), Type::Folder);
        assert_eq!(url_node(2, &clock).node_type(), Type::Url);
        assert!(url_node(2, &clock).is_url());
        assert!(folder(1, &clock).is_folder());
    }

    #[test]
    fn add_remove_and_index() {
        let clock = clock();
        let root = folder(0, &clock);
        let a = root.add(folder(1, &clock));
        let b = root.add(url_node(2, &clock));
        let c = root.add_at(folder(3, &clock), 1);
        assert_eq!(ids(&root), vec![1, 3, 2]);
        assert_eq!(root.get_index_of(&c), Some(1));
        assert_eq!(root.get_index_of(&b), Some(2));
        assert_eq!(root.get_index_of(&folder(9, &clock)), None);
        assert!(a.parent().is_some_and(|p| Rc::ptr_eq(&p, &root)));
        assert!(root.is_root());
        assert!(!a.is_root());

        let removed = root.remove(1);
        assert_eq!(removed.id(), 3);
        assert!(removed.parent().is_none());
        assert_eq!(ids(&root), vec![1, 2]);
        assert_eq!(root.get_total_node_count(), 3);
    }

    #[test]
    fn has_ancestor_and_titles() {
        let clock = clock();
        let root = folder(0, &clock);
        let f = root.add(folder(1, &clock));
        f.set_title(&[u16::from(b'a')]);
        let leaf = f.add(url_node(2, &clock));
        leaf.set_title(&[u16::from(b'b')]);
        assert!(leaf.has_ancestor(Some(&leaf)));
        assert!(leaf.has_ancestor(Some(&root)));
        assert!(!root.has_ancestor(Some(&leaf)));
        assert!(!leaf.has_ancestor(None));
        assert_eq!(
            leaf.get_titled_url_node_ancestor_titles(),
            vec![vec![u16::from(b'a')], Vec::<u16>::new()]
        );
    }

    #[test]
    fn reorder_and_sort_children() {
        let clock = clock();
        let root = folder(0, &clock);
        root.add(folder(1, &clock));
        root.add(folder(2, &clock));
        root.add(folder(3, &clock));
        root.reorder_children(&[2, 0, 1]);
        assert_eq!(ids(&root), vec![2, 3, 1]);
        root.sort_children(|a, b| a.id() < b.id());
        assert_eq!(ids(&root), vec![1, 2, 3]);
    }

    #[test]
    #[should_panic(expected = "duplicate index")]
    fn reorder_rejects_duplicates() {
        let clock = clock();
        let root = folder(0, &clock);
        root.add(folder(1, &clock));
        root.add(folder(2, &clock));
        root.reorder_children(&[0, 0]);
    }

    #[test]
    fn sort_children_lets_the_comparator_read_the_children() {
        let clock = clock();
        let root = folder(0, &clock);
        root.add(folder(2, &clock));
        root.add(folder(1, &clock));
        let mut seen_count = 0;
        root.sort_children(|a, b| {
            seen_count = root.children().len();
            a.id() < b.id()
        });
        assert_eq!(ids(&root), vec![1, 2]);
        assert_eq!(seen_count, 2);
    }

    #[test]
    fn sanitize_title_replaces_whitespace() {
        let title: Vec<u16> = "a\nb\rc\td\u{2028}e\u{2029}f".encode_utf16().collect();
        let expected: Vec<u16> = "a b c d e f".encode_utf16().collect();
        assert_eq!(BookmarkNode::sanitize_title(&title), expected);
    }

    #[test]
    fn meta_info_round_trip() {
        let clock = clock();
        let node = folder(1, &clock);
        assert_eq!(node.get_meta_info("k"), None);
        assert!(node.set_meta_info("k", "v"));
        assert!(!node.set_meta_info("k", "v"));
        assert_eq!(node.get_meta_info("k").as_deref(), Some("v"));
        assert!(node.delete_meta_info("k"));
        assert!(!node.delete_meta_info("k"));
        assert_eq!(node.get_meta_info_map(), None);
    }

    #[test]
    fn set_new_random_uuid_is_valid() {
        let clock = clock();
        let node = folder(1, &clock);
        node.set_new_random_uuid([7; 16]);
        assert!(node.uuid().is_valid());
    }

    #[test]
    fn date_added_comes_from_the_clock() {
        let clock = clock();
        let node = folder(1, &clock);
        assert_eq!(node.date_added(), Time::from_time_t(1_700_000_000));
        clock.advance(TimeDelta::from_secs(5));
        assert_eq!(
            folder(2, &clock).date_added(),
            Time::from_time_t(1_700_000_005)
        );
    }
}
