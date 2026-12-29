// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/file_system/copy_or_move_hook_delegate_composite.h`
//! and `.cc`.
//!
//! The composite calls each of its delegates in the order they were added. The
//! status and error callbacks of the delegates are collected by a barrier, and
//! the reduced result goes to the callback of the caller.
//!
//! `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported, as in the trait crate.
//! `DETACH_FROM_SEQUENCE` has no equivalent either.
//!
//! The C++ `CreateOrAdd` takes a `unique_ptr<CopyOrMoveHookDelegate>` and checks
//! at run time whether it is a composite, so that it can move the delegates out
//! of it. Rust cannot downcast the trait object, so the parent is passed as
//! [`Parent`]: a [`CopyOrMoveHookDelegateComposite`] keeps its delegates, and
//! any other delegate is one entry.

use std::cell::RefCell;
use std::rc::Rc;

use components_safe_browsing_s6::file_error::FileError;
use services_network_s9::copy_or_move_hook_delegate::{
    CopyOrMoveHookDelegate, ErrorAction, ErrorCallback, StatusCallback,
};
use storage_browser_s1::file_system_url::FileSystemURL;

/// `CopyOrMoveHookDelegateComposite::StatusReduction`'s input, the
/// `std::pair<int, base::File::Error>` that a barrier collects.
type IndexedStatus = (usize, FileError);

/// Shared state of a `base::BarrierCallback`.
struct BarrierState<T, F> {
    callbacks_left: usize,
    results: Vec<T>,
    done: Option<F>,
}

/// `base::BarrierCallback(num_callbacks, done_callback)`: the returned callback
/// collects `size` results, in the order they arrive, then calls `done` with
/// them. With `size` zero, `done` runs at once with no results, as in C++.
///
/// Calling the barrier more times than `size` is a CHECK failure in C++. Here
/// the extra calls are ignored.
fn barrier<T: 'static, F: FnOnce(Vec<T>) + 'static>(size: usize, done: F) -> Rc<dyn Fn(T)> {
    if size == 0 {
        done(Vec::new());
        return Rc::new(|_: T| {});
    }
    let state = Rc::new(RefCell::new(BarrierState {
        callbacks_left: size,
        results: Vec::with_capacity(size),
        done: Some(done),
    }));
    Rc::new(move |result: T| {
        let finished = {
            let mut state = state.borrow_mut();
            if state.callbacks_left == 0 {
                return;
            }
            state.results.push(result);
            state.callbacks_left -= 1;
            if state.callbacks_left != 0 {
                return;
            }
            let results = std::mem::take(&mut state.results);
            state.done.take().map(|done| (done, results))
        };
        // The borrow ends before `done` runs, so `done` may call back into the
        // barrier.
        if let Some((done, results)) = finished {
            done(results);
        }
    })
}

/// `StatusReduction`: the first status that is not `Ok`, in the order of the
/// delegates' indices, or `Ok` when all are `Ok`.
fn status_reduction(callback: StatusCallback, mut errors: Vec<IndexedStatus>) {
    errors.sort_by_key(|(index, _)| *index);
    for (_, status) in errors {
        if status != FileError::Ok {
            callback(status);
            return;
        }
    }
    callback(FileError::Ok);
}

/// `ErrorReduction`: the first action that is not `Default`, in the order the
/// actions arrived, or `Default` when there is none.
fn error_reduction(callback: ErrorCallback, actions: Vec<ErrorAction>) {
    for action in actions {
        if action != ErrorAction::Default {
            callback(action);
            return;
        }
    }
    callback(ErrorAction::Default);
}

/// `CreateBarrier`: a barrier for the status callbacks of `size` delegates.
fn create_barrier(size: usize, callback: StatusCallback) -> Rc<dyn Fn(IndexedStatus)> {
    barrier(size, move |errors| status_reduction(callback, errors))
}

/// `CreateErrorBarrier`: a barrier for the error callbacks of `size` delegates.
fn create_error_barrier(size: usize, callback: ErrorCallback) -> Rc<dyn Fn(ErrorAction)> {
    barrier(size, move |actions| error_reduction(callback, actions))
}

/// `CreateStatusCallback`: the callback that delegate `index` gets. It reports
/// its status to the barrier.
fn create_status_callback(barrier: &Rc<dyn Fn(IndexedStatus)>, index: usize) -> StatusCallback {
    let barrier = Rc::clone(barrier);
    Box::new(move |status| barrier((index, status)))
}

/// `CreateErrorCallback`: the callback that a delegate gets for an error. It
/// reports its action to the barrier.
fn create_error_callback(barrier: &Rc<dyn Fn(ErrorAction)>) -> ErrorCallback {
    let barrier = Rc::clone(barrier);
    Box::new(move |action| barrier(action))
}

