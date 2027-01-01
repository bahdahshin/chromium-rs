// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gl/os_compositor_tree_base_unittest.cc`.
//!
//! The C++ `TEST_P` cases run once for each of the three update modes. Here
//! each of them is one `#[test]` that runs the three modes in turn, and the
//! mode is part of every failure message.
//!
//! The expensive-validation tests (`UnsortedSiblings`, `UnsortedSiblingsInLayer`,
//! `NoSameZOrder`, `NotTopologicallySorted`, `NoDuplicateLayerId`) are not
//! ported: they exist only with `EXPENSIVE_DCHECKS_ARE_ON()`, which the
//! validation of [`super::OsCompositorTreeBase::update_tree`] is not ported for.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use chromium_base::metrics::Histograms;
use ui_gfx_s6::overlay_layer_id::OverlayLayerId;

use super::*;

/// The alias of the test layer ids (`LayerId`).
fn test_id(layer_id: u32) -> OverlayLayerId {
    OverlayLayerId::make_for_testing(layer_id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChangeType {
    Create,
    RemoveChild,
    AddChild,
    Destroy,
    Commit,
}

/// A change made to a [`MiniTree`], for debugging test failures.
/// `child` and `below` are used by `RemoveChild` and `AddChild`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    change_type: ChangeType,
    node: OverlayLayerId,
    child: OverlayLayerId,
    below: Option<OverlayLayerId>,
}

fn change(
    change_type: ChangeType,
    node: OverlayLayerId,
    child: OverlayLayerId,
    below: Option<OverlayLayerId>,
) -> Change {
    Change {
        change_type,
        node,
        child,
        below,
    }
}

/// The dictionary that `MiniTree::RootNodeToValue()` builds. It has an `_id`
/// and, if the node has children, the `children` in back-to-front order. Two
/// dictionaries are equal when these structs are equal.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NodeDump {
    id: String,
    children: Vec<NodeDump>,
}

/// A mock OS compositor tree, imitating Direct Composition or Core Animation.
/// It minimally implements a DAG with a root node and basic operations to
/// manipulate it. It uses `gfx::OverlayLayerId` as the node type.
struct MiniTree {
    changes: Vec<Change>,
    nodes_touched_this_frame: BTreeSet<OverlayLayerId>,
    // Represents a N-ary tree where each node has ordered (back-to-front)
    // children. We expect this to be acyclic.
    hierarchy: BTreeMap<OverlayLayerId, Vec<OverlayLayerId>>,
    root_node: OverlayLayerId,
}

/// `MiniTree::CommitStats`.
#[derive(Debug, PartialEq, Eq)]
struct CommitStats {
    changes: Vec<Change>,
    nodes_touched_this_frame: BTreeSet<OverlayLayerId>,
}

impl MiniTree {
    fn new() -> Self {
        let root_node = OverlayLayerId::default();
        let mut tree = Self {
            changes: Vec::new(),
            nodes_touched_this_frame: BTreeSet::new(),
            hierarchy: BTreeMap::new(),
            root_node,
        };
        // Insert the implicit root node. We're not interested in root node
        // changes since they are the same for all trees.
        let created = tree.create_node(root_node);
        assert_eq!(created, root_node);
        tree.changes.clear();
        tree.nodes_touched_this_frame.clear();
        tree
    }

    fn create_node(&mut self, node: OverlayLayerId) -> OverlayLayerId {
        assert!(!self.hierarchy.contains_key(&node) || self.hierarchy[&node].is_empty());

        self.hierarchy.entry(node).or_default();

        self.changes.push(change(
            ChangeType::Create,
            node,
            OverlayLayerId::default(),
            None,
        ));
        self.nodes_touched_this_frame.insert(node);

        node
    }

    fn remove_child(&mut self, parent: OverlayLayerId, child: OverlayLayerId) {
        assert!(
            self.hierarchy.contains_key(&parent),
            "parent node must exist"
        );
        assert!(self.hierarchy.contains_key(&child), "child node must exist");

        let siblings = self.hierarchy.entry(parent).or_default();
        let position = siblings.iter().position(|sibling| *sibling == child);
        assert!(
            position.is_some(),
            "child node must have been previously added under parent"
        );
        if let Some(position) = position {
            siblings.remove(position);
        }

        self.changes
            .push(change(ChangeType::RemoveChild, parent, child, None));
        self.nodes_touched_this_frame.insert(child);
    }

