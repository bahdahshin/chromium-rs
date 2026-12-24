// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `handle_table.h` and `handle_table.cc`: the map from handle numbers
//! to dispatchers, with the busy flag used while a handle is in transit.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::dispatcher::{Dispatcher, DispatcherType};
use crate::types::*;

/// One handle that is being sent. `dispatcher` is `None` for a null
/// dispatcher, which `AddDispatchersFromTransit` maps to the invalid handle.
pub struct DispatcherInTransit<D: Dispatcher + ?Sized> {
    pub dispatcher: Option<Arc<D>>,
    pub local_handle: MojoHandle,
}

impl<D: Dispatcher + ?Sized> Clone for DispatcherInTransit<D> {
    fn clone(&self) -> Self {
        Self {
            dispatcher: self.dispatcher.clone(),
            local_handle: self.local_handle,
        }
    }
}

/// What the C++ `Entry` holds: the dispatcher, and whether it is in transit.
struct TableEntry<D: ?Sized> {
    dispatcher: Arc<D>,
    busy: bool,
}

/// `HandleTable::EntriesAccessor::RemovalCondition`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RemovalCondition {
    /// Remove only if the entry is busy.
    OnlyIfBusy,
    /// Remove only if the entry is not busy.
    OnlyIfNotBusy,
}

/// Stores the entries. It also remembers the last dispatcher that was read,
/// because the same handle is often read many times in a row (see
/// https://crbug.com/1295449). The cache changes no results. It is only a
/// speed-up.
struct EntriesAccessor<D: ?Sized> {
    handles: HashMap<MojoHandle, TableEntry<D>>,
    last_read_dispatcher: Option<Arc<D>>,
    last_read_handle: MojoHandle,
}

impl<D: ?Sized> EntriesAccessor<D> {
    fn new() -> Self {
        Self {
            handles: HashMap::new(),
            last_read_dispatcher: None,
            last_read_handle: MOJO_HANDLE_INVALID,
        }
    }

    /// Returns whether an entry was inserted. An existing handle is kept.
    fn add(&mut self, handle: MojoHandle, entry: TableEntry<D>) -> bool {
        if self.handles.contains_key(&handle) {
            return false;
        }
        self.handles.insert(handle, entry);
        true
    }

    /// Returns the dispatcher for `handle`, or `None` if there is none.
    fn get_dispatcher(&mut self, handle: MojoHandle) -> Option<Arc<D>> {
        if self.last_read_handle != MOJO_HANDLE_INVALID && self.last_read_handle == handle {
            return self.last_read_dispatcher.clone();
        }
        let dispatcher = self.handles.get(&handle)?.dispatcher.clone();
        self.last_read_handle = handle;
        self.last_read_dispatcher = Some(dispatcher.clone());
        Some(dispatcher)
    }

    fn get_mutable(&mut self, handle: MojoHandle) -> Option<&mut TableEntry<D>> {
        self.handles.get_mut(&handle)
    }

    /// Returns `MOJO_RESULT_NOT_FOUND` if there is no entry. Otherwise
    /// returns `MOJO_RESULT_BUSY` if the entry is busy, else `MOJO_RESULT_OK`.
    ///
    /// The entry is removed only if `condition` matches its busy flag. Then
    /// the removed dispatcher is returned. In all other cases the second
    /// value is `None`. Note that the result does not say whether the entry
    /// was removed. This matches the C++ code.
    fn remove(
        &mut self,
        handle: MojoHandle,
        condition: RemovalCondition,
    ) -> (MojoResult, Option<Arc<D>>) {
        let Some(entry) = self.handles.get(&handle) else {
            return (MOJO_RESULT_NOT_FOUND, None);
        };
        let is_busy = entry.busy;
        let remove_only_if_busy = condition == RemovalCondition::OnlyIfBusy;
        let mut removed = None;
        if remove_only_if_busy == is_busy {
            if let Some(entry) = self.handles.remove(&handle) {
                removed = Some(entry.dispatcher);
            }
            if handle == self.last_read_handle {
                self.last_read_handle = MOJO_HANDLE_INVALID;
                self.last_read_dispatcher = None;
            }
        }
        let result = if is_busy {
            MOJO_RESULT_BUSY
        } else {
            MOJO_RESULT_OK
        };
        (result, removed)
    }
}

