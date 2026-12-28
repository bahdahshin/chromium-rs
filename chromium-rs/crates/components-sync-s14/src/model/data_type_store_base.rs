// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/data_type_store_base.h` and `.cc`.
//!
//! `DataTypeStoreBase` has no state of its own. Its types are here: the
//! [`Record`], the [`RecordList`] and [`IdList`], and the [`WriteBatch`] trait.

use components_sync_s2::model::metadata_change_list::MetadataChangeList;
use components_sync_s5::in_memory_metadata_change_list::InMemoryMetadataChangeList;

/// `DataTypeStoreBase::Record`: the storage ID of a record and its value. The
/// value is a serialized protocol buffer, so it is bytes, not text.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Record {
    pub id: String,
    pub value: Vec<u8>,
}

impl Record {
    /// `Record(id, value)`.
    pub fn new(id: String, value: Vec<u8>) -> Self {
        Self { id, value }
    }
}

/// `DataTypeStoreBase::RecordList`.
pub type RecordList = Vec<Record>;

/// `DataTypeStoreBase::IdList`.
pub type IdList = Vec<String>;

/// `DataTypeStoreBase::WriteBatch`: the modifications of one commit.
pub trait WriteBatch {
    /// `WriteData`: writes `value` for the data with `id`.
    fn write_data(&mut self, id: &str, value: Vec<u8>);

    /// `DeleteData`: deletes the record of the data with `id`.
    fn delete_data(&mut self, id: &str);

    /// `GetMetadataChangeList`: the list whose changes go into this batch.
    fn get_metadata_change_list(&mut self) -> &mut dyn MetadataChangeList;

    /// `TakeMetadataChangesFrom`: moves the changes of `mcl` into this batch.
    fn take_metadata_changes_from(&mut self, mut mcl: Box<dyn MetadataChangeList>) {
        mcl.transfer_changes_to(self.get_metadata_change_list());
    }
}

/// `DataTypeStoreBase::WriteBatch::CreateMetadataChangeList`: a list that keeps
/// its changes in memory, to be passed to a batch later.
pub fn create_metadata_change_list() -> Box<dyn MetadataChangeList> {
    Box::new(InMemoryMetadataChangeList::new())
}
