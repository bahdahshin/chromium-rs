// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

// Port of components/performance_manager/graph/node_attached_data_storage.h
// and .cc.
//
// The C++ keys are `const void*` pointers. Here each key is a `TypeId`, the
// value of `NodeAttachedData::get_key()` in components-domain-reliability-s2.

use std::any::TypeId;
use std::collections::BTreeMap;

use components_domain_reliability_s2::node_attached_data::NodeAttachedData;
use components_performance_manager_s1::node_inline_data::NodeInlineData;

/// Stores `NodeAttachedData` in a node, through `NodeInlineData`.
#[derive(Default)]
pub struct NodeAttachedDataStorage {
    node_attached_data_map: BTreeMap<TypeId, Box<dyn NodeAttachedData>>,
}

impl NodeAttachedDataStorage {
    /// Creates storage with no data.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches `data` to the node that owns this storage.
    ///
    /// # Panics
    ///
    /// Panics if data with the same key is already attached, as `CHECK` does in
    /// C++. The new data is dropped in that case.
    pub fn attach_data(&mut self, data: Box<dyn NodeAttachedData>) {
        let key = data.get_key();
        assert!(
            !self.node_attached_data_map.contains_key(&key),
            "node attached data with this key is already attached"
        );
        self.node_attached_data_map.insert(key, data);
    }

    /// Returns the data attached with `key`, or `None` if there is none.
    ///
    /// # Panics
    ///
    /// Panics if the stored data reports a different key, as `CHECK_EQ` does.
    pub fn get_data(&self, key: TypeId) -> Option<&dyn NodeAttachedData> {
        let data = self.node_attached_data_map.get(&key)?;
        assert_eq!(key, data.get_key());
        Some(data.as_ref())
    }

    /// Detaches and returns the data attached with `key`, or `None` if there is
    /// none.
    pub fn detach_data(&mut self, key: TypeId) -> Option<Box<dyn NodeAttachedData>> {
        self.node_attached_data_map.remove(&key)
    }
}

impl NodeInlineData for NodeAttachedDataStorage {}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestData;

    impl NodeAttachedData for TestData {
        fn get_key(&self) -> TypeId {
            TypeId::of::<TestData>()
        }
    }

    struct OtherData;

    impl NodeAttachedData for OtherData {
        fn get_key(&self) -> TypeId {
            TypeId::of::<OtherData>()
        }
    }

    #[test]
    fn attach_get_and_detach() {
        let mut storage = NodeAttachedDataStorage::new();
        assert!(storage.get_data(TypeId::of::<TestData>()).is_none());
        storage.attach_data(Box::new(TestData));
        assert!(storage.get_data(TypeId::of::<TestData>()).is_some());
        assert!(storage.get_data(TypeId::of::<OtherData>()).is_none());
        let detached = storage.detach_data(TypeId::of::<TestData>());
        assert!(detached.is_some());
        assert!(storage.get_data(TypeId::of::<TestData>()).is_none());
        assert!(storage.detach_data(TypeId::of::<TestData>()).is_none());
    }

    #[test]
    #[should_panic]
    fn attaching_the_same_key_twice_panics() {
        let mut storage = NodeAttachedDataStorage::new();
        storage.attach_data(Box::new(TestData));
        storage.attach_data(Box::new(TestData));
    }
}