/// The table of handles of one process.
///
/// The C++ table is guarded by a lock that callers take with `GetLock()`. The
/// Rust table takes `&mut self` instead, so the borrow checker does that job.
pub struct HandleTable<D: Dispatcher + ?Sized> {
    entries: EntriesAccessor<D>,
    /// The next handle to hand out. It starts at 1, because 0 is invalid. It
    /// wraps, as the C++ `uintptr_t` does. When it wraps to 0 the table is
    /// out of handles.
    next_available_handle: MojoHandle,
}

impl<D: Dispatcher + ?Sized> Default for HandleTable<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: Dispatcher + ?Sized> HandleTable<D> {
    pub fn new() -> Self {
        Self {
            entries: EntriesAccessor::new(),
            next_available_handle: 1,
        }
    }

    /// Adds a dispatcher and returns its new handle. Returns
    /// `MOJO_HANDLE_INVALID` if the table is out of handles.
    pub fn add_dispatcher(&mut self, dispatcher: Arc<D>) -> MojoHandle {
        if self.next_available_handle == MOJO_HANDLE_INVALID {
            return MOJO_HANDLE_INVALID;
        }
        let handle = self.next_available_handle;
        self.next_available_handle = self.next_available_handle.wrapping_add(1);
        // The handle is new, so the insert always succeeds. The C++ DCHECK
        // on it is not repeated here.
        self.entries.add(
            handle,
            TableEntry {
                dispatcher,
                busy: false,
            },
        );
        handle
    }

    /// Adds the dispatchers that came in a message. Returns the new handles,
    /// one per dispatcher. A null dispatcher gets the invalid handle. Returns
    /// `None` if the table does not have enough handles left.
    pub fn add_dispatchers_from_transit(
        &mut self,
        dispatchers: &[DispatcherInTransit<D>],
    ) -> Option<Vec<MojoHandle>> {
        if self.next_available_handle == MOJO_HANDLE_INVALID {
            return None;
        }
        // Counts all handles that are still free, as the C++ code does. The
        // subtraction cannot underflow, because the next handle is at least 1.
        let num_handles_available = (usize::MAX - self.next_available_handle) + 1;
        if num_handles_available < dispatchers.len() {
            return None;
        }
        let mut handles = Vec::with_capacity(dispatchers.len());
        for transit in dispatchers {
            let mut handle = MOJO_HANDLE_INVALID;
            if let Some(dispatcher) = &transit.dispatcher {
                handle = self.next_available_handle;
                self.next_available_handle = self.next_available_handle.wrapping_add(1);
                self.entries.add(
                    handle,
                    TableEntry {
                        dispatcher: dispatcher.clone(),
                        busy: false,
                    },
                );
            }
            handles.push(handle);
        }
        Some(handles)
    }

    /// Returns the dispatcher for `handle`, or `None` if there is none.
    pub fn get_dispatcher(&mut self, handle: MojoHandle) -> Option<Arc<D>> {
        self.entries.get_dispatcher(handle)
    }

    /// Removes the dispatcher for `handle`. Returns
    /// `MOJO_RESULT_INVALID_ARGUMENT` if the handle is unknown and
    /// `MOJO_RESULT_BUSY` if it is in transit. Only then is the handle left
    /// in the table.
    pub fn get_and_remove_dispatcher(&mut self, handle: MojoHandle) -> Result<Arc<D>, MojoResult> {
        let (result, removed) = self.entries.remove(handle, RemovalCondition::OnlyIfNotBusy);
        if result == MOJO_RESULT_NOT_FOUND {
            return Err(MOJO_RESULT_INVALID_ARGUMENT);
        }
        if result == MOJO_RESULT_BUSY {
            return Err(MOJO_RESULT_BUSY);
        }
        match removed {
            Some(dispatcher) => Ok(dispatcher),
            // Not reached for a found, idle entry. Reported as "not found".
            None => Err(MOJO_RESULT_INVALID_ARGUMENT),
        }
    }