    fn add_child(
        &mut self,
        parent: OverlayLayerId,
        child: OverlayLayerId,
        below: Option<OverlayLayerId>,
    ) {
        assert!(
            self.hierarchy.contains_key(&parent),
            "parent node must exist"
        );
        assert!(self.hierarchy.contains_key(&child), "child node must exist");
        assert!(
            !self
                .hierarchy
                .values()
                .any(|siblings| siblings.contains(&child)),
            "child node  must not be attached to any node"
        );

        let siblings = self.hierarchy.entry(parent).or_default();
        match below {
            Some(below) => {
                let position = siblings.iter().position(|sibling| *sibling == below);
                let Some(position) = position else {
                    panic!("below node must exist");
                };
                siblings.insert(position + 1, child);
            }
            None => siblings.insert(0, child),
        }

        self.changes
            .push(change(ChangeType::AddChild, parent, child, below));
        self.nodes_touched_this_frame.insert(child);
    }

    fn commit(&mut self) -> CommitStats {
        self.changes.push(change(
            ChangeType::Commit,
            OverlayLayerId::default(),
            OverlayLayerId::default(),
            None,
        ));

        // Trim the tree storage.
        let mut referenced_nodes: BTreeSet<OverlayLayerId> = BTreeSet::from([self.root_node]);
        self.walk_children_recursive(self.root_node, &mut |_parent, node| {
            referenced_nodes.insert(node);
        });

        let unreferenced: Vec<OverlayLayerId> = self
            .hierarchy
            .keys()
            .filter(|node| !referenced_nodes.contains(node))
            .copied()
            .collect();
        for node in unreferenced {
            self.changes.push(change(
                ChangeType::Destroy,
                node,
                OverlayLayerId::default(),
                None,
            ));
            self.hierarchy.remove(&node);
        }

        CommitStats {
            changes: std::mem::take(&mut self.changes),
            nodes_touched_this_frame: std::mem::take(&mut self.nodes_touched_this_frame),
        }
    }

    fn root_node(&self) -> OverlayLayerId {
        self.root_node
    }

    fn root_node_to_dump(&self) -> NodeDump {
        self.node_to_dump_recursive(self.root_node)
    }

    fn walk_children_recursive(
        &self,
        node: OverlayLayerId,
        callback: &mut dyn FnMut(OverlayLayerId, OverlayLayerId),
    ) {
        for child in &self.hierarchy[&node] {
            callback(node, *child);
            self.walk_children_recursive(*child, callback);
        }
    }

    fn node_to_dump_recursive(&self, node: OverlayLayerId) -> NodeDump {
        NodeDump {
            id: if node == self.root_node {
                "root".to_owned()
            } else {
                node.to_string_form()
            },
            children: self.hierarchy[&node]
                .iter()
                .map(|child| self.node_to_dump_recursive(*child))
                .collect(),
        }
    }
}

/// A minimal overlay layer type: the minimum that [`OsCompositorTreeBase`]
/// requires (`TestOverlayParams`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct TestOverlayParams {
    z_order: i32,
    layer_id: OverlayLayerId,
    parent_layer_id: OverlayLayerId,
}

impl TestOverlayParams {
    /// The fields, as `ToValue()` of the C++ class wrote them.
    fn describe(&self) -> String {
        format!(
            "z_order = {}, layer_id = {}, parent_layer_id = {}",
            self.z_order,
            self.layer_id.to_string_form(),
            self.parent_layer_id.to_string_form()
        )
    }
}

impl HasParentLayerId for TestOverlayParams {
    fn layer_id(&self) -> OverlayLayerId {
        self.layer_id
    }

    fn parent_layer_id(&self) -> OverlayLayerId {
        self.parent_layer_id
    }
}

/// A layer in the tree that the tests describe (`TestTreeBuilder::Layer`).
#[derive(Clone, Debug, Default)]
struct Layer {
    id: OverlayLayerId,
    // Ordered back-to-front.
    children: Vec<Layer>,
}

