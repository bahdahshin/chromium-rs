// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/sync_metadata_store_change_list.h` and `.cc`.

use chromium_proto::components::sync::protocol::data_type_state::DataTypeState;
use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
use components_sync_base_2::DataType;

use super::metadata_change_list::MetadataChangeList;
use super::model_error::{ModelError, ModelErrorType};
use super::sync_metadata_store::SyncMetadataStore;

/// `FROM_HERE`: the Rust file and line of the call.
macro_rules! from_here {
    () => {
        ::components_sync_s1::base::deletion_origin::Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    };
}

/// The callback that gets the first error of a change list. The C++ type is a
/// `RepeatingCallback`.
pub type ErrorCallback = Box<dyn Fn(&ModelError)>;

/// `SyncMetadataStoreChangeList`: a thin wrapper around a `SyncMetadataStore`
/// that implements the `MetadataChangeList` interface. The changes go straight
/// into the store, and are not kept in this object.
///
/// The C++ store pointer is never null, except that the constructor reports an
/// error when it is. Here the store is an `Option`, and `None` is that case.
pub struct SyncMetadataStoreChangeList<'a, S: SyncMetadataStore + ?Sized> {
    /// The store that holds the metadata. It outlives this list.
    store: Option<&'a mut S>,
    /// The data type of the metadata.
    data_type: DataType,
    /// Whether an error was already found. After the first error, no more
    /// changes are made, and only the first error is passed on.
    error_encountered: bool,
    error_callback: ErrorCallback,
}

impl<'a, S: SyncMetadataStore + ?Sized> SyncMetadataStoreChangeList<'a, S> {
    /// Creates a change list for `data_type`. If an error happens during an
    /// update or a clear, `error_callback` gets the error. It is usually bound to
    /// `DataTypeLocalChangeProcessor::report_error`.
    pub fn new(
        store: Option<&'a mut S>,
        data_type: DataType,
        error_callback: ErrorCallback,
    ) -> Self {
        let mut list = Self {
            store,
            data_type,
            error_encountered: false,
            error_callback,
        };
        if list.store.is_none() {
            list.set_error(ModelError::new(
                from_here!(),
                ModelErrorType::SyncMetadataStoreChangeListInvalidStore,
            ));
        }
        list
    }

    /// `GetMetadataStoreForTesting`: the store, or `None` if there is none.
    pub fn get_metadata_store_for_testing(&self) -> Option<&S> {
        self.store.as_deref()
    }

    /// Passes `error` on, but only the first error of this list.
    fn set_error(&mut self, error: ModelError) {
        if !self.error_encountered {
            self.error_encountered = true;
            (self.error_callback)(&error);
        }
    }
}