    /// Marks the handles as busy and appends one `DispatcherInTransit` per
    /// handle to `dispatchers`.
    ///
    /// Returns `MOJO_RESULT_BUSY` if a handle is already in transit, or if
    /// a dispatcher refuses transit. Returns `MOJO_RESULT_INVALID_ARGUMENT`
    /// if a handle is unknown. Otherwise returns `MOJO_RESULT_OK`.
    ///
    /// On failure, the handles before the bad one stay busy and stay in
    /// `dispatchers`. The caller must then call `cancel_transit`, as the C++
    /// callers do.
    pub fn begin_transit(
        &mut self,
        handles: &[MojoHandle],
        dispatchers: &mut Vec<DispatcherInTransit<D>>,
    ) -> MojoResult {
        for &handle in handles {
            let Some(entry) = self.entries.get_mutable(handle) else {
                return MOJO_RESULT_INVALID_ARGUMENT;
            };
            if entry.busy {
                return MOJO_RESULT_BUSY;
            }
            let dispatcher = entry.dispatcher.clone();
            let transit = DispatcherInTransit {
                dispatcher: Some(dispatcher.clone()),
                local_handle: handle,
            };
            if !dispatcher.begin_transit() {
                return MOJO_RESULT_BUSY;
            }
            entry.busy = true;
            dispatchers.push(transit);
        }
        MOJO_RESULT_OK
    }

    /// Removes the busy entries and closes their dispatchers, after a send.
    pub fn complete_transit_and_close(&mut self, dispatchers: &[DispatcherInTransit<D>]) {
        for transit in dispatchers {
            // The entry is busy here, so it is removed. The C++ DCHECK on the
            // result is not repeated.
            self.entries
                .remove(transit.local_handle, RemovalCondition::OnlyIfBusy);
            if let Some(dispatcher) = &transit.dispatcher {
                dispatcher.complete_transit_and_close();
            }
        }
    }

    /// Makes the busy entries usable again, after a failed send.
    ///
    /// The C++ code dereferences a missing entry here. The Rust code skips
    /// the busy reset for a missing entry and still calls the dispatcher.
    pub fn cancel_transit(&mut self, dispatchers: &[DispatcherInTransit<D>]) {
        for transit in dispatchers {
            if let Some(entry) = self.entries.get_mutable(transit.local_handle) {
                entry.busy = false;
            }
            if let Some(dispatcher) = &transit.dispatcher {
                dispatcher.cancel_transit();
            }
        }
    }

    /// All handles in the table, in no particular order. The C++ code gives the
    /// same unordered result.
    pub fn get_active_handles_for_test(&self) -> Vec<MojoHandle> {
        self.entries.handles.keys().copied().collect()
    }

    /// The count of handles per dispatcher type, for the memory dump. Every
    /// type that the dump reports is present, even with a count of zero.
    pub fn object_counts(&self) -> BTreeMap<DispatcherType, usize> {
        let mut counts = BTreeMap::new();
        for ty in [
            DispatcherType::MessagePipe,
            DispatcherType::DataPipeProducer,
            DispatcherType::DataPipeConsumer,
            DispatcherType::SharedBuffer,
            DispatcherType::Watcher,
            DispatcherType::PlatformHandle,
            DispatcherType::Invitation,
        ] {
            counts.insert(ty, 0);
        }
        for entry in self.entries.handles.values() {
            let count = counts.entry(entry.dispatcher.get_type()).or_insert(0);
            *count += 1;
        }
        counts
    }

    /// The rows the memory dump writes: `("mojo/<name>", count)`, in the
    /// order of `object_counts`. Creating the dump itself is not ported.
    pub fn memory_dump_entries(&self) -> Vec<(String, usize)> {
        self.object_counts()
            .into_iter()
            .map(|(ty, count)| (format!("mojo/{}", dispatcher_type_name(ty)), count))
            .collect()
    }
}