impl Layer {
    fn new(layer_id: u32, children: Vec<Layer>) -> Self {
        Self {
            id: OverlayLayerId::make_for_testing(layer_id),
            children,
        }
    }
}

/// A layer with no children.
fn leaf(layer_id: u32) -> Layer {
    Layer::new(layer_id, Vec::new())
}

/// Calls `callback(parent, below, id, z_order)` for each layer of `children`,
/// parents before children, with the z order of the siblings.
fn walk_topologically(
    parent: OverlayLayerId,
    children: &[Layer],
    callback: &mut dyn FnMut(OverlayLayerId, Option<OverlayLayerId>, OverlayLayerId, i32),
) {
    let mut below = None;
    for (index, child) in children.iter().enumerate() {
        let z_order = i32::try_from(index + 1).unwrap();
        callback(parent, below, child.id, z_order);
        walk_topologically(child.id, &child.children, callback);
        below = Some(child.id);
    }
}

/// Builds the expected tree from `root_layers` (`MiniTreeFromRootLayers`).
fn mini_tree_from_root_layers(root_layers: &[Layer]) -> MiniTree {
    let mut tree = MiniTree::new();
    walk_topologically(
        OverlayLayerId::default(),
        root_layers,
        &mut |parent, below, id, _z_order| {
            let node = tree.create_node(id);
            tree.add_child(parent, node, below);
        },
    );
    tree
}

/// Returns a topologically sorted list of overlays with the correct z-index
/// relative to siblings (`OverlaysFromRootLayers`).
fn overlays_from_root_layers(root_layers: &[Layer]) -> Vec<TestOverlayParams> {
    let mut overlays = Vec::new();
    walk_topologically(
        OverlayLayerId::default(),
        root_layers,
        &mut |parent, _below, id, z_order| {
            overlays.push(TestOverlayParams {
                z_order,
                layer_id: id,
                parent_layer_id: parent,
            });
        },
    );
    overlays
}

/// A minimal layer type. It returns `true` from `update` if things have
/// changed (`MiniTreeNodeWrapper`).
#[derive(Debug, Default)]
struct MiniTreeNodeWrapper {
    container_node: Option<OverlayLayerId>,
    parent_node: Option<OverlayLayerId>,
    below_node: Option<OverlayLayerId>,
}

impl OsCompositorVisualsWrapper for MiniTreeNodeWrapper {
    fn unsafe_set_below_layer(&mut self, below_layer: Option<&Self>) {
        self.below_node = below_layer.and_then(|below| below.container_node());
    }
}

impl MiniTreeNodeWrapper {
    fn update(
        &mut self,
        tree: &mut MiniTree,
        layer_id: OverlayLayerId,
        parent_node: OverlayLayerId,
        below_node: Option<OverlayLayerId>,
    ) -> bool {
        let mut did_change = false;

        let old_parent_node = self.parent_node;

        let parent_node_changed = self.parent_node != Some(parent_node);
        if parent_node_changed {
            self.parent_node = Some(parent_node);
            did_change = true;
        }
        let below_node_changed = self.below_node != below_node;
        if below_node_changed {
            self.below_node = below_node;
            did_change = true;
        }

        if self.container_node.is_none() {
            self.container_node = Some(tree.create_node(layer_id));
        }

        if parent_node_changed || below_node_changed {
            let container = self.container_node.unwrap();
            if let Some(old_parent_node) = old_parent_node {
                tree.remove_child(old_parent_node, container);
            }

            tree.add_child(self.parent_node.unwrap(), container, self.below_node);
        }

        did_change
    }

    fn container_node(&self) -> Option<OverlayLayerId> {
        self.container_node
    }

    fn parent_node(&self) -> Option<OverlayLayerId> {
        self.parent_node
    }
}

/// `std::monostate`.
type TestError = ();

/// The platform-specific part of the test tree (the overrides of the C++
/// `TestCompositorTree`).
struct TestBackend {
    mini_tree: MiniTree,
    last_frame_commit_stats: CommitStats,
}

