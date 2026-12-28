// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/sql/entry_db_handle.{h,cc}`.
//!
//! The C++ class is `base::RefCounted`, and it is shared between an entry and
//! the backend. The constructors here return `Rc<EntryDbHandle>`, and the
//! methods take `&self`, with `Cell` and `RefCell` for the state. An `Rc` is
//! not `Send`, so the handle stays on one thread, as the C++ sequence checker
//! requires. The sequence checks are not ported.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use net_disk_cache_s1::sql::sql_shared_cache_blob_handle::SqlSharedCacheBlobHandle;
use net_disk_cache_s2::sql_backend_aliases::SqlSharedCacheResourceId;
use net_disk_cache_s6::sql_persistent_store::{Error, ResId};
use net_disk_cache_s6::sql_shared_cache_handle::SqlSharedCacheHandle;

/// `EntryDbHandle::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The entry is speculatively created and nothing is written yet.
    Initial = 0,
    /// The write of the entry to the DB has started.
    Creating,
    /// The entry has a resource ID.
    Created,
    /// The DB write failed.
    ErrorOccurred,
}

/// `disk_cache::EntryDbHandle`: the resource ID of a SQL cache entry, or the
/// error that came instead of it.
pub struct EntryDbHandle {
    /// `data_`: the resource ID or the error, once one of them is known.
    data: Cell<Option<Result<ResId, Error>>>,
    state: Cell<State>,
    shared_cache_resource_id: Cell<Option<SqlSharedCacheResourceId>>,
    shared_cache_handle: RefCell<Option<Rc<SqlSharedCacheHandle>>>,
    shared_cache_blob_handle: RefCell<Option<Rc<dyn SqlSharedCacheBlobHandle>>>,
    /// True if this entry has been marked for deletion.
    doomed: Cell<bool>,
}

impl EntryDbHandle {
    /// `EntryDbHandle()`: the initial state, with no resource ID.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            data: Cell::new(None),
            state: Cell::new(State::Initial),
            shared_cache_resource_id: Cell::new(None),
            shared_cache_handle: RefCell::new(None),
            shared_cache_blob_handle: RefCell::new(None),
            doomed: Cell::new(false),
        })
    }

    /// `EntryDbHandle(ResId)`: the created state, with `res_id`.
    pub fn with_res_id(res_id: ResId) -> Rc<Self> {
        let handle = Self::new();
        handle.data.set(Some(Ok(res_id)));
        handle.state.set(State::Created);
        handle
    }

    /// `MarkAsCreating`.
    ///
    /// # Panics
    ///
    /// Panics if the state is not `Initial` (the C++ `CHECK_EQ`).
    pub fn mark_as_creating(&self) {
        assert_eq!(
            self.state.get(),
            State::Initial,
            "CHECK_EQ(state_, kInitial)"
        );
        self.state.set(State::Creating);
    }

    /// `MarkAsCreated`.
    ///
    /// # Panics
    ///
    /// Panics if the state is not `Creating` (the C++ `CHECK_EQ`).
    pub fn mark_as_created(&self, res_id: ResId) {
        assert_eq!(
            self.state.get(),
            State::Creating,
            "CHECK_EQ(state_, kCreating)"
        );
        self.data.set(Some(Ok(res_id)));
        self.state.set(State::Created);
    }

    /// `MarkAsErrorOccurred`. Any state is accepted, as in the C++.
    pub fn mark_as_error_occurred(&self, error: Error) {
        self.data.set(Some(Err(error)));
        self.state.set(State::ErrorOccurred);
    }

    /// `set_shared_cache_resource_id`.
    pub fn set_shared_cache_resource_id(
        &self,
        shared_cache_resource_id: Option<SqlSharedCacheResourceId>,
    ) {
        self.shared_cache_resource_id.set(shared_cache_resource_id);
    }

    /// `shared_cache_resource_id()`. The C++ returns a reference, which is a
    /// copy here.
    pub fn shared_cache_resource_id(&self) -> Option<SqlSharedCacheResourceId> {
        self.shared_cache_resource_id.get()
    }

    /// `SetSharedCacheHandle`. Stores `None` to clear the handle, as the C++
    /// `scoped_refptr` may be null.
    pub fn set_shared_cache_handle(&self, shared_cache_handle: Option<Rc<SqlSharedCacheHandle>>) {
        *self.shared_cache_handle.borrow_mut() = shared_cache_handle;
    }

    /// `SetSharedCacheBlobHandle`. Stores `None` to clear the handle.
    pub fn set_shared_cache_blob_handle(
        &self,
        shared_cache_blob_handle: Option<Rc<dyn SqlSharedCacheBlobHandle>>,
    ) {
        *self.shared_cache_blob_handle.borrow_mut() = shared_cache_blob_handle;
    }

    /// `GetResId`: the resource ID, if one was set.
    pub fn res_id(&self) -> Option<ResId> {
        match self.data.get() {
            Some(Ok(res_id)) => Some(res_id),
            _ => None,
        }
    }

    /// `GetError`: the error, if one was set.
    pub fn error(&self) -> Option<Error> {
        match self.data.get() {
            Some(Err(error)) => Some(error),
            _ => None,
        }
    }

    /// `IsInitialState`.
    pub fn is_initial_state(&self) -> bool {
        self.state.get() == State::Initial
    }

    /// `IsCreatingState`.
    pub fn is_creating_state(&self) -> bool {
        self.state.get() == State::Creating
    }

    /// `IsFinished`: true if the resource ID has been set or an error occurred.
    pub fn is_finished(&self) -> bool {
        self.data.get().is_some()
    }

    /// `MarkAsDoomed`: called by the backend when an active entry is doomed.
    pub fn mark_as_doomed(&self) {
        self.doomed.set(true);
    }

    /// `doomed()`.
    pub fn doomed(&self) -> bool {
        self.doomed.get()
    }
}

