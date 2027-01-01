// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/performance_manager/graph/node_inline_data.h`.
//!
//! C++ defines the storage of each node type at compile time, from a list of
//! types in `SupportsNodeInlineData<Ts...>`. Here a node holds one
//! [`NodeInlineDataStore`], and any [`NodeInlineData`] type can be stored in
//! it. The list of permitted types is not checked by the compiler.

use std::any::{Any, TypeId};
use std::collections::HashMap;

use crate::node_inline_data_impl::Storage;

/// A type of data that can be attached to a node. `SPARSE` is the C++
/// `SparseNodeInlineData<T>` base, which stores the value boxed.
pub trait NodeInlineData: Sized + 'static {
    /// True for `SparseNodeInlineData<T>`, false for `NodeInlineData<T>`.
    const SPARSE: bool = false;

    /// `Exists()`: true if an instance of `Self` is attached to `node`.
    fn exists<N: SupportsNodeInlineData + ?Sized>(node: &N) -> bool {
        node.node_inline_data().node_data_exists::<Self>()
    }

    /// `Get()`: the instance attached to `node`. Panics if it does not exist.
    fn get<N: SupportsNodeInlineData + ?Sized>(node: &N) -> &Self {
        node.node_inline_data().get_node_data::<Self>()
    }

    /// `Get()` for a mutable reference. Panics if it does not exist.
    fn get_mut<N: SupportsNodeInlineData + ?Sized>(node: &mut N) -> &mut Self {
        node.node_inline_data_mut().get_node_data_mut::<Self>()
    }

    /// `Create(args...)`: attaches `value` to `node`. Panics if it exists.
    /// C++ passes the constructor arguments. Here the caller builds the value.
    fn create<N: SupportsNodeInlineData + ?Sized>(node: &mut N, value: Self) -> &mut Self {
        node.node_inline_data_mut().create_node_data::<Self>(value)
    }

    /// `Destroy()`: detaches the instance from `node`. Panics if it does not
    /// exist.
    fn destroy<N: SupportsNodeInlineData + ?Sized>(node: &mut N) {
        node.node_inline_data_mut().destroy_node_data::<Self>();
    }
}

/// Implemented by node classes, which keep a [`NodeInlineDataStore`] and
/// return it. `SupportsNodeInlineData<Ts...>` in C++.
pub trait SupportsNodeInlineData {
    fn node_inline_data(&self) -> &NodeInlineDataStore;
    fn node_inline_data_mut(&mut self) -> &mut NodeInlineDataStore;
}

/// The data attached to one node, at most one instance per type.
#[derive(Default)]
pub struct NodeInlineDataStore {
    storage: HashMap<TypeId, Box<dyn Any>>,
}

impl NodeInlineDataStore {
    fn storage<T: NodeInlineData>(&self) -> Option<&Storage<T>> {
        self.storage
            .get(&TypeId::of::<T>())
            .and_then(|storage| storage.downcast_ref::<Storage<T>>())
    }

    fn storage_mut<T: NodeInlineData>(&mut self) -> Option<&mut Storage<T>> {
        self.storage
            .get_mut(&TypeId::of::<T>())
            .and_then(|storage| storage.downcast_mut::<Storage<T>>())
    }

    /// `NodeDataExists()`.
    pub fn node_data_exists<T: NodeInlineData>(&self) -> bool {
        self.storage::<T>().is_some_and(Storage::exists)
    }

    /// `GetNodeData()`. Panics if the instance does not exist.
    pub fn get_node_data<T: NodeInlineData>(&self) -> &T {
        match self.storage::<T>() {
            Some(storage) => storage.get(),
            None => panic!("NodeInlineData does not exist"),
        }
    }

    /// `GetNodeData()` for a mutable reference. Panics if it does not exist.
    pub fn get_node_data_mut<T: NodeInlineData>(&mut self) -> &mut T {
        match self.storage_mut::<T>() {
            Some(storage) => storage.get_mut(),
            None => panic!("NodeInlineData does not exist"),
        }
    }

