// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/models/tree_model.{h,cc}`.
//!
//! A node is a shared handle, [`TreeModelNode`], because the C++ hands out raw
//! pointers to nodes that stay valid while the node is in the tree. Children
//! are owned by their parent, and the parent link is a `Weak`, so the tree
//! does not form a reference cycle.
//!
//! Titles are `String`, not UTF-16: a `String` cannot hold an unpaired
//! surrogate, which a `std::u16string` title can.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

struct NodeData {
    title: String,
    placeholder_accessible_title: String,
    parent: Option<Weak<RefCell<NodeData>>>,
    owned_by_model: bool,
    children: Vec<TreeModelNode>,
}

/// A node of a [`TreeModel`]. Clones refer to the same node.
#[derive(Clone)]
pub struct TreeModelNode(Rc<RefCell<NodeData>>);

impl TreeModelNode {
    /// Creates a node with an empty title.
    pub fn new() -> Self {
        Self::with_title("")
    }

    /// Creates a node with `title`.
    pub fn with_title(title: impl Into<String>) -> Self {
        TreeModelNode(Rc::new(RefCell::new(NodeData {
            title: title.into(),
            placeholder_accessible_title: String::new(),
            parent: None,
            owned_by_model: false,
            children: Vec::new(),
        })))
    }

    /// Returns true if `other` is the same node.
    pub fn same_node(&self, other: &TreeModelNode) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Adds `node` as child number `index` of this node, and returns it.
    ///
    /// # Panics
    ///
    /// Panics if this node is in a model, or if the insertion is not valid
    /// (see `insert_child`).
    pub fn add(&self, node: TreeModelNode, index: usize) -> TreeModelNode {
        self.add_impl(node.clone(), index);
        node
    }

    /// Adds `node` as the last child of this node, and returns it.
    ///
    /// # Panics
    ///
    /// Same as [`TreeModelNode::add`].
    pub fn add_last(&self, node: TreeModelNode) -> TreeModelNode {
        let index = self.0.borrow().children.len();
        self.add(node, index)
    }

    /// Returns the parent, or `None` for a root.
    pub fn parent(&self) -> Option<TreeModelNode> {
        self.0
            .borrow()
            .parent
            .as_ref()
            .and_then(Weak::upgrade)
            .map(TreeModelNode)
    }

    /// Returns the children, in order.
    pub fn children(&self) -> Vec<TreeModelNode> {
        self.0.borrow().children.clone()
    }

    /// Returns the index of `node` among the children of this node.
    pub fn get_index_of(&self, node: &TreeModelNode) -> Option<usize> {
        self.0
            .borrow()
            .children
            .iter()
            .position(|child| child.same_node(node))
    }

    /// Returns the title.
    pub fn title(&self) -> String {
        self.0.borrow().title.clone()
    }

    /// Returns the title, or the placeholder accessible title if the title is
    /// empty.
    pub fn accessible_title(&self) -> String {
        let data = self.0.borrow();
        if data.title.is_empty() {
            data.placeholder_accessible_title.clone()
        } else {
            data.title.clone()
        }
    }

    /// Sets the title that screen readers use when the title is empty.
    ///
    /// # Panics
    ///
    /// Panics if the root of this node's tree is owned by a model.
    pub fn set_placeholder_accessible_title(
        &self,
        placeholder_accessible_title: impl Into<String>,
    ) {
        assert!(
            !self.root_ancestor().0.borrow().owned_by_model,
            "CHECK(!GetRootAncestor()->owned_by_model_)"
        );
        self.0.borrow_mut().placeholder_accessible_title = placeholder_accessible_title.into();
    }

    fn root_ancestor(&self) -> TreeModelNode {
        let mut node = self.clone();
        while let Some(parent) = node.parent() {
            node = parent;
        }
        node
    }

    fn add_impl(&self, node: TreeModelNode, index: usize) {
        assert!(
            !self.root_ancestor().0.borrow().owned_by_model,
            "CHECK(!GetRootAncestor()->owned_by_model_)"
        );
        self.insert_child(node, index);
    }

    fn insert_child(&self, node: TreeModelNode, index: usize) {
        assert!(
            index <= self.0.borrow().children.len(),
            "CHECK_LE(index, children_.size())"
        );
        {
            let child = node.0.borrow();
            assert!(child.parent.is_none(), "CHECK(!node->parent_)");
            assert!(!child.owned_by_model, "CHECK(!node->owned_by_model_)");
        }
        assert!(
            !self.root_ancestor().same_node(&node),
            "CHECK_NE(GetRootAncestor(), node.get())"
        );
        node.0.borrow_mut().parent = Some(Rc::downgrade(&self.0));
        self.0.borrow_mut().children.insert(index, node);
    }

