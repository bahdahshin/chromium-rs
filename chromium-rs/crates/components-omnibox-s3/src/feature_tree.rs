// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/feed/core/v2/stream_model/feature_tree.{h,cc}.
//!
//! `ContentMap` owns the content, and `FeatureTree` holds the structure of the
//! stream. The C++ raw pointers that tie the two together are `Rc`s here:
//! trees that are copied from a base tree share one content map, as in C++.
//!
//! `FindContent` returns the content as an `Rc` instead of a pointer. The
//! content is kept as long as the map or any caller holds it, so the C++
//! contract that the pointer is valid while the map is not cleared is not
//! needed.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_proto::components::feed::core::proto::v2::store::{
    Content, StreamStructure, StreamStructure_Operation,
};
use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;
use components_feed_s1::proto_util::{compare_content, compare_content_id};
use components_feed_s1::types::{ContentRevision, ContentRevisionClass};
use components_signin_s6::types::IdTypeU32;

/// Tag of [`ContentTag`].
pub enum ContentTagClass {}

/// `ContentTag`: uniquely identifies a `feedwire::ContentId`. Provided by
/// [`ContentMap`].
pub type ContentTag = IdTypeU32<ContentTagClass>;

/// `base::IdType::Generator`: hands out the ids 1, 2, 3 and so on, never
/// reusing one. Id 0 is the invalid id, so it is never handed out.
pub struct IdGenerator<Tag> {
    next_id: u32,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag> Default for IdGenerator<Tag> {
    /// `kFirstGeneratedId`, which is 1.
    fn default() -> Self {
        Self {
            next_id: 1,
            _tag: PhantomData,
        }
    }
}

impl<Tag> IdGenerator<Tag> {
    /// `GenerateNextId()`. The C++ counter is unsigned and wraps the same way.
    pub fn generate_next_id(&mut self) -> IdTypeU32<Tag> {
        let id = IdTypeU32::new(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        id
    }
}

/// A content ID as a map key, ordered like `feed::ContentIdCompareFunctor`.
#[derive(Clone)]
struct ContentIdKey(ContentId);

impl PartialEq for ContentIdKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ContentIdKey {}

impl PartialOrd for ContentIdKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ContentIdKey {
    fn cmp(&self, other: &Self) -> Ordering {
        order_by(
            compare_content_id(&self.0, &other.0),
            compare_content_id(&other.0, &self.0),
        )
    }
}

/// A content as a map key, ordered like `feed::ContentCompareFunctor`. The
/// content is shared with the revision table.
#[derive(Clone)]
struct ContentKey(Rc<Content>);

impl PartialEq for ContentKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ContentKey {}

impl PartialOrd for ContentKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ContentKey {
    fn cmp(&self, other: &Self) -> Ordering {
        order_by(
            compare_content(&self.0, &other.0),
            compare_content(&other.0, &self.0),
        )
    }
}

/// The ordering of a `less` predicate: `less(a, b)` and `less(b, a)`.
fn order_by(a_less_than_b: bool, b_less_than_a: bool) -> Ordering {
    if a_less_than_b {
        Ordering::Less
    } else if b_less_than_a {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// `ContentMap`: owns instances of `feedstore::Content` that the feature tree
/// points to, and maps `ContentId` into `ContentTag`.
pub struct ContentMap {
    tag_generator: IdGenerator<ContentTagClass>,
    /// `revision_generator_`: unowned in C++, shared here so that several
    /// maps can use one generator.
    revision_generator: Rc<RefCell<IdGenerator<ContentRevisionClass>>>,
    mapping: BTreeMap<ContentIdKey, ContentTag>,
    /// Each unique piece of content is stored once, and never removed.
    content: BTreeMap<ContentKey, ContentRevision>,
    /// Indexed by revision. An empty slot is a revision that was never added.
    revision_to_content: Vec<Option<Rc<Content>>>,
}

impl ContentMap {
    /// `ContentMap(ContentRevision::Generator*)`.
    pub fn new(revision_generator: Rc<RefCell<IdGenerator<ContentRevisionClass>>>) -> Self {
        Self {
            tag_generator: IdGenerator::default(),
            revision_generator,
            mapping: BTreeMap::new(),
            content: BTreeMap::new(),
            revision_to_content: Vec::new(),
        }
    }

    /// `GetContentTag`: the tag of `id`, which is made if it is new.
    pub fn get_content_tag(&mut self, id: &ContentId) -> ContentTag {
        let key = ContentIdKey(id.clone());
        if let Some(tag) = self.mapping.get(&key) {
            return *tag;
        }
        let tag = self.tag_generator.generate_next_id();
        self.mapping.insert(key, tag);
        tag
    }

    /// `FindContent`: the content of `content_revision`, or `None` if no
    /// content has that revision.
    pub fn find_content(&self, content_revision: ContentRevision) -> Option<Rc<Content>> {
        let index = content_revision.get_unsafe_value() as usize;
        self.revision_to_content.get(index).cloned().flatten()
    }

    /// `LookupContentRevision`: the revision of an equal content, or the null
    /// revision if there is none.
    pub fn lookup_content_revision(&self, content: &Content) -> ContentRevision {
        self.content
            .get(&ContentKey(Rc::new(content.clone())))
            .copied()
            .unwrap_or_default()
    }

    /// `AddContent`: stores `content`, unless an equal content is stored, and
    /// returns its revision.
    pub fn add_content(&mut self, content: Content) -> ContentRevision {
        let key = ContentKey(Rc::new(content));
        if let Some(existing) = self.content.get(&key) {
            return *existing;
        }
        let new_revision = self.revision_generator.borrow_mut().generate_next_id();
        let index = new_revision.get_unsafe_value() as usize;
        if self.revision_to_content.len() <= index {
            self.revision_to_content.resize(index + 1, None);
        }
        if let Some(slot) = self.revision_to_content.get_mut(index) {
            *slot = Some(Rc::clone(&key.0));
        }
        self.content.insert(key, new_revision);
        new_revision
    }

    /// `Clear`. The ID generators are not reset, so no ID is used again.
    pub fn clear(&mut self) {
        self.mapping.clear();
        self.content.clear();
        self.revision_to_content.clear();
    }
}

/// `StreamNode`: a node in [`FeatureTree`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamNode {
    /// If true, this node has been removed and should be ignored.
    pub tombstoned: bool,
    /// Whether this node has a parent.
    pub has_parent: bool,
    /// If this node has content, this identifies it.
    pub content_revision: ContentRevision,
    /// Child relations are stored in linked-list fashion. The ID of the last
    /// child, or null.
    pub last_child: ContentTag,
    /// The ID of the sibling before this one.
    pub previous_sibling: ContentTag,
}

/// `to_ascii_for_testing`: replaces each byte that is not printable ASCII
/// with `?`.
fn to_ascii_for_testing(s: &[u8]) -> String {
    s.iter()
        .map(|&b| {
            if (32..=126).contains(&b) {
                char::from(b)
            } else {
                '?'
            }
        })
        .collect()
}

/// `FeatureTree`: the feature tree which underlies `StreamModel`.
///
/// The rules are:
/// * A node may or may not have a parent, so this is more of a forest than a
///   tree.
/// * When nodes are removed, their set of children are remembered. If the node
///   is added again, it retains its old children.
/// * A node can be added multiple times, but subsequent adds will not change
///   the node's parent.
/// * There is only one 'stream root' acknowledged, even though there can be
///   many roots. The stream root is the last root node added of type STREAM.
///   It identifies the tree whose nodes are used to compute
///   [`FeatureTree::get_visible_content`].
/// * A tree can be constructed with a base tree. This copies features from the
///   base, but refers to content stored in the base by reference.
pub struct FeatureTree {
    /// `base_`. C++ keeps the base pointer, and checks it only for null, so
    /// this keeps whether there is one.
    has_base: bool,
    /// `content_map_`, shared with the base tree.
    content_map: Rc<RefCell<ContentMap>>,
    /// Finding the root: the root is the last STREAM node which has no parent.
    /// `computed_root` is true if `root_tag` is guaranteed to identify the root.
    computed_root: bool,
    root_tag: ContentTag,
    /// All nodes in the forest, including removed nodes.
    nodes: Vec<StreamNode>,
}

impl FeatureTree {
    /// `FeatureTree(ContentMap*)`. The map is shared, and must outlive the
    /// tree in C++; here the `Rc` keeps it.
    pub fn new(content_map: Rc<RefCell<ContentMap>>) -> Self {
        Self {
            has_base: false,
            content_map,
            computed_root: true,
            root_tag: ContentTag::default(),
            nodes: Vec::new(),
        }
    }

    /// `FeatureTree(const FeatureTree* base)`: a copy of the structure of
    /// `base`, which refers to the same content.
    pub fn from_base(base: &FeatureTree) -> Self {
        Self {
            has_base: true,
            content_map: Rc::clone(&base.content_map),
            computed_root: base.computed_root,
            root_tag: base.root_tag,
            nodes: base.nodes.clone(),
        }
    }

    /// `ApplyStreamStructure`.
    pub fn apply_stream_structure(&mut self, structure: &StreamStructure) {
        match structure.operation {
            StreamStructure_Operation::CLEAR_ALL => {
                self.nodes.clear();
                // Clearing content is not required for correctness, but it
                // frees memory, as long as no base tree can refer to it.
                if !self.has_base {
                    self.content_map.borrow_mut().clear();
                }
                self.computed_root = false;
            }
            StreamStructure_Operation::UPDATE_OR_APPEND => {
                self.update_or_append(structure);
            }
            StreamStructure_Operation::REMOVE => {
                // Removal is just unlinking the node from the tree. If it is
                // added back later, it retains its old children.
                let tag = self.get_content_tag(structure.content_id());
                if self.root_tag == tag {
                    self.computed_root = false;
                }
                self.get_or_make_node(tag).tombstoned = true;
            }
            _ => {}
        }
    }

    /// The `UPDATE_OR_APPEND` case of `ApplyStreamStructure`.
    fn update_or_append(&mut self, structure: &StreamStructure) {
        let child_id = self.get_content_tag(structure.content_id());
        let is_root = structure.is_root;
        let mut parent_id = ContentTag::default();
        if structure.has_parent_id() {
            parent_id = self.get_content_tag(structure.parent_id());
        }
        self.resize_nodes_if_needed(child_id.max(parent_id));
        let child_index = index_of(child_id);
        let parent_index = self.existing_index(parent_id);

        // If a node already has a parent, treat this as an update, not an
        // append operation.
        if let Some(child) = self.nodes.get_mut(child_index) {
            child.tombstoned = false;
        }
        if self.root_tag == child_id {
            self.computed_root = false;
        }

        let child_has_parent = self
            .nodes
            .get(child_index)
            .is_some_and(|child| child.has_parent);
        if let (Some(parent_index), false) = (parent_index, child_has_parent) {
            // The child does not have a parent yet, but it should. Link to the
            // parent now. The parent of a child that has one never changes,
            // even if UPDATE_OR_APPEND asks for it. The parent may be the
            // child itself, so the parent is read before the child is written,
            // as the C++ does.
            let parent_last_child = self
                .nodes
                .get(parent_index)
                .map_or(ContentTag::default(), |parent| parent.last_child);
            if let Some(child) = self.nodes.get_mut(child_index) {
                child.has_parent = true;
                child.previous_sibling = parent_last_child;
            }
            if let Some(parent) = self.nodes.get_mut(parent_index) {
                parent.last_child = child_id;
            }
        } else if is_root
            || ((!self.computed_root || self.root_tag.is_null())
                && parent_index.is_none()
                && structure.parent_id().id() == 0
                && structure.parent_id().r#type() == 0)
        {
            // For recently produced stream data, there should be a node with
            // 'is_root' set. For older cached stream data, the flag was not
            // stored. Then the first node that has no parent ID is the root.
            // The C++ code here is to be simplified once the feed always sends
            // is_root (crbug.com/40755948).
            self.computed_root = true;
            self.root_tag = child_id;
        }
    }

    /// `AddContent`: adds `content` to the tree.
    pub fn add_content(&mut self, content: Content) {
        let tag = self.get_content_tag(content.content_id());
        let revision_id = self.content_map.borrow_mut().add_content(content);
        self.get_or_make_node(tag).content_revision = revision_id;
    }

    /// `CopyAndAddContent`: the same as [`FeatureTree::add_content`], but does
    /// not copy `content` if an equal content is stored.
    pub fn copy_and_add_content(&mut self, content: &Content) {
        let mut revision_id = self.content_map.borrow().lookup_content_revision(content);
        if revision_id.is_null() {
            revision_id = self.content_map.borrow_mut().add_content(content.clone());
        }
        let tag = self.get_content_tag(content.content_id());
        self.get_or_make_node(tag).content_revision = revision_id;
    }

    /// `GetContentTag`: the tag of `id` in the content map that is shared with
    /// the base tree.
    pub fn get_content_tag(&mut self, id: &ContentId) -> ContentTag {
        self.content_map.borrow_mut().get_content_tag(id)
    }

    /// `FindNode` for a tree that is not changed. `None` for the null tag and
    /// for a tag past the last node.
    pub fn find_node(&self, id: ContentTag) -> Option<&StreamNode> {
        if id.is_null() {
            return None;
        }
        self.nodes.get(index_of(id))
    }

    /// `FindNode` for a tree that is changed.
    pub fn find_node_mut(&mut self, id: ContentTag) -> Option<&mut StreamNode> {
        if id.is_null() {
            return None;
        }
        self.nodes.get_mut(index_of(id))
    }

    /// `FindContent`: the content of `id`, if there is any.
    pub fn find_content(&self, id: ContentRevision) -> Option<Rc<Content>> {
        self.content_map.borrow().find_content(id)
    }

    /// `GetOrMakeNode`: the node of `id`, which is made if it is not there.
    fn get_or_make_node(&mut self, id: ContentTag) -> &mut StreamNode {
        self.resize_nodes_if_needed(id);
        // The resize made the index valid.
        &mut self.nodes[index_of(id)]
    }

    /// `ResizeNodesIfNeeded`.
    fn resize_nodes_if_needed(&mut self, id: ContentTag) {
        let index = index_of(id);
        if self.nodes.len() <= index {
            self.nodes.resize(index + 1, StreamNode::default());
        }
    }

    /// The index of the node of `id`, if it is in the list of nodes.
    fn existing_index(&self, id: ContentTag) -> Option<usize> {
        if id.is_null() {
            return None;
        }
        let index = index_of(id);
        (index < self.nodes.len()).then_some(index)
    }

    /// `ResolveRoot`.
    fn resolve_root(&mut self) {
        if self.computed_root {
            debug_assert!(self
                .find_node(self.root_tag)
                .is_none_or(|node| !node.tombstoned));
            debug_assert!(self
                .find_node(self.root_tag)
                .is_none_or(|node| !node.has_parent));
            return;
        }
        let mut root_tag = ContentTag::default();
        for (i, node) in self.nodes.iter().enumerate() {
            if !node.tombstoned && !node.has_parent {
                root_tag = ContentTag::new(i as u32);
            }
        }
        self.root_tag = root_tag;
        self.computed_root = true;
    }

    /// `GetVisibleContent`: the content that should be visible, in the order
    /// of the stack walk of the C++.
    pub fn get_visible_content(&mut self) -> Vec<ContentRevision> {
        self.resolve_root();
        let mut result = Vec::new();
        let mut stack = vec![self.root_tag];

        // Cycles are impossible here. The root node is guaranteed not to be a
        // child, and all other nodes have exactly one parent. Nodes can cycle,
        // like A->B->A, but then there is no valid root, because all nodes have
        // a parent.
        while let Some(tag) = stack.pop() {
            let Some(node) = self.find_node(tag) else {
                continue;
            };
            if node.tombstoned {
                continue;
            }
            let last_child = node.last_child;
            let content_revision = node.content_revision;
            let mut child_id = last_child;
            while !child_id.is_null() {
                stack.push(child_id);
                child_id = self.previous_sibling(child_id);
            }
            if !content_revision.is_null() {
                result.push(content_revision);
            }
        }
        result
    }

    /// `nodes_[id].previous_sibling`. A tag past the last node has no sibling.
    fn previous_sibling(&self, id: ContentTag) -> ContentTag {
        self.nodes
            .get(index_of(id))
            .map_or(ContentTag::default(), |node| node.previous_sibling)
    }

    /// `DumpStateForTesting`.
    pub fn dump_state_for_testing(&mut self) -> String {
        let mut ss = String::from("FeatureTree{\n");
        self.resolve_root();
        let mut stack: Vec<(usize, ContentTag)> = vec![(1, self.root_tag)];

        while let Some((depth, tag)) = stack.pop() {
            let Some(node) = self.find_node(tag) else {
                continue;
            };
            if node.tombstoned {
                continue;
            }
            ss.push_str(&" ".repeat(depth));
            ss.push_str("|-");
            ss.push_str(if node.has_parent { "ROOT" } else { "node" });
            let mut child_id = node.last_child;
            let content_revision = node.content_revision;
            while !child_id.is_null() {
                stack.push((depth + 1, child_id));
                child_id = self.previous_sibling(child_id);
            }
            if !content_revision.is_null() {
                // A revision with no content is not written.
                if let Some(content) = self.find_content(content_revision) {
                    ss.push_str(" content.frame=");
                    ss.push_str(&to_ascii_for_testing(&content.frame));
                }
            }
            ss.push('\n');
        }
        ss.push_str("}FeatureTree\n");
        ss
    }
}

/// The index of the node of `id` in the list of nodes.
fn index_of(id: ContentTag) -> usize {
    id.get_unsafe_value() as usize
}

#[cfg(test)]
mod tests {
    use chromium_proto::components::feed::core::proto::v2::wire::content_id::ContentId;

    use super::*;

    fn content_id(id: u64) -> ContentId {
        ContentId {
            content_domain: Some("d".to_owned()),
            r#type: Some(1),
            id: Some(id),
            ..Default::default()
        }
    }

    fn content(id: u64, frame: &[u8]) -> Content {
        Content {
            content_id: Some(content_id(id)),
            frame: frame.to_vec(),
            ..Default::default()
        }
    }

    /// A structure operation on `id`, with an optional parent.
    fn structure(
        operation: StreamStructure_Operation,
        id: u64,
        parent: Option<u64>,
        is_root: bool,
    ) -> StreamStructure {
        StreamStructure {
            operation,
            content_id: Some(content_id(id)),
            parent_id: parent.map(content_id),
            is_root,
            ..Default::default()
        }
    }

    fn new_tree() -> (Rc<RefCell<ContentMap>>, FeatureTree) {
        let generator = Rc::new(RefCell::new(IdGenerator::default()));
        let map = Rc::new(RefCell::new(ContentMap::new(generator)));
        let tree = FeatureTree::new(Rc::clone(&map));
        (map, tree)
    }

    fn revisions(list: &[ContentRevision]) -> Vec<u32> {
        list.iter().map(|r| r.get_unsafe_value()).collect()
    }

    /// Content 1 is the stream root, and content 2 is its child.
    fn two_node_tree() -> (Rc<RefCell<ContentMap>>, FeatureTree) {
        let (map, mut tree) = new_tree();
        tree.add_content(content(1, b"a\x01b"));
        tree.add_content(content(2, b"B"));
        tree.apply_stream_structure(&structure(
            StreamStructure_Operation::UPDATE_OR_APPEND,
            1,
            None,
            true,
        ));
        tree.apply_stream_structure(&structure(
            StreamStructure_Operation::UPDATE_OR_APPEND,
            2,
            Some(1),
            false,
        ));
        (map, tree)
    }

    #[test]
    fn lists_visible_content_in_stack_order() {
        let (_map, mut tree) = two_node_tree();
        assert_eq!(revisions(&tree.get_visible_content()), vec![1, 2]);
    }

    #[test]
    fn dump_state_has_the_cpp_format() {
        let (_map, mut tree) = two_node_tree();
        assert_eq!(
            tree.dump_state_for_testing(),
            "FeatureTree{\n |-node content.frame=a?b\n  |-ROOT content.frame=B\n}FeatureTree\n"
        );
    }

    #[test]
    fn removed_node_is_hidden_and_keeps_its_children() {
        let (_map, mut tree) = two_node_tree();
        tree.apply_stream_structure(&structure(
            StreamStructure_Operation::REMOVE,
            2,
            None,
            false,
        ));
        assert_eq!(revisions(&tree.get_visible_content()), vec![1]);

        // Added again without a parent, the node keeps its parent and its
        // place in the list of children.
        tree.apply_stream_structure(&structure(
            StreamStructure_Operation::UPDATE_OR_APPEND,
            2,
            None,
            false,
        ));
        assert_eq!(revisions(&tree.get_visible_content()), vec![1, 2]);
    }

    #[test]
    fn clear_all_empties_the_tree_and_the_content() {
        let (map, mut tree) = two_node_tree();
        tree.apply_stream_structure(&structure(
            StreamStructure_Operation::CLEAR_ALL,
            0,
            None,
            false,
        ));
        assert!(tree.get_visible_content().is_empty());
        assert!(tree
            .find_content(ContentRevision::from_unsafe_value(1))
            .is_none());
        // The generator is not reset, so the next revision is 3.
        let next = map.borrow_mut().add_content(content(9, b"z"));
        assert_eq!(next.get_unsafe_value(), 3);
    }

    #[test]
    fn copy_of_a_tree_keeps_the_content_of_the_base() {
        let (_map, base) = two_node_tree();
        let mut copy = FeatureTree::from_base(&base);
        copy.apply_stream_structure(&structure(
            StreamStructure_Operation::CLEAR_ALL,
            0,
            None,
            false,
        ));
        assert!(copy.get_visible_content().is_empty());
        assert!(copy
            .find_content(ContentRevision::from_unsafe_value(1))
            .is_some());
        let mut base = base;
        assert_eq!(revisions(&base.get_visible_content()), vec![1, 2]);
    }

    #[test]
    fn equal_content_gets_one_revision() {
        let generator = Rc::new(RefCell::new(IdGenerator::default()));
        let mut map = ContentMap::new(generator);
        let first = map.add_content(content(1, b"x"));
        let again = map.add_content(content(1, b"x"));
        assert_eq!(first, again);
        assert_eq!(first.get_unsafe_value(), 1);
        assert_eq!(map.lookup_content_revision(&content(1, b"x")), first);
        assert!(map.lookup_content_revision(&content(1, b"y")).is_null());
        let other = map.add_content(content(1, b"y"));
        assert_eq!(other.get_unsafe_value(), 2);
    }
}