impl TestBackend {
    fn new() -> Self {
        Self {
            mini_tree: MiniTree::new(),
            last_frame_commit_stats: CommitStats {
                changes: Vec::new(),
                nodes_touched_this_frame: BTreeSet::new(),
            },
        }
    }

    fn mini_tree(&self) -> &MiniTree {
        &self.mini_tree
    }

    fn last_frame_commit_stats(&self) -> &CommitStats {
        &self.last_frame_commit_stats
    }
}

impl OsCompositorTreeBackend<TestOverlayParams, MiniTreeNodeWrapper, TestError> for TestBackend {
    fn update_layer(
        &mut self,
        overlay: &TestOverlayParams,
        parent_layer: Option<&MiniTreeNodeWrapper>,
        below_layer: Option<&MiniTreeNodeWrapper>,
        layer: &mut MiniTreeNodeWrapper,
    ) -> bool {
        // This test layer is logically a single node (not a stack of several
        // nodes that apply transform, clipping, etc). We can consider the
        // top-level container node to be the same node that contains the
        // children.
        let parent_node = match parent_layer {
            Some(parent_layer) => parent_layer.container_node().unwrap(),
            None => self.mini_tree.root_node(),
        };

        layer.update(
            &mut self.mini_tree,
            overlay.layer_id(),
            parent_node,
            below_layer.and_then(|below| below.container_node()),
        )
    }

    fn destroy_layer(&mut self, layer: Box<MiniTreeNodeWrapper>) {
        self.mini_tree.remove_child(
            layer.parent_node().unwrap(),
            layer.container_node().unwrap(),
        );
    }

    fn commit_tree(&mut self) -> Result<(), TestError> {
        self.last_frame_commit_stats = self.mini_tree.commit();
        Ok(())
    }
}

/// The tree of the tests.
type TestCompositorTree =
    OsCompositorTreeBase<TestOverlayParams, MiniTreeNodeWrapper, TestError, TestBackend>;

/// The update modes that each `TEST_P` case runs with, in the order of the
/// `testing::ValuesIn` list.
const ALL_MODES: [UpdateMode; 3] = [
    UpdateMode::FromScratch,
    UpdateMode::IncrementalNoPatchSiblingsOptimization,
    UpdateMode::Incremental,
];

/// The fixture of the `TEST_P` cases (`OsCompositorTreeBaseTest`).
struct Fixture {
    mode: UpdateMode,
    tree: TestCompositorTree,
}

impl Fixture {
    fn new(mode: UpdateMode) -> Self {
        Self {
            mode,
            tree: TestCompositorTree::with_update_mode(mode, TestBackend::new()),
        }
    }

    /// Creates an overlay list from `layers`, passes it to the tree and
    /// compares the tree's incremental output with `layers`.
    ///
    /// - `layers` defines a tree where they are the children of an implicit
    ///   root layer.
    /// - `expected_num_layers_modified` is the expected number of layers
    ///   touched in the fully incremental mode. This function adjusts the
    ///   expectation for other modes.
    fn update_tree(&mut self, layers: &[Layer], expected_num_layers_modified: i32) {
        let prev_tree = self.tree.backend().mini_tree().root_node_to_dump();

        let overlays = overlays_from_root_layers(layers);

        // The generated overlay candidates help to understand the input tree.
        let candidates: Vec<String> = overlays.iter().map(TestOverlayParams::describe).collect();

        assert_eq!(
            self.tree.update_tree(&overlays),
            Ok(()),
            "mode {:?}, generated overlay candidates = {candidates:?}",
            self.mode
        );

        let actual_tree = self.tree.backend().mini_tree().root_node_to_dump();
        let expected_tree = mini_tree_from_root_layers(layers).root_node_to_dump();

        // The previous tree and the set of changes that happened help to
        // understand why.
        let commit_stats = self.tree.backend().last_frame_commit_stats();
        let trace = format!(
            "Incremental update info:\n\
             Prev tree: {prev_tree:?}\n\
             Changes from this update: {:?}\n\
             Layers directly touched: {:?}\n\
             Current tree: {actual_tree:?}",
            commit_stats.changes, commit_stats.nodes_touched_this_frame,
        );

        // The output tree should always be the same, regardless of how we
        // update.
        assert_eq!(actual_tree, expected_tree, "mode {:?}\n{trace}", self.mode);

        let modified = self.tree.num_layers_modified_last_frame_for_testing();
        match self.mode {
            UpdateMode::FromScratch => assert_eq!(
                modified as usize,
                overlays.len(),
                "mode {:?}\n{trace}",
                self.mode
            ),
            // We only really care about the fully optimized incremental case,
            // but if the patch optimization is causing us to touch more trees,
            // we should know about it.
            UpdateMode::IncrementalNoPatchSiblingsOptimization => assert!(
                modified >= expected_num_layers_modified,
                "mode {:?}: {modified} >= {expected_num_layers_modified}\n{trace}",
                self.mode
            ),
            UpdateMode::Incremental => assert_eq!(
                modified, expected_num_layers_modified,
                "mode {:?}\n{trace}",
                self.mode
            ),
        }
    }