    fn remove_child(&self, index: usize) -> TreeModelNode {
        assert!(
            index < self.0.borrow().children.len(),
            "CHECK_LT(index, children_.size())"
        );
        let child = self.0.borrow_mut().children.remove(index);
        child.0.borrow_mut().parent = None;
        child
    }
}

impl Default for TreeModelNode {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for NodeData {
    fn drop(&mut self) {
        // Children no longer have a parent once this node is gone.
        for child in &self.children {
            child.0.borrow_mut().parent = None;
        }
    }
}

/// Receives changes of a [`TreeModel`].
pub trait TreeModelObserver {
    /// A node was added under `parent` at `index`.
    fn tree_node_added(&mut self, _model: &TreeModel, _parent: &TreeModelNode, _index: usize) {}

    /// The child at `index` was removed from `parent`.
    fn tree_node_removed(&mut self, _model: &TreeModel, _parent: &TreeModelNode, _index: usize) {}

    /// The title of `node` changed.
    fn tree_node_changed(&mut self, _model: &TreeModel, _node: &TreeModelNode) {}
}

/// A tree of nodes that notifies its observers about changes.
pub struct TreeModel {
    observers: Vec<Weak<RefCell<dyn TreeModelObserver>>>,
    root: TreeModelNode,
}

impl TreeModel {
    /// Creates a model with `root` as its root node.
    ///
    /// # Panics
    ///
    /// Panics if `root` has a parent or is already owned by a model.
    pub fn new(root: TreeModelNode) -> Self {
        {
            let mut data = root.0.borrow_mut();
            assert!(data.parent.is_none(), "CHECK(!root_->parent_)");
            assert!(!data.owned_by_model, "CHECK(!root_->owned_by_model_)");
            data.owned_by_model = true;
        }
        TreeModel {
            observers: Vec::new(),
            root,
        }
    }

    /// Returns the root node.
    pub fn root(&self) -> TreeModelNode {
        self.root.clone()
    }

    /// Adds `node` under `parent` at `index`, and notifies the observers.
    ///
    /// # Panics
    ///
    /// Panics if `parent` is not in this model, or if the insertion is not
    /// valid.
    pub fn add(
        &mut self,
        parent: &TreeModelNode,
        node: TreeModelNode,
        index: usize,
    ) -> TreeModelNode {
        self.add_impl(parent, node.clone(), Some(index));
        node
    }

    /// Adds `node` as the last child of `parent`, and notifies the observers.
    ///
    /// # Panics
    ///
    /// Same as [`TreeModel::add`].
    pub fn add_last(&mut self, parent: &TreeModelNode, node: TreeModelNode) -> TreeModelNode {
        self.add_impl(parent, node.clone(), None);
        node
    }

    /// Removes `node` from its parent, and notifies the observers. The node is
    /// returned, no longer in the tree.
    ///
    /// # Panics
    ///
    /// Panics if `node` has no parent, or if it is not in this model.
    pub fn remove(&mut self, node: &TreeModelNode) -> TreeModelNode {
        let Some(parent) = node.parent() else {
            panic!("CHECK(parent)");
        };
        assert!(
            parent.root_ancestor().same_node(&self.root),
            "CHECK_EQ(parent->GetRootAncestor(), root_)"
        );
        let Some(index) = parent.get_index_of(node) else {
            panic!("the node is not a child of its parent");
        };
        let owned_node = parent.remove_child(index);
        self.notify(|observer, model| observer.tree_node_removed(model, &parent, index));
        owned_node
    }

    /// Adds an observer. The model does not keep the observer alive.
    pub fn add_observer(&mut self, observer: &Rc<RefCell<dyn TreeModelObserver>>) {
        self.observers.push(Rc::downgrade(observer));
    }

    /// Removes an observer.
    pub fn remove_observer(&mut self, observer: &Rc<RefCell<dyn TreeModelObserver>>) {
        let target = Rc::downgrade(observer);
        self.observers.retain(|existing| !existing.ptr_eq(&target));
    }

    /// Sets the title of `node` and notifies the observers.
    ///
    /// # Panics
    ///
    /// Panics if `node` is not in this model.
    pub fn set_title(&mut self, node: &TreeModelNode, title: impl Into<String>) {
        assert!(
            node.root_ancestor().same_node(&self.root),
            "CHECK_EQ(node->GetRootAncestor(), root_)"
        );
        node.0.borrow_mut().title = title.into();
        self.notify(|observer, model| observer.tree_node_changed(model, node));
    }