impl<S: SyncMetadataStore + ?Sized> MetadataChangeList for SyncMetadataStoreChangeList<'_, S> {
    fn update_data_type_state(&mut self, data_type_state: &DataTypeState) {
        if self.error_encountered {
            return;
        }
        let data_type = self.data_type;
        let stored = match self.store.as_deref_mut() {
            Some(store) => store.update_data_type_state(data_type, data_type_state),
            None => false,
        };
        if !stored {
            self.set_error(ModelError::new(
                from_here!(),
                ModelErrorType::SyncMetadataStoreUpdateDataTypeStateFailed,
            ));
        }
    }

    fn clear_data_type_state(&mut self) {
        if self.error_encountered {
            return;
        }
        let data_type = self.data_type;
        let cleared = match self.store.as_deref_mut() {
            Some(store) => store.clear_data_type_state(data_type),
            None => false,
        };
        if !cleared {
            self.set_error(ModelError::new(
                from_here!(),
                ModelErrorType::SyncMetadataStoreClearDataTypeStateFailed,
            ));
        }
    }

    fn update_metadata(&mut self, storage_key: &str, metadata: &EntityMetadata) {
        if self.error_encountered {
            return;
        }
        let data_type = self.data_type;
        let stored = match self.store.as_deref_mut() {
            Some(store) => store.update_entity_metadata(data_type, storage_key, metadata),
            None => false,
        };
        if !stored {
            self.set_error(ModelError::new(
                from_here!(),
                ModelErrorType::SyncMetadataStoreUpdateEntityMetadataFailed,
            ));
        }
    }

    fn clear_metadata(&mut self, storage_key: &str) {
        if self.error_encountered {
            return;
        }
        let data_type = self.data_type;
        let cleared = match self.store.as_deref_mut() {
            Some(store) => store.clear_entity_metadata(data_type, storage_key),
            None => false,
        };
        if !cleared {
            self.set_error(ModelError::new(
                from_here!(),
                ModelErrorType::SyncMetadataStoreClearEntityMetadataFailed,
            ));
        }
    }

    /// # Panics
    ///
    /// Always panics. The C++ `NOTREACHED()` is not supported by this list.
    fn transfer_changes_to(&mut self, _other: &mut dyn MetadataChangeList) {
        panic!("SyncMetadataStoreChangeList does not support transfer_changes_to");
    }

    /// # Panics
    ///
    /// Always panics. The C++ `NOTREACHED()` is not supported by this list.
    fn drop_all_changes(&mut self) {
        panic!("SyncMetadataStoreChangeList does not support drop_all_changes");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeStore {
        fail: bool,
        calls: Vec<&'static str>,
    }

    impl FakeStore {
        fn outcome(&mut self, call: &'static str) -> bool {
            self.calls.push(call);
            !self.fail
        }
    }

    impl SyncMetadataStore for FakeStore {
        fn update_entity_metadata(
            &mut self,
            _data_type: DataType,
            _storage_key: &str,
            _metadata: &EntityMetadata,
        ) -> bool {
            self.outcome("update_entity_metadata")
        }

        fn clear_entity_metadata(&mut self, _data_type: DataType, _storage_key: &str) -> bool {
            self.outcome("clear_entity_metadata")
        }

        fn update_data_type_state(
            &mut self,
            _data_type: DataType,
            _data_type_state: &DataTypeState,
        ) -> bool {
            self.outcome("update_data_type_state")
        }

        fn clear_data_type_state(&mut self, _data_type: DataType) -> bool {
            self.outcome("clear_data_type_state")
        }
    }

    fn recording_callback() -> (ErrorCallback, Rc<RefCell<Vec<ModelErrorType>>>) {
        let errors = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&errors);
        let callback: ErrorCallback = Box::new(move |error: &ModelError| {
            sink.borrow_mut().push(error.type_());
        });
        (callback, errors)
    }

    #[test]
    fn missing_store_reports_one_error() {
        let (callback, errors) = recording_callback();
        let mut list: SyncMetadataStoreChangeList<'_, FakeStore> =
            SyncMetadataStoreChangeList::new(None, DataType::Bookmarks, callback);
        list.clear_data_type_state();
        list.clear_metadata("key");
        assert_eq!(
            *errors.borrow(),
            vec![ModelErrorType::SyncMetadataStoreChangeListInvalidStore]
        );
        assert!(list.get_metadata_store_for_testing().is_none());
    }

    #[test]
    fn successful_changes_reach_the_store() {
        let (callback, errors) = recording_callback();
        let mut store = FakeStore::default();
        {
            let mut list =
                SyncMetadataStoreChangeList::new(Some(&mut store), DataType::Bookmarks, callback);
            list.update_data_type_state(&DataTypeState::default());
            list.clear_data_type_state();
            list.update_metadata("key", &EntityMetadata::default());
            list.clear_metadata("key");
            assert!(list.get_metadata_store_for_testing().is_some());
        }
        assert!(errors.borrow().is_empty());
        assert_eq!(
            store.calls,
            vec![
                "update_data_type_state",
                "clear_data_type_state",
                "update_entity_metadata",
                "clear_entity_metadata",
            ]
        );
    }

    #[test]
    fn first_failure_stops_later_changes() {
        let (callback, errors) = recording_callback();
        let mut store = FakeStore {
            fail: true,
            calls: Vec::new(),
        };
        {
            let mut list =
                SyncMetadataStoreChangeList::new(Some(&mut store), DataType::Bookmarks, callback);
            list.update_metadata("a", &EntityMetadata::default());
            list.update_data_type_state(&DataTypeState::default());
            list.clear_metadata("b");
        }
        assert_eq!(
            *errors.borrow(),
            vec![ModelErrorType::SyncMetadataStoreUpdateEntityMetadataFailed]
        );
        assert_eq!(store.calls, vec!["update_entity_metadata"]);
    }
}