/// The parent that [`CopyOrMoveHookDelegateComposite::create_or_add`] takes.
pub enum Parent {
    /// A composite. Its delegates move into the new composite, so that the new
    /// composite holds one entry for each delegate and no nested composite.
    Composite(CopyOrMoveHookDelegateComposite),
    /// Any other delegate. It becomes one entry of the new composite.
    ///
    /// A delegate that reports `is_composite()` but is not a
    /// [`CopyOrMoveHookDelegateComposite`] is kept as one entry, with no
    /// flattening. The C++ code would cast it to a composite, which Rust does
    /// not allow here.
    Other(Box<dyn CopyOrMoveHookDelegate>),
}

impl From<CopyOrMoveHookDelegateComposite> for Parent {
    fn from(composite: CopyOrMoveHookDelegateComposite) -> Self {
        Parent::Composite(composite)
    }
}

impl From<Box<dyn CopyOrMoveHookDelegate>> for Parent {
    fn from(delegate: Box<dyn CopyOrMoveHookDelegate>) -> Self {
        Parent::Other(delegate)
    }
}

/// `CopyOrMoveHookDelegateComposite`: calls several delegates for each hook.
pub struct CopyOrMoveHookDelegateComposite {
    delegates: Vec<Box<dyn CopyOrMoveHookDelegate>>,
}

impl Default for CopyOrMoveHookDelegateComposite {
    /// `CopyOrMoveHookDelegateComposite()`: an empty composite.
    fn default() -> Self {
        Self::new()
    }
}

impl CopyOrMoveHookDelegateComposite {
    /// `CopyOrMoveHookDelegateComposite()`: an empty composite.
    pub fn new() -> Self {
        Self {
            delegates: Vec::new(),
        }
    }

    /// `CreateOrAdd`: a composite that holds the delegates of `parent` and then
    /// `child`. The composite is returned.
    pub fn create_or_add(
        parent: impl Into<Parent>,
        child: Box<dyn CopyOrMoveHookDelegate>,
    ) -> Self {
        let mut composite = Self::from_parent(parent.into());
        composite.add(child);
        composite
    }

    /// The composite constructor with a parent, `CopyOrMoveHookDelegateComposite(
    /// unique_ptr<CopyOrMoveHookDelegate>)`.
    fn from_parent(parent: Parent) -> Self {
        match parent {
            Parent::Composite(composite) => composite,
            Parent::Other(delegate) => Self {
                delegates: vec![delegate],
            },
        }
    }

    /// `Add`: appends `delegate` to the list.
    fn add(&mut self, delegate: Box<dyn CopyOrMoveHookDelegate>) {
        self.delegates.push(delegate);
    }

    /// The number of delegates. The C++ tests read `delegates_.size()`.
    pub fn delegate_count(&self) -> usize {
        self.delegates.len()
    }
}

impl CopyOrMoveHookDelegate for CopyOrMoveHookDelegateComposite {
    fn is_composite(&self) -> bool {
        true
    }

    fn on_begin_process_file(
        &self,
        source_url: &FileSystemURL,
        destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        let barrier = create_barrier(self.delegates.len(), callback);
        for (i, delegate) in self.delegates.iter().enumerate() {
            delegate.on_begin_process_file(
                source_url,
                destination_url,
                create_status_callback(&barrier, i),
            );
        }
    }

    fn on_begin_process_directory(
        &self,
        source_url: &FileSystemURL,
        destination_url: &FileSystemURL,
        callback: StatusCallback,
    ) {
        let barrier = create_barrier(self.delegates.len(), callback);
        for (i, delegate) in self.delegates.iter().enumerate() {
            delegate.on_begin_process_directory(
                source_url,
                destination_url,
                create_status_callback(&barrier, i),
            );
        }
    }

    fn on_progress(&self, source_url: &FileSystemURL, destination_url: &FileSystemURL, size: i64) {
        for delegate in &self.delegates {
            delegate.on_progress(source_url, destination_url, size);
        }
    }

    fn on_error(
        &self,
        source_url: &FileSystemURL,
        destination_url: &FileSystemURL,
        error: FileError,
        callback: ErrorCallback,
    ) {
        let barrier = create_error_barrier(self.delegates.len(), callback);
        for delegate in &self.delegates {
            delegate.on_error(
                source_url,
                destination_url,
                error,
                create_error_callback(&barrier),
            );
        }
    }

    fn on_end_copy(&self, source_url: &FileSystemURL, destination_url: &FileSystemURL) {
        for delegate in &self.delegates {
            delegate.on_end_copy(source_url, destination_url);
        }
    }

    fn on_end_move(&self, source_url: &FileSystemURL, destination_url: &FileSystemURL) {
        for delegate in &self.delegates {
            delegate.on_end_move(source_url, destination_url);
        }
    }

    fn on_end_remove_source(&self, source_url: &FileSystemURL) {
        for delegate in &self.delegates {
            delegate.on_end_remove_source(source_url);
        }
    }
}

#[cfg(test)]
mod tests;