/// The name used for a dispatcher type in the memory dump.
pub fn dispatcher_type_name(ty: DispatcherType) -> &'static str {
    match ty {
        DispatcherType::Unknown => "unknown",
        DispatcherType::MessagePipe => "message_pipe",
        DispatcherType::DataPipeProducer => "data_pipe_producer",
        DispatcherType::DataPipeConsumer => "data_pipe_consumer",
        DispatcherType::SharedBuffer => "shared_buffer",
        DispatcherType::Watcher => "watcher",
        DispatcherType::PlatformHandle => "platform_handle",
        DispatcherType::Invitation => "invitation",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// A dispatcher that records the transit calls and can refuse transit.
    struct FakeDispatcher {
        ty: DispatcherType,
        allow_transit: bool,
        calls: Mutex<Vec<&'static str>>,
    }

    impl FakeDispatcher {
        fn new(ty: DispatcherType) -> Arc<Self> {
            Arc::new(Self {
                ty,
                allow_transit: true,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn refusing(ty: DispatcherType) -> Arc<Self> {
            Arc::new(Self {
                ty,
                allow_transit: false,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
        }
    }

    impl Dispatcher for FakeDispatcher {
        fn get_type(&self) -> DispatcherType {
            self.ty
        }

        fn begin_transit(&self) -> bool {
            self.calls.lock().map(|mut c| c.push("begin")).ok();
            self.allow_transit
        }

        fn complete_transit_and_close(&self) {
            self.calls.lock().map(|mut c| c.push("complete")).ok();
        }

        fn cancel_transit(&self) {
            self.calls.lock().map(|mut c| c.push("cancel")).ok();
        }
    }

    #[test]
    fn handles_start_at_one_and_increase() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let a = table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        let b = table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        assert_eq!(a, 1);
        assert_eq!(b, 2);
    }

    #[test]
    fn get_dispatcher_finds_added_handle() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::Invitation);
        let h = table.add_dispatcher(d.clone());
        // Read twice, so that the second read uses the cache.
        for _ in 0..2 {
            let got = table.get_dispatcher(h);
            assert!(got.is_some_and(|g| Arc::ptr_eq(&g, &d)));
        }
        assert!(table.get_dispatcher(h + 1).is_none());
    }

    #[test]
    fn get_and_remove_returns_idle_dispatcher_and_clears_cache() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        let h = table.add_dispatcher(d.clone());
        assert!(table.get_dispatcher(h).is_some());
        let removed = table.get_and_remove_dispatcher(h);
        assert!(removed.is_ok_and(|r| Arc::ptr_eq(&r, &d)));
        // The cache must not still answer for the removed handle.
        assert!(table.get_dispatcher(h).is_none());
        assert_eq!(
            table.get_and_remove_dispatcher(h).err(),
            Some(MOJO_RESULT_INVALID_ARGUMENT)
        );
    }

    #[test]
    fn begin_transit_marks_busy_and_refuses_second_begin() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        let h = table.add_dispatcher(d.clone());
        let mut transit = Vec::new();
        assert_eq!(table.begin_transit(&[h], &mut transit), MOJO_RESULT_OK);
        assert_eq!(transit.len(), 1);
        assert_eq!(
            table.get_and_remove_dispatcher(h).err(),
            Some(MOJO_RESULT_BUSY)
        );
        let mut again = Vec::new();
        assert_eq!(table.begin_transit(&[h], &mut again), MOJO_RESULT_BUSY);
        assert!(again.is_empty());
    }

    #[test]
    fn begin_transit_rejects_unknown_handle() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let mut transit = Vec::new();
        assert_eq!(
            table.begin_transit(&[7], &mut transit),
            MOJO_RESULT_INVALID_ARGUMENT
        );
        assert!(transit.is_empty());
    }

    #[test]
    fn refused_begin_leaves_earlier_handles_busy_for_the_caller_to_cancel() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let first = FakeDispatcher::new(DispatcherType::MessagePipe);
        let second = FakeDispatcher::refusing(DispatcherType::MessagePipe);
        let h1 = table.add_dispatcher(first.clone());
        let h2 = table.add_dispatcher(second);
        let mut transit = Vec::new();
        assert_eq!(
            table.begin_transit(&[h1, h2], &mut transit),
            MOJO_RESULT_BUSY
        );
        // The first handle is still busy and still in the output list.
        assert_eq!(transit.len(), 1);
        assert_eq!(
            table.get_and_remove_dispatcher(h1).err(),
            Some(MOJO_RESULT_BUSY)
        );
        table.cancel_transit(&transit);
        assert!(table.get_and_remove_dispatcher(h1).is_ok());
        assert_eq!(first.calls(), vec!["begin", "cancel"]);
    }

    #[test]
    fn complete_transit_removes_entries_and_closes() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        let h = table.add_dispatcher(d.clone());
        let mut transit = Vec::new();
        assert_eq!(table.begin_transit(&[h], &mut transit), MOJO_RESULT_OK);
        table.complete_transit_and_close(&transit);
        assert!(table.get_dispatcher(h).is_none());
        assert_eq!(d.calls(), vec!["begin", "complete"]);
    }

    #[test]
    fn cancel_transit_makes_handle_usable_again() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        let h = table.add_dispatcher(d.clone());
        let mut transit = Vec::new();
        assert_eq!(table.begin_transit(&[h], &mut transit), MOJO_RESULT_OK);
        table.cancel_transit(&transit);
        assert!(table.get_and_remove_dispatcher(h).is_ok());
        assert_eq!(d.calls(), vec!["begin", "cancel"]);
    }

    #[test]
    fn add_from_transit_gives_invalid_handle_for_null_dispatcher() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let d = FakeDispatcher::new(DispatcherType::SharedBuffer);
        let transit = vec![
            DispatcherInTransit {
                dispatcher: None,
                local_handle: 0,
            },
            DispatcherInTransit {
                dispatcher: Some(d.clone()),
                local_handle: 0,
            },
        ];
        let handles = table.add_dispatchers_from_transit(&transit);
        assert_eq!(handles, Some(vec![MOJO_HANDLE_INVALID, 1]));
        assert!(table.get_dispatcher(1).is_some_and(|g| Arc::ptr_eq(&g, &d)));
    }

    #[test]
    fn handle_numbers_wrap_to_zero_then_table_is_out_of_handles() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        table.next_available_handle = usize::MAX;
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        assert_eq!(table.add_dispatcher(d.clone()), usize::MAX);
        // The next handle would be 0, so the table is out of handles.
        assert_eq!(table.add_dispatcher(d.clone()), MOJO_HANDLE_INVALID);
        let transit = vec![DispatcherInTransit {
            dispatcher: Some(d),
            local_handle: 0,
        }];
        assert_eq!(table.add_dispatchers_from_transit(&transit), None);
    }

    #[test]
    fn add_from_transit_fails_when_too_many_for_remaining_space() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        table.next_available_handle = usize::MAX - 1;
        // Handles MAX-1 and MAX are free: two of them.
        let d = FakeDispatcher::new(DispatcherType::MessagePipe);
        let three: Vec<_> = (0..3)
            .map(|_| DispatcherInTransit {
                dispatcher: Some(d.clone()),
                local_handle: 0,
            })
            .collect();
        assert_eq!(table.add_dispatchers_from_transit(&three), None);
        let two = &three[..2];
        assert_eq!(
            table.add_dispatchers_from_transit(two),
            Some(vec![usize::MAX - 1, usize::MAX])
        );
    }

    #[test]
    fn memory_dump_lists_every_type_in_order() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        table.add_dispatcher(FakeDispatcher::new(DispatcherType::Unknown));
        let rows = table.memory_dump_entries();
        // Order follows the C++ enum values: platform_handle (-1) comes first.
        let names: Vec<&str> = rows.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "mojo/platform_handle",
                "mojo/unknown",
                "mojo/message_pipe",
                "mojo/data_pipe_producer",
                "mojo/data_pipe_consumer",
                "mojo/shared_buffer",
                "mojo/watcher",
                "mojo/invitation",
            ]
        );
        let count = |name: &str| rows.iter().find(|(n, _)| n == name).map(|(_, c)| *c);
        assert_eq!(count("mojo/message_pipe"), Some(2));
        assert_eq!(count("mojo/unknown"), Some(1));
        assert_eq!(count("mojo/watcher"), Some(0));
    }

    #[test]
    fn active_handles_lists_all_keys() {
        let mut table = HandleTable::<FakeDispatcher>::new();
        let a = table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        let b = table.add_dispatcher(FakeDispatcher::new(DispatcherType::MessagePipe));
        let mut handles = table.get_active_handles_for_test();
        handles.sort_unstable();
        assert_eq!(handles, vec![a, b]);
    }
}