    fn add_impl(&mut self, parent: &TreeModelNode, node: TreeModelNode, index: Option<usize>) {
        assert!(
            parent.root_ancestor().same_node(&self.root),
            "CHECK_EQ(parent->GetRootAncestor(), root_)"
        );
        let insert_index = index.unwrap_or_else(|| parent.0.borrow().children.len());
        parent.insert_child(node, insert_index);
        self.notify(|observer, model| observer.tree_node_added(model, parent, insert_index));
    }

    /// Calls `f` on every live observer. The list is copied first, so an
    /// observer may add or remove observers.
    fn notify(&self, mut f: impl FnMut(&mut dyn TreeModelObserver, &TreeModel)) {
        let observers: Vec<_> = self.observers.iter().filter_map(Weak::upgrade).collect();
        for observer in observers {
            f(&mut *observer.borrow_mut(), self);
        }
    }
}

impl Drop for TreeModel {
    fn drop(&mut self) {
        self.root.0.borrow_mut().owned_by_model = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Counter {
        added: usize,
        removed: usize,
        changed: usize,
    }

    impl Counter {
        fn state_and_clear(&mut self) -> String {
            let result = format!(
                "added={} removed={} changed={}",
                self.added, self.removed, self.changed
            );
            self.added = 0;
            self.removed = 0;
            self.changed = 0;
            result
        }
    }

    impl TreeModelObserver for Counter {
        fn tree_node_added(&mut self, _model: &TreeModel, _parent: &TreeModelNode, _index: usize) {
            self.added += 1;
        }
        fn tree_node_removed(
            &mut self,
            _model: &TreeModel,
            _parent: &TreeModelNode,
            _index: usize,
        ) {
            self.removed += 1;
        }
        fn tree_node_changed(&mut self, _model: &TreeModel, _node: &TreeModelNode) {
            self.changed += 1;
        }
    }

    fn observe(model: &mut TreeModel) -> Rc<RefCell<Counter>> {
        let counter = Rc::new(RefCell::new(Counter::default()));
        let observer: Rc<RefCell<dyn TreeModelObserver>> = counter.clone();
        model.add_observer(&observer);
        counter
    }

    // The tree looks like this:
    // root
    // +-- child1
    //     +-- foo1
    //     +-- foo2
    // +-- child2
    #[test]
    fn add_node() {
        let mut model = TreeModel::new(TreeModelNode::new());
        let root = model.root();
        let counter = observe(&mut model);
        let child1 = model.add(&root, TreeModelNode::new(), 0);
        assert_eq!(
            counter.borrow_mut().state_and_clear(),
            "added=1 removed=0 changed=0"
        );
        for i in 0..2 {
            model.add(&child1, TreeModelNode::new(), i);
        }
        let child2 = model.add(&root, TreeModelNode::new(), 1);
        assert_eq!(
            counter.borrow_mut().state_and_clear(),
            "added=3 removed=0 changed=0"
        );
        assert_eq!(root.children().len(), 2);
        assert_eq!(child1.children().len(), 2);
        assert_eq!(child2.children().len(), 0);
    }

    #[test]
    fn remove_node() {
        let root_node = TreeModelNode::new();
        let child1 = root_node.add(TreeModelNode::new(), 0);
        let mut model = TreeModel::new(root_node);
        let root = model.root();
        let counter = observe(&mut model);
        assert!(!root.children().is_empty());
        // Now remove |child1| from |root| and release the memory.
        drop(model.remove(&child1));
        assert_eq!(
            counter.borrow_mut().state_and_clear(),
            "added=0 removed=1 changed=0"
        );
        assert!(root.children().is_empty());
    }

    // The tree looks like this:
    // root
    // +-- child1
    //     +-- foo1
    // +-- child2
    #[test]
    fn get_index_of() {
        let root = TreeModelNode::new();
        let child1 = root.add(TreeModelNode::new(), 0);
        let child2 = root.add(TreeModelNode::new(), 1);
        let foo1 = child1.add(TreeModelNode::new(), 0);
        assert_eq!(root.get_index_of(&root), None);
        assert_eq!(root.get_index_of(&child1), Some(0));
        assert_eq!(root.get_index_of(&child2), Some(1));
        assert_eq!(root.get_index_of(&foo1), None);
        assert_eq!(child1.get_index_of(&root), None);
        assert_eq!(child1.get_index_of(&child1), None);
        assert_eq!(child1.get_index_of(&child2), None);
        assert_eq!(child1.get_index_of(&foo1), Some(0));
        assert_eq!(child2.get_index_of(&root), None);
        assert_eq!(child2.get_index_of(&child2), None);
        assert_eq!(child2.get_index_of(&child1), None);
        assert_eq!(child2.get_index_of(&foo1), None);
    }

    #[test]
    fn set_title() {
        let mut model = TreeModel::new(TreeModelNode::with_title("root"));
        let root = model.root();
        let counter = observe(&mut model);
        model.set_title(&root, "root2");
        assert_eq!(
            counter.borrow_mut().state_and_clear(),
            "added=0 removed=0 changed=1"
        );
        assert_eq!(root.title(), "root2");
    }

    #[test]
    fn basic_operations() {
        let mut model = TreeModel::new(TreeModelNode::new());
        let root = model.root();
        assert_eq!(root.children().len(), 0);
        let child1 = model.add_last(&root, TreeModelNode::new());
        assert_eq!(root.children().len(), 1);
        assert!(child1
            .parent()
            .is_some_and(|parent| parent.same_node(&root)));
        let child2 = model.add_last(&root, TreeModelNode::new());
        assert_eq!(root.children().len(), 2);
        assert!(child1
            .parent()
            .is_some_and(|p| child2.parent().is_some_and(|q| p.same_node(&q))));
        let _c2 = model.remove(&child2);
        assert_eq!(root.children().len(), 1);
        assert!(child2.parent().is_none());
        let _c1 = model.remove(&child1);
        assert_eq!(root.children().len(), 0);
    }

    #[test]
    fn placeholder_accessible_title() {
        let root_node = TreeModelNode::new();
        root_node.set_placeholder_accessible_title("unnamed");
        let mut model = TreeModel::new(root_node);
        let root = model.root();
        assert_eq!(root.title(), "");
        assert_eq!(root.accessible_title(), "unnamed");
        model.set_title(&root, "named");
        assert_eq!(root.accessible_title(), "named");
        model.set_title(&root, "");
        assert_eq!(root.accessible_title(), "unnamed");
    }

    #[test]
    fn observer_can_be_removed() {
        let mut model = TreeModel::new(TreeModelNode::new());
        let root = model.root();
        let counter = Rc::new(RefCell::new(Counter::default()));
        let observer: Rc<RefCell<dyn TreeModelObserver>> = counter.clone();
        model.add_observer(&observer);
        model.add_last(&root, TreeModelNode::new());
        model.remove_observer(&observer);
        model.add_last(&root, TreeModelNode::new());
        assert_eq!(
            counter.borrow_mut().state_and_clear(),
            "added=1 removed=0 changed=0"
        );
    }

    #[test]
    #[should_panic(expected = "CHECK(!GetRootAncestor()->owned_by_model_)")]
    fn add_directly_to_model_owned_tree_panics() {
        let model = TreeModel::new(TreeModelNode::with_title("a"));
        model.root().add_last(TreeModelNode::with_title("direct"));
    }

    #[test]
    #[should_panic(expected = "CHECK(!GetRootAncestor()->owned_by_model_)")]
    fn set_placeholder_on_model_owned_root_panics() {
        let model = TreeModel::new(TreeModelNode::with_title("a"));
        model.root().set_placeholder_accessible_title("placeholder");
    }

    #[test]
    #[should_panic(expected = "CHECK(parent)")]
    fn remove_root_panics() {
        let mut model = TreeModel::new(TreeModelNode::with_title("a"));
        let root = model.root();
        model.remove(&root);
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ(parent->GetRootAncestor(), root_)")]
    fn add_to_wrong_model_panics() {
        let mut model_a = TreeModel::new(TreeModelNode::with_title("a"));
        let mut model_b = TreeModel::new(TreeModelNode::with_title("b"));
        let root_b = model_b.root();
        let child_b = model_b.add_last(&root_b, TreeModelNode::with_title("b1"));
        model_a.add_last(&child_b, TreeModelNode::with_title("wrong_model"));
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ(parent->GetRootAncestor(), root_)")]
    fn remove_from_wrong_model_panics() {
        let mut model_a = TreeModel::new(TreeModelNode::with_title("a"));
        let mut model_b = TreeModel::new(TreeModelNode::with_title("b"));
        let root_b = model_b.root();
        let child_b = model_b.add_last(&root_b, TreeModelNode::with_title("b1"));
        model_a.remove(&child_b);
    }

    #[test]
    #[should_panic(expected = "CHECK_EQ(node->GetRootAncestor(), root_)")]
    fn set_title_in_wrong_model_panics() {
        let mut model_a = TreeModel::new(TreeModelNode::with_title("a"));
        let mut model_b = TreeModel::new(TreeModelNode::with_title("b"));
        let root_b = model_b.root();
        let child_b = model_b.add_last(&root_b, TreeModelNode::with_title("b1"));
        model_a.set_title(&child_b, "wrong_model");
    }
}