    /// Same as `update_tree(layers, layers.len())`, where the count is the
    /// number of overlays. Expected to be called from the default empty state.
    fn initialize_tree(&mut self, layers: &[Layer]) {
        let count = overlays_from_root_layers(layers).len();
        self.update_tree(layers, i32::try_from(count).unwrap());
    }
}

/// Runs `test` once for each update mode, with a fresh tree.
fn for_each_mode(test: impl Fn(&mut Fixture)) {
    for mode in ALL_MODES {
        let mut fixture = Fixture::new(mode);
        test(&mut fixture);
    }
}

#[test]
fn mini_tree_test_empty_trees_are_equal() {
    let tree1 = MiniTree::new();
    let tree2 = MiniTree::new();
    assert_eq!(tree1.root_node_to_dump(), tree2.root_node_to_dump());
}

#[test]
fn mini_tree_test_simple_trees_are_equal() {
    let mut tree1 = MiniTree::new();
    {
        let node = tree1.create_node(test_id(1));
        tree1.add_child(tree1.root_node(), node, None);
        let node = tree1.create_node(test_id(2));
        tree1.add_child(tree1.root_node(), node, None);
    }

    let mut tree2 = MiniTree::new();
    {
        let node = tree2.create_node(test_id(1));
        tree2.add_child(tree2.root_node(), node, None);
        let node = tree2.create_node(test_id(2));
        tree2.add_child(tree2.root_node(), node, None);
    }

    assert_eq!(tree1.root_node_to_dump(), tree2.root_node_to_dump());
}

#[test]
fn mini_tree_test_simple_trees_with_different_structure_are_not_equal() {
    let mut tree1 = MiniTree::new();
    {
        let node = tree1.create_node(test_id(1));
        tree1.add_child(tree1.root_node(), node, None);
        let node = tree1.create_node(test_id(2));
        tree1.add_child(tree1.root_node(), node, None);
    }

    let mut tree2 = MiniTree::new();
    {
        let node = tree2.create_node(test_id(1));
        tree2.add_child(tree2.root_node(), node, None);
    }

    assert_ne!(tree1.root_node_to_dump(), tree2.root_node_to_dump());
}

#[test]
fn mini_tree_test_simple_trees_with_same_structure_but_different_content_are_not_equal() {
    let mut tree1 = MiniTree::new();
    {
        let node = tree1.create_node(test_id(1));
        tree1.add_child(tree1.root_node(), node, None);
        let node = tree1.create_node(test_id(2));
        tree1.add_child(tree1.root_node(), node, None);
    }

    let mut tree2 = MiniTree::new();
    {
        let node = tree2.create_node(test_id(1));
        tree2.add_child(tree2.root_node(), node, None);
        let node = tree2.create_node(test_id(3));
        tree2.add_child(tree2.root_node(), node, None);
    }

    assert_ne!(tree1.root_node_to_dump(), tree2.root_node_to_dump());
}

#[test]
fn commit_empty() {
    for_each_mode(|t| t.update_tree(&[], 0));
}

#[test]
fn insert_one_into_empty() {
    for_each_mode(|t| t.update_tree(&[leaf(1)], 1));
}

#[test]
fn layer_not_reused() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1)]);

        // We expect layer 1 to be removed (and destroyed) and a new layer 2
        // added.
        t.update_tree(&[leaf(2)], 2);
    });
}

