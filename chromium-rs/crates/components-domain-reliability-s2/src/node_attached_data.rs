// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/performance_manager/public/graph/node_attached_data.h.
//!
//! The C++ map of data on a node (`NodeAttachedDataMapHelper`, defined in a
//! file that is not in this crate) is the trait [`NodeAttachedDataStore`]. The
//! node implements it. The data is `Rc`, because the C++ returns a raw pointer
//! that several holders can use: data that changes after it is attached needs
//! interior mutability.

use std::any::{Any, TypeId};
use std::rc::Rc;

/// `NodeAttachedData`: data that an observer attaches to a graph node.
pub trait NodeAttachedData: Any {
    /// `GetKey`. The key is unique per type of data, and `TypeId::of` the data
    /// type is used for it.
    fn get_key(&self) -> TypeId;
}

/// The storage of attached data on a node: `NodeAttachedDataMapHelper`.
pub trait NodeAttachedDataStore {
    /// `AttachInMap`. Only called when `get_from_map` finds no data for the key.
    fn attach_in_map(&self, data: Rc<dyn NodeAttachedData>);

    /// `GetFromMap`: the data with `key`, or `None`.
    fn get_from_map(&self, key: TypeId) -> Option<Rc<dyn NodeAttachedData>>;

    /// `DetachFromMap`: removes the data with `key`. Returns `None` if there
    /// was none.
    fn detach_from_map(&self, key: TypeId) -> Option<Rc<dyn NodeAttachedData>>;
}

/// `NodeAttachedDataImpl<UserDataType>`. Implement it for a data type, and
/// implement `NodeAttachedData` with `get_key` returning
/// `TypeId::of::<Self>()`.
pub trait NodeAttachedDataImpl<N: NodeAttachedDataStore + ?Sized>:
    NodeAttachedData + Sized
{
    /// The constructor of the form `UserDataType(const NodeType* node)`.
    fn new_for_node(node: &N) -> Self;

    /// `UserDataKey`: the key of this data type.
    fn user_data_key() -> TypeId {
        TypeId::of::<Self>()
    }

    /// `GetOrCreate`: the data for `node`, created and attached if it does not
    /// exist yet.
    fn get_or_create(node: &N) -> Rc<Self> {
        if let Some(data) = Self::get(node) {
            return data;
        }
        let data = Rc::new(Self::new_for_node(node));
        node.attach_in_map(Rc::clone(&data) as Rc<dyn NodeAttachedData>);
        data
    }

    /// `Get`: the data for `node`, or `None` if it does not exist.
    fn get(node: &N) -> Option<Rc<Self>> {
        let data = node.get_from_map(Self::user_data_key())?;
        debug_assert_eq!(data.get_key(), Self::user_data_key());
        let any: Rc<dyn Any> = data;
        any.downcast::<Self>().ok()
    }

    /// `Destroy`: removes the data for `node`. Returns true if there was data.
    fn destroy(node: &N) -> bool {
        node.detach_from_map(Self::user_data_key()).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    /// A node with its own storage of attached data.
    struct TestNode {
        id: u32,
        data: RefCell<BTreeMap<TypeId, Rc<dyn NodeAttachedData>>>,
    }

    impl TestNode {
        fn new(id: u32) -> Self {
            Self {
                id,
                data: RefCell::new(BTreeMap::new()),
            }
        }
    }

    impl NodeAttachedDataStore for TestNode {
        fn attach_in_map(&self, data: Rc<dyn NodeAttachedData>) {
            let key = data.get_key();
            let previous = self.data.borrow_mut().insert(key, data);
            assert!(previous.is_none(), "data is already attached");
        }

        fn get_from_map(&self, key: TypeId) -> Option<Rc<dyn NodeAttachedData>> {
            self.data.borrow().get(&key).cloned()
        }

        fn detach_from_map(&self, key: TypeId) -> Option<Rc<dyn NodeAttachedData>> {
            self.data.borrow_mut().remove(&key)
        }
    }

    struct Counter {
        node_id: u32,
        count: Cell<u32>,
    }

    impl NodeAttachedData for Counter {
        fn get_key(&self) -> TypeId {
            TypeId::of::<Self>()
        }
    }

    impl NodeAttachedDataImpl<TestNode> for Counter {
        fn new_for_node(node: &TestNode) -> Self {
            Self {
                node_id: node.id,
                count: Cell::new(0),
            }
        }
    }

    struct Other;

    impl NodeAttachedData for Other {
        fn get_key(&self) -> TypeId {
            TypeId::of::<Self>()
        }
    }

    impl NodeAttachedDataImpl<TestNode> for Other {
        fn new_for_node(_node: &TestNode) -> Self {
            Other
        }
    }

    #[test]
    fn get_before_creation_is_none() {
        let node = TestNode::new(1);
        assert!(Counter::get(&node).is_none());
    }

    #[test]
    fn get_or_create_creates_once() {
        let node = TestNode::new(7);
        let first = Counter::get_or_create(&node);
        assert_eq!(first.node_id, 7);
        first.count.set(first.count.get() + 1);

        let second = Counter::get_or_create(&node);
        assert!(Rc::ptr_eq(&first, &second));
        assert_eq!(second.count.get(), 1);
        let got = Counter::get(&node).expect("data exists");
        assert!(Rc::ptr_eq(&first, &got));
    }

    #[test]
    fn destroy_reports_whether_data_existed() {
        let node = TestNode::new(2);
        assert!(!Counter::destroy(&node));
        let _ = Counter::get_or_create(&node);
        assert!(Counter::destroy(&node));
        assert!(!Counter::destroy(&node));
        assert!(Counter::get(&node).is_none());
    }

    #[test]
    fn keys_differ_per_type() {
        let counter_key = <Counter as NodeAttachedDataImpl<TestNode>>::user_data_key();
        let other_key = <Other as NodeAttachedDataImpl<TestNode>>::user_data_key();
        assert_ne!(counter_key, other_key);
        assert_eq!(counter_key, TypeId::of::<Counter>());
    }

    #[test]
    fn data_types_are_kept_apart() {
        let node = TestNode::new(3);
        let counter = Counter::get_or_create(&node);
        let _other = Other::get_or_create(&node);
        assert!(Counter::get(&node).is_some_and(|c| Rc::ptr_eq(&c, &counter)));
        assert!(Other::destroy(&node));
        assert!(Counter::get(&node).is_some());
    }
}
