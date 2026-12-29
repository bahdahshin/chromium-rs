// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/model/mutable_data_batch.{h,cc}`.

use components_sync_s2::model::data_batch::{DataBatch, KeyAndData};
use components_sync_s5::entity_data::EntityData;

/// `syncer::MutableDataBatch`: a `DataBatch` that owns the data put into it.
///
/// The batch gives up each pair when `next()` is called, and the pairs come
/// out in the order they went in. A storage key may be put more than once, and
/// the caller must avoid duplicates.
#[derive(Debug, Default)]
pub struct MutableDataBatch {
    key_data_pairs: Vec<KeyAndData<EntityData>>,
    read_index: usize,
}

impl MutableDataBatch {
    /// `MutableDataBatch()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Put()`: takes ownership of the data for `storage_key`.
    pub fn put(&mut self, storage_key: &str, entity_data: Box<EntityData>) {
        self.key_data_pairs
            .push((storage_key.to_owned(), entity_data));
    }
}

impl DataBatch for MutableDataBatch {
    type Entity = EntityData;

    /// `HasNext()`.
    fn has_next(&self) -> bool {
        self.key_data_pairs.len() > self.read_index
    }

    /// `Next()`. The batch gives up the pair it returns.
    ///
    /// # Panics
    ///
    /// Panics when `has_next()` is false. C++ checks this with a DCHECK.
    fn next(&mut self) -> KeyAndData<EntityData> {
        assert!(
            self.has_next(),
            "MutableDataBatch::next() called without a pair"
        );
        let index = self.read_index;
        self.read_index += 1;
        std::mem::take(&mut self.key_data_pairs[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(name: &str) -> Box<EntityData> {
        let mut data = EntityData::new();
        data.name = name.to_owned();
        Box::new(data)
    }

    #[test]
    fn put_and_next_with_reuse() {
        let mut batch = MutableDataBatch::new();
        assert!(!batch.has_next());

        batch.put("one", entity("entity1"));
        assert!(batch.has_next());
        let (key1, data1) = batch.next();
        assert!(!batch.has_next());
        assert_eq!("one", key1);
        assert_eq!("entity1", data1.name);

        batch.put("two", entity("entity2"));
        assert!(batch.has_next());
        let (key2, data2) = batch.next();
        assert!(!batch.has_next());
        assert_eq!("two", key2);
        assert_eq!("entity2", data2.name);
    }

    #[test]
    fn put_and_next_interleaved() {
        let mut batch = MutableDataBatch::new();
        assert!(!batch.has_next());

        batch.put("one", entity("entity1"));
        assert!(batch.has_next());
        batch.put("two", entity("entity2"));
        assert!(batch.has_next());

        let (key1, data1) = batch.next();
        assert!(batch.has_next());
        assert_eq!("one", key1);
        assert_eq!("entity1", data1.name);

        batch.put("three", entity("entity3"));
        assert!(batch.has_next());

        let (key2, data2) = batch.next();
        assert!(batch.has_next());
        assert_eq!("two", key2);
        assert_eq!("entity2", data2.name);

        let (key3, data3) = batch.next();
        assert!(!batch.has_next());
        assert_eq!("three", key3);
        assert_eq!("entity3", data3.name);
    }

    #[test]
    fn put_and_next_shared_key() {
        let mut batch = MutableDataBatch::new();
        assert!(!batch.has_next());

        batch.put("same", entity("entity1"));
        assert!(batch.has_next());
        batch.put("same", entity("entity2"));
        assert!(batch.has_next());

        let (key1, data1) = batch.next();
        assert!(batch.has_next());
        assert_eq!("same", key1);
        assert_eq!("entity1", data1.name);

        let (key2, data2) = batch.next();
        assert!(!batch.has_next());
        assert_eq!("same", key2);
        assert_eq!("entity2", data2.name);
    }
}