    /// `CreateNodeData(args...)`. Panics if the instance already exists.
    pub fn create_node_data<T: NodeInlineData>(&mut self, value: T) -> &mut T {
        let entry = self
            .storage
            .entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Storage::<T>::new(T::SPARSE)));
        match entry.downcast_mut::<Storage<T>>() {
            Some(storage) => storage.create(value),
            None => panic!("NodeInlineData storage has the wrong type"),
        }
    }

    /// `DestroyNodeData()`. Panics if the instance does not exist.
    pub fn destroy_node_data<T: NodeInlineData>(&mut self) {
        match self.storage_mut::<T>() {
            Some(storage) => storage.destroy(),
            None => panic!("NodeInlineData does not exist"),
        }
    }

    /// `DestroyNodeInlineDataStorage()`: destroys every instance.
    pub fn destroy_node_inline_data_storage(&mut self) {
        self.storage.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use super::{NodeInlineData, NodeInlineDataStore, SupportsNodeInlineData};

    /// `TestSupportsNodeInlineData`.
    #[derive(Default)]
    struct TestNode(NodeInlineDataStore);

    impl SupportsNodeInlineData for TestNode {
        fn node_inline_data(&self) -> &NodeInlineDataStore {
            &self.0
        }
        fn node_inline_data_mut(&mut self) -> &mut NodeInlineDataStore {
            &mut self.0
        }
    }

    /// `DataWithExplicitCtor<T>`: a `NodeInlineData<T>`.
    #[derive(Debug, PartialEq)]
    struct DataWithExplicitCtor<T> {
        value: T,
    }

    impl<T: 'static> NodeInlineData for DataWithExplicitCtor<T> {}

    /// `SparseDataWithExplicitCtor<T>`: a `SparseNodeInlineData<T>`.
    #[derive(Debug, PartialEq)]
    struct SparseDataWithExplicitCtor<T> {
        value: T,
    }

    impl<T: 'static> NodeInlineData for SparseDataWithExplicitCtor<T> {
        const SPARSE: bool = true;
    }

    const _: () = assert!(!<DataWithExplicitCtor<i32> as NodeInlineData>::SPARSE);
    const _: () = assert!(<SparseDataWithExplicitCtor<i32> as NodeInlineData>::SPARSE);

    const TEST_INT_VALUE_1: i32 = 42;
    const TEST_INT_VALUE_2: i32 = 2024;
    const TEST_DOUBLE_VALUE_1: f64 = 91.0;
    const TEST_DOUBLE_VALUE_2: f64 = 1024.0;
    const TEST_STRING_VALUE_1: &str = "non-default value";
    const TEST_STRING_VALUE_2: &str = "other non-default value";

    /// `CHECK` failures are panics, which the tests catch here.
    fn assert_check_fails(f: impl FnOnce()) {
        assert!(catch_unwind(AssertUnwindSafe(f)).is_err());
    }

    #[test]
    fn must_create_storage() {
        let mut node = TestNode::default();
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: String::new(),
            },
        );
        assert!(DataWithExplicitCtor::<String>::exists(&node));
        node.0.destroy_node_inline_data_storage();
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn non_sparse_default_ctor() {
        let mut node = TestNode::default();
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
        assert_check_fails(|| {
            let _ = DataWithExplicitCtor::<String>::get(&TestNode::default());
        });
        let test_data = DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: String::new(),
            },
        );
        assert!(test_data.value.is_empty());
        test_data.value = TEST_STRING_VALUE_1.to_string();
        assert_eq!(
            DataWithExplicitCtor::<String>::get(&node).value,
            TEST_STRING_VALUE_1
        );
        DataWithExplicitCtor::<String>::destroy(&mut node);
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn non_sparse_explicit_ctor() {
        let mut node = TestNode::default();
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
        assert_check_fails(|| {
            let _ = DataWithExplicitCtor::<String>::get(&TestNode::default());
        });
        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_STRING_VALUE_1.to_string(),
            },
        );
        assert!(DataWithExplicitCtor::<String>::exists(&node));
        let test_data = DataWithExplicitCtor::<String>::get_mut(&mut node);
        assert_eq!(test_data.value, TEST_STRING_VALUE_1);
        test_data.value.clear();
        assert_eq!(DataWithExplicitCtor::<String>::get(&node).value, "");
        DataWithExplicitCtor::<String>::destroy(&mut node);
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn sparse_type_with_default_ctor() {
        let mut node = TestNode::default();
        assert!(!SparseDataWithExplicitCtor::<String>::exists(&node));
        assert_check_fails(|| {
            let _ = SparseDataWithExplicitCtor::<String>::get(&TestNode::default());
        });
        SparseDataWithExplicitCtor::create(
            &mut node,
            SparseDataWithExplicitCtor {
                value: String::new(),
            },
        );
        assert!(SparseDataWithExplicitCtor::<String>::exists(&node));
        let test_data = SparseDataWithExplicitCtor::<String>::get_mut(&mut node);
        assert_eq!(test_data.value, "");
        test_data.value = TEST_STRING_VALUE_1.to_string();
        assert_eq!(
            SparseDataWithExplicitCtor::<String>::get(&node).value,
            TEST_STRING_VALUE_1
        );
        SparseDataWithExplicitCtor::<String>::destroy(&mut node);
        assert!(!SparseDataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn sparse_type_with_explicit_ctor() {
        let mut node = TestNode::default();
        assert!(!SparseDataWithExplicitCtor::<String>::exists(&node));
        assert_check_fails(|| {
            let _ = SparseDataWithExplicitCtor::<String>::get(&TestNode::default());
        });
        SparseDataWithExplicitCtor::create(
            &mut node,
            SparseDataWithExplicitCtor {
                value: TEST_STRING_VALUE_1.to_string(),
            },
        );
        assert!(SparseDataWithExplicitCtor::<String>::exists(&node));
        let test_data = SparseDataWithExplicitCtor::<String>::get_mut(&mut node);
        assert_eq!(test_data.value, TEST_STRING_VALUE_1);
        test_data.value.clear();
        assert_eq!(SparseDataWithExplicitCtor::<String>::get(&node).value, "");
        SparseDataWithExplicitCtor::<String>::destroy(&mut node);
        assert!(!SparseDataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn mix_multiple_types_same_storage() {
        let mut node = TestNode::default();
        assert!(!DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!DataWithExplicitCtor::<f64>::exists(&node));
        assert!(!DataWithExplicitCtor::<String>::exists(&node));

        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_INT_VALUE_1,
            },
        );
        assert!(DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!DataWithExplicitCtor::<f64>::exists(&node));
        assert!(!DataWithExplicitCtor::<String>::exists(&node));

        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_DOUBLE_VALUE_1,
            },
        );
        assert!(DataWithExplicitCtor::<i32>::exists(&node));
        assert!(DataWithExplicitCtor::<f64>::exists(&node));
        assert!(!DataWithExplicitCtor::<String>::exists(&node));

        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_STRING_VALUE_1.to_string(),
            },
        );
        assert!(DataWithExplicitCtor::<i32>::exists(&node));
        assert!(DataWithExplicitCtor::<f64>::exists(&node));
        assert!(DataWithExplicitCtor::<String>::exists(&node));

        assert_eq!(
            DataWithExplicitCtor::<i32>::get(&node).value,
            TEST_INT_VALUE_1
        );
        assert_eq!(
            DataWithExplicitCtor::<f64>::get(&node).value,
            TEST_DOUBLE_VALUE_1
        );
        assert_eq!(
            DataWithExplicitCtor::<String>::get(&node).value,
            TEST_STRING_VALUE_1
        );

        DataWithExplicitCtor::<i32>::get_mut(&mut node).value = TEST_INT_VALUE_2;
        DataWithExplicitCtor::<f64>::get_mut(&mut node).value = TEST_DOUBLE_VALUE_2;
        DataWithExplicitCtor::<String>::get_mut(&mut node).value = TEST_STRING_VALUE_2.to_string();

        assert_eq!(
            DataWithExplicitCtor::<i32>::get(&node).value,
            TEST_INT_VALUE_2
        );
        assert_eq!(
            DataWithExplicitCtor::<f64>::get(&node).value,
            TEST_DOUBLE_VALUE_2
        );
        assert_eq!(
            DataWithExplicitCtor::<String>::get(&node).value,
            TEST_STRING_VALUE_2
        );

        DataWithExplicitCtor::<i32>::destroy(&mut node);
        assert!(!DataWithExplicitCtor::<i32>::exists(&node));
        assert!(DataWithExplicitCtor::<f64>::exists(&node));
        assert!(DataWithExplicitCtor::<String>::exists(&node));

        DataWithExplicitCtor::<f64>::destroy(&mut node);
        assert!(!DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!DataWithExplicitCtor::<f64>::exists(&node));
        assert!(DataWithExplicitCtor::<String>::exists(&node));

        DataWithExplicitCtor::<String>::destroy(&mut node);
        assert!(!DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!DataWithExplicitCtor::<f64>::exists(&node));
        assert!(!DataWithExplicitCtor::<String>::exists(&node));
    }

    #[test]
    fn mix_multiple_types_different_storage() {
        let mut node = TestNode::default();
        assert!(!DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!SparseDataWithExplicitCtor::<f64>::exists(&node));

        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_INT_VALUE_1,
            },
        );
        SparseDataWithExplicitCtor::create(
            &mut node,
            SparseDataWithExplicitCtor {
                value: TEST_DOUBLE_VALUE_1,
            },
        );
        assert!(DataWithExplicitCtor::<i32>::exists(&node));
        assert!(SparseDataWithExplicitCtor::<f64>::exists(&node));
        assert_eq!(
            DataWithExplicitCtor::<i32>::get(&node).value,
            TEST_INT_VALUE_1
        );
        assert_eq!(
            SparseDataWithExplicitCtor::<f64>::get(&node).value,
            TEST_DOUBLE_VALUE_1
        );

        DataWithExplicitCtor::<i32>::get_mut(&mut node).value = TEST_INT_VALUE_2;
        SparseDataWithExplicitCtor::<f64>::get_mut(&mut node).value = TEST_DOUBLE_VALUE_2;
        assert_eq!(
            DataWithExplicitCtor::<i32>::get(&node).value,
            TEST_INT_VALUE_2
        );
        assert_eq!(
            SparseDataWithExplicitCtor::<f64>::get(&node).value,
            TEST_DOUBLE_VALUE_2
        );

        SparseDataWithExplicitCtor::<f64>::destroy(&mut node);
        assert!(DataWithExplicitCtor::<i32>::exists(&node));
        assert!(!SparseDataWithExplicitCtor::<f64>::exists(&node));
    }

    #[test]
    fn const_accessors() {
        let mut node = TestNode::default();
        DataWithExplicitCtor::create(
            &mut node,
            DataWithExplicitCtor {
                value: TEST_STRING_VALUE_1.to_string(),
            },
        );
        SparseDataWithExplicitCtor::create(
            &mut node,
            SparseDataWithExplicitCtor {
                value: TEST_STRING_VALUE_2.to_string(),
            },
        );
        // Getters work through a shared reference.
        let shared: &TestNode = &node;
        assert_eq!(
            DataWithExplicitCtor::<String>::get(shared).value,
            TEST_STRING_VALUE_1
        );
        assert_eq!(
            SparseDataWithExplicitCtor::<String>::get(shared).value,
            TEST_STRING_VALUE_2
        );
    }
}