#[cfg(test)]
mod tests {
    use net_disk_cache_s2::sql_backend_aliases::SqlPersistentStoreResId;

    use super::*;

    fn res_id(value: i64) -> ResId {
        SqlPersistentStoreResId(value)
    }

    #[test]
    fn new_is_initial_and_finishes_with_a_res_id() {
        let handle = EntryDbHandle::new();
        assert!(handle.is_initial_state());
        assert!(!handle.is_finished());
        assert_eq!(handle.res_id(), None);
        assert_eq!(handle.error(), None);

        handle.mark_as_creating();
        assert!(handle.is_creating_state());
        assert!(!handle.is_finished());

        handle.mark_as_created(res_id(7));
        assert!(handle.is_finished());
        assert_eq!(handle.res_id(), Some(res_id(7)));
        assert_eq!(handle.error(), None);
        assert!(!handle.is_creating_state());
    }

    #[test]
    fn with_res_id_is_created() {
        let handle = EntryDbHandle::with_res_id(res_id(3));
        assert!(!handle.is_initial_state());
        assert!(handle.is_finished());
        assert_eq!(handle.res_id(), Some(res_id(3)));
    }

    #[test]
    fn error_occurred_has_no_res_id() {
        let handle = EntryDbHandle::new();
        handle.mark_as_creating();
        handle.mark_as_error_occurred(Error::FailedToCommitTransaction);
        assert!(handle.is_finished());
        assert_eq!(handle.res_id(), None);
        assert_eq!(handle.error(), Some(Error::FailedToCommitTransaction));
    }

    #[test]
    fn doomed_flag() {
        let handle = EntryDbHandle::new();
        assert!(!handle.doomed());
        handle.mark_as_doomed();
        assert!(handle.doomed());
    }

    #[test]
    #[should_panic]
    fn mark_as_created_before_creating_panics() {
        let handle = EntryDbHandle::new();
        handle.mark_as_created(res_id(1));
    }
}