#[test]
fn delete_one() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1)]);
        t.update_tree(&[], 1);
    });
}

#[test]
fn delete_one_and_re_add_it() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1)]);
        t.update_tree(&[], 1);
        t.update_tree(&[leaf(1)], 1);
    });
}

#[test]
fn delete_two() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2)]);
        t.update_tree(&[], 2);
    });
}

#[test]
fn delete_layer() {
    for_each_mode(|t| {
        t.initialize_tree(&[Layer::new(1, vec![leaf(2)])]);
        t.update_tree(&[], 2);
    });
}

#[test]
fn insert_two_into_empty() {
    for_each_mode(|t| t.update_tree(&[leaf(1), leaf(2)], 2));
}

#[test]
fn insert_layer_into_empty() {
    for_each_mode(|t| t.update_tree(&[Layer::new(1, vec![leaf(2)])], 2));
}

#[test]
fn switch_order_of_two() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2)]);
        t.update_tree(&[leaf(2), leaf(1)], 1);
    });
}

#[test]
fn three_swap_first_two() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);

        // Swap index 0 and 1.
        t.update_tree(&[leaf(2), leaf(1), leaf(3)], 1);
    });
}

#[test]
fn three_swap_last_two() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);

        // Swap index 1 and 2.
        t.update_tree(&[leaf(1), leaf(3), leaf(2)], 1);
    });
}

#[test]
fn three_swap_outer() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);

        // Swap index 0 and 2. This requires touching two layers.
        t.update_tree(&[leaf(3), leaf(2), leaf(1)], 2);
    });
}

#[test]
fn three_rotate_to_below() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[leaf(3), leaf(1), leaf(2)], 1);
    });
}

#[test]
fn three_rotate_to_above() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);

        // This requires touching two layers, due to the fact we walk the tree
        // in overlay candidate order.
        t.update_tree(&[leaf(2), leaf(3), leaf(1)], 2);
    });
}

#[test]
fn move_child_to_sibling_of_parent() {
    for_each_mode(|t| {
        t.initialize_tree(&[Layer::new(1, vec![leaf(3)]), leaf(2)]);
        t.update_tree(&[leaf(1), leaf(2), leaf(3)], 1);
    });
}

#[test]
fn move_multiple_siblings_to_new_parent() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[Layer::new(1, vec![leaf(2), leaf(3)])], 2);
    });
}

#[test]
fn reparent_siblings_to_chain() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[Layer::new(1, vec![Layer::new(2, vec![leaf(3)])])], 2);
    });
}

#[test]
fn reparent_layer() {
    for_each_mode(|t| {
        t.initialize_tree(&[Layer::new(1, vec![Layer::new(3, vec![leaf(2)])])]);

        // We move layer 3 while layer 2 is a child of it. Layer 2 does not need
        // to be updated in this case.
        t.update_tree(&[Layer::new(3, vec![leaf(2)]), leaf(1)], 1);
    });
}

#[test]
fn remove_and_add_at_start() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[leaf(10), leaf(2), leaf(3)], 2);
    });
}

#[test]
fn remove_and_add_at_middle() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[leaf(1), leaf(10), leaf(3)], 2);
    });
}

#[test]
fn remove_and_add_at_end() {
    for_each_mode(|t| {
        t.initialize_tree(&[leaf(1), leaf(2), leaf(3)]);
        t.update_tree(&[leaf(1), leaf(2), leaf(10)], 2);
    });
}

/// `OsCompositorTreeBaseTestInvalidInput.NeedsExplicitLayerId`: this CHECK is
/// not in the expensive validation, so it is ported. The other four invalid
/// input tests are not, see the module documentation.
#[test]
#[should_panic(expected = "Overlay must have non-default layer ID.")]
fn needs_explicit_layer_id() {
    let mut tree =
        TestCompositorTree::with_update_mode(UpdateMode::Incremental, TestBackend::new());
    let overlays = vec![TestOverlayParams {
        z_order: 1,
        ..Default::default()
    }];

    let _ = tree.update_tree(&overlays);
}

