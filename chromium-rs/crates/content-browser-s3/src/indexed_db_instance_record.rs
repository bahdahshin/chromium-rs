// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/instance/record.{h,cc}`: the records
//! of an object store and of an index, with and without their values.

use components_safe_browsing_s3::indexed_db_value::IndexedDBValue;
use third_party_blink_s1::indexeddb_key::IndexedDBKey;

/// `indexed_db::Record`: a key, a primary key and a value. The accessors
/// return the stored parts, so that the caller can change them.
pub trait Record {
    /// `key()`.
    fn key(&mut self) -> &mut IndexedDBKey;
    /// `primary_key()`.
    fn primary_key(&mut self) -> &mut IndexedDBKey;
    /// `value()`.
    fn value(&mut self) -> &mut IndexedDBValue;
}

/// `ObjectStoreRecord`: a record of an object store. Its primary key is its
/// key.
pub struct ObjectStoreRecord {
    key: IndexedDBKey,
    value: IndexedDBValue,
}

impl ObjectStoreRecord {
    /// `ObjectStoreRecord(key, value)`.
    pub fn new(key: IndexedDBKey, value: IndexedDBValue) -> Self {
        Self { key, value }
    }
}

impl Record for ObjectStoreRecord {
    fn key(&mut self) -> &mut IndexedDBKey {
        &mut self.key
    }

    fn primary_key(&mut self) -> &mut IndexedDBKey {
        &mut self.key
    }

    fn value(&mut self) -> &mut IndexedDBValue {
        &mut self.value
    }
}

/// `ObjectStoreKeyOnlyRecord`: a record of an object store that has no value.
/// Its `value()` is not allowed.
pub struct ObjectStoreKeyOnlyRecord {
    base: ObjectStoreRecord,
}

impl ObjectStoreKeyOnlyRecord {
    /// `ObjectStoreKeyOnlyRecord(key)`: the value is empty.
    pub fn new(key: IndexedDBKey) -> Self {
        Self {
            base: ObjectStoreRecord::new(key, IndexedDBValue::default()),
        }
    }
}

impl Record for ObjectStoreKeyOnlyRecord {
    fn key(&mut self) -> &mut IndexedDBKey {
        self.base.key()
    }

    fn primary_key(&mut self) -> &mut IndexedDBKey {
        self.base.primary_key()
    }

    /// `value()` is `NOTREACHED()` in the C++.
    ///
    /// # Panics
    ///
    /// Always panics. The C++ process ends here.
    fn value(&mut self) -> &mut IndexedDBValue {
        unreachable!("ObjectStoreKeyOnlyRecord::value is not allowed")
    }
}

/// `IndexRecord`: a record of an index, with its own primary key.
pub struct IndexRecord {
    key: IndexedDBKey,
    primary_key: IndexedDBKey,
    value: IndexedDBValue,
}

impl IndexRecord {
    /// `IndexRecord(key, primary_key, value)`.
    pub fn new(key: IndexedDBKey, primary_key: IndexedDBKey, value: IndexedDBValue) -> Self {
        Self {
            key,
            primary_key,
            value,
        }
    }
}

impl Record for IndexRecord {
    fn key(&mut self) -> &mut IndexedDBKey {
        &mut self.key
    }

    fn primary_key(&mut self) -> &mut IndexedDBKey {
        &mut self.primary_key
    }

    fn value(&mut self) -> &mut IndexedDBValue {
        &mut self.value
    }
}

/// `IndexKeyOnlyRecord`: a record of an index that has no value. Its
/// `value()` is not allowed.
pub struct IndexKeyOnlyRecord {
    base: IndexRecord,
}

impl IndexKeyOnlyRecord {
    /// `IndexKeyOnlyRecord(key, primary_key)`: the value is empty.
    pub fn new(key: IndexedDBKey, primary_key: IndexedDBKey) -> Self {
        Self {
            base: IndexRecord::new(key, primary_key, IndexedDBValue::default()),
        }
    }
}

impl Record for IndexKeyOnlyRecord {
    fn key(&mut self) -> &mut IndexedDBKey {
        self.base.key()
    }

    fn primary_key(&mut self) -> &mut IndexedDBKey {
        self.base.primary_key()
    }

    /// `value()` is `NOTREACHED()` in the C++.
    ///
    /// # Panics
    ///
    /// Always panics. The C++ process ends here.
    fn value(&mut self) -> &mut IndexedDBValue {
        unreachable!("IndexKeyOnlyRecord::value is not allowed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> IndexedDBKey {
        IndexedDBKey::from_string(text.encode_utf16().collect())
    }

    fn text_of(key: &IndexedDBKey) -> String {
        String::from_utf16_lossy(key.string())
    }

    #[test]
    fn object_store_record_primary_key_is_the_key() {
        let mut record = ObjectStoreRecord::new(key("a"), IndexedDBValue::default());
        record.value().bits = vec![1, 2, 3];
        assert_eq!(record.value().bits, vec![1, 2, 3]);
        assert_eq!(text_of(record.key()), "a");
        assert_eq!(text_of(record.primary_key()), "a");
    }

    #[test]
    fn key_only_object_store_record_keeps_its_key() {
        let mut record = ObjectStoreKeyOnlyRecord::new(key("k"));
        assert_eq!(text_of(record.key()), "k");
        assert_eq!(text_of(record.primary_key()), "k");
    }

    #[test]
    #[should_panic]
    fn key_only_object_store_record_refuses_its_value() {
        let mut record = ObjectStoreKeyOnlyRecord::new(key("k"));
        let _ = record.value();
    }

    #[test]
    fn index_record_keeps_its_own_primary_key() {
        let mut record =
            IndexRecord::new(key("index key"), key("primary"), IndexedDBValue::default());
        record.value().bits = vec![9];
        assert_eq!(record.value().bits, vec![9]);
        assert_eq!(text_of(record.key()), "index key");
        assert_eq!(text_of(record.primary_key()), "primary");
    }

    #[test]
    fn key_only_index_record_keeps_both_keys() {
        let mut record = IndexKeyOnlyRecord::new(key("index key"), key("primary"));
        assert_eq!(text_of(record.key()), "index key");
        assert_eq!(text_of(record.primary_key()), "primary");
    }

    #[test]
    #[should_panic]
    fn key_only_index_record_refuses_its_value() {
        let mut record = IndexKeyOnlyRecord::new(key("i"), key("p"));
        let _ = record.value();
    }
}