/// The commit tests use the `MockTestCompositorTree`: the backend of the test
/// tree, with a `CommitTree` that counts its calls and returns the results
/// that are queued for it. A call with no queued result fails, as a gmock mock
/// does with no expectation.
struct MockBackend {
    inner: TestBackend,
    commit_results: VecDeque<Result<(), TestError>>,
    commit_calls: usize,
}

impl MockBackend {
    fn new(commit_results: Vec<Result<(), TestError>>) -> Self {
        Self {
            inner: TestBackend::new(),
            commit_results: commit_results.into(),
            commit_calls: 0,
        }
    }
}

impl OsCompositorTreeBackend<TestOverlayParams, MiniTreeNodeWrapper, TestError> for MockBackend {
    fn update_layer(
        &mut self,
        overlay: &TestOverlayParams,
        parent_layer: Option<&MiniTreeNodeWrapper>,
        below_layer: Option<&MiniTreeNodeWrapper>,
        layer: &mut MiniTreeNodeWrapper,
    ) -> bool {
        self.inner
            .update_layer(overlay, parent_layer, below_layer, layer)
    }

    fn destroy_layer(&mut self, layer: Box<MiniTreeNodeWrapper>) {
        self.inner.destroy_layer(layer);
    }

    fn commit_tree(&mut self) -> Result<(), TestError> {
        self.commit_calls += 1;
        self.commit_results
            .pop_front()
            .expect("unexpected call of CommitTree")
    }
}

type MockTestCompositorTree =
    OsCompositorTreeBase<TestOverlayParams, MiniTreeNodeWrapper, TestError, MockBackend>;

/// The tree of the commit tests: it uses [`UpdateMode::Incremental`].
fn mock_tree(commit_results: Vec<Result<(), TestError>>) -> MockTestCompositorTree {
    MockTestCompositorTree::with_update_mode(
        UpdateMode::Incremental,
        MockBackend::new(commit_results),
    )
}

#[test]
fn no_updates_skip_commit() {
    let mut tree = mock_tree(vec![]);
    assert_eq!(tree.update_tree(&[]), Ok(()));
    assert_eq!(tree.backend().commit_calls, 0);
}

#[test]
fn commit() {
    let mut tree = mock_tree(vec![Ok(())]);
    let overlays = overlays_from_root_layers(&[leaf(1)]);
    assert_eq!(tree.update_tree(&overlays), Ok(()));
    assert_eq!(tree.backend().commit_calls, 1);
    assert!(tree.backend().commit_results.is_empty());
}

#[test]
fn no_updates_on_subsequent_frame_skip_commit() {
    let mut tree = mock_tree(vec![Ok(())]);
    {
        let overlays = overlays_from_root_layers(&[leaf(1)]);
        assert_eq!(tree.update_tree(&overlays), Ok(()));
    }
    assert_eq!(tree.backend().commit_calls, 1);

    {
        let overlays = overlays_from_root_layers(&[leaf(1)]);
        assert_eq!(tree.update_tree(&overlays), Ok(()));
    }
    assert_eq!(tree.backend().commit_calls, 1);
}

#[test]
fn failed_commit() {
    let mut tree = mock_tree(vec![Err(())]);
    let overlays = overlays_from_root_layers(&[leaf(1)]);
    assert_eq!(tree.update_tree(&overlays), Err(()));
    assert_eq!(tree.backend().commit_calls, 1);
}

/// Not in the C++ tests: `UpdateTree` records the number of modified layers
/// of each frame, and the test checks the samples.
#[test]
fn records_num_layers_modified() {
    let histograms = Histograms::default();
    let mut tree =
        TestCompositorTree::with_update_mode(UpdateMode::Incremental, TestBackend::new())
            .with_histograms(histograms.clone());

    assert_eq!(
        tree.update_tree(&overlays_from_root_layers(&[leaf(1)])),
        Ok(())
    );
    assert_eq!(
        tree.update_tree(&overlays_from_root_layers(&[leaf(1)])),
        Ok(())
    );

    assert_eq!(
        histograms.samples(NUM_LAYERS_MODIFIED_HISTOGRAM),
        vec![1, 0]
    );
    assert_eq!(tree.num_layers_modified_last_frame_for_testing(), 0);
}
