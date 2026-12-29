// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/prefetch_handle.{h,cc}`.
//!
//! The C++ deletes the handle on the UI thread, by posting the deletion when
//! `Reset()` runs on another thread. This port has no UI thread task runner,
//! so `reset` drops the handle where it is called. See the crate documentation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;

/// `content::PrefetchStalenessAtomicState`: the staleness flag that is read
/// from other threads. It is set once and never cleared.
#[derive(Debug, Default)]
pub struct PrefetchStalenessAtomicState {
    is_stale: AtomicBool,
}

impl PrefetchStalenessAtomicState {
    /// The constructor: not stale.
    pub fn new() -> Self {
        PrefetchStalenessAtomicState {
            is_stale: AtomicBool::new(false),
        }
    }

    /// `SetStale`: called only by `PrefetchContainer::OnStale()` in C++.
    pub fn set_stale(&self) {
        self.is_stale.store(true, Ordering::SeqCst);
    }

    /// `IsStale`.
    pub fn is_stale(&self) -> bool {
        self.is_stale.load(Ordering::SeqCst)
    }
}

/// The callback that is called when a prefetch completes or fails.
pub type PrefetchCompletedOrFailedCallback = Box<dyn Fn(&URLLoaderCompletionStatus, Option<i32>)>;

/// `content::PrefetchHandle`: the handle to a prefetch that was started. The
/// callbacks are called asynchronously by the prefetch state transitions.
pub trait PrefetchHandle {
    /// Sets a callback called when a non-redirect header is successfully
    /// received.
    fn set_on_prefetch_head_received_callback(
        &self,
        on_prefetch_head_received: Box<dyn Fn(&URLResponseHead)>,
    );

    /// Sets a callback called when loading of the prefetch failed.
    fn set_on_prefetch_completed_or_failed_callback(
        &self,
        on_prefetch_completed_or_failed: PrefetchCompletedOrFailedCallback,
    );

    /// Returns true if the underlying `PrefetchContainer` is alive.
    fn is_alive(&self) -> bool;

    /// Returns true if the prefetch is stale.
    fn is_prefetch_stale(&self) -> bool;

    /// `GetStalenessAtomicState` (protected in C++, used by
    /// [`CrossThreadPrefetchHandle`]). `None` when the handle has no associated
    /// prefetch, which is always stale.
    fn staleness_atomic_state(&self) -> Option<Arc<PrefetchStalenessAtomicState>>;
}

/// `content::CrossThreadPrefetchHandle`: a prefetch handle that can be read
/// from another thread for its staleness.
pub struct CrossThreadPrefetchHandle {
    /// Owned by the UI thread in C++. Null after a move or a `reset`.
    prefetch_handle: Option<Box<dyn PrefetchHandle>>,
    /// Null when the handle had no associated prefetch (always stale), or after
    /// a move or a `reset`.
    is_stale: Option<Arc<PrefetchStalenessAtomicState>>,
}

impl CrossThreadPrefetchHandle {
    /// The private constructor: the handle and its staleness state.
    fn new(
        prefetch_handle: Box<dyn PrefetchHandle>,
        is_stale: Option<Arc<PrefetchStalenessAtomicState>>,
    ) -> Self {
        CrossThreadPrefetchHandle {
            prefetch_handle: Some(prefetch_handle),
            is_stale,
        }
    }

    /// `CreateOnUIThread`. Returns `None` for a null handle. The C++ checks that
    /// it runs on the UI thread; that check is not in this port.
    pub fn create_on_ui_thread(
        prefetch_handle: Option<Box<dyn PrefetchHandle>>,
    ) -> Option<Box<CrossThreadPrefetchHandle>> {
        let prefetch_handle = prefetch_handle?;
        let is_stale = prefetch_handle.staleness_atomic_state();
        Some(Box::new(Self::new(prefetch_handle, is_stale)))
    }

    /// `IsPrefetchStale`: true when the state is unknown.
    pub fn is_prefetch_stale(&self) -> bool {
        match &self.is_stale {
            Some(is_stale) => is_stale.is_stale(),
            None => true,
        }
    }

    /// `Reset`: drops the staleness state and the handle.
    pub fn reset(&mut self) {
        self.is_stale = None;
        self.prefetch_handle = None;
    }
}

impl Drop for CrossThreadPrefetchHandle {
    fn drop(&mut self) {
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoPrefetch;

    impl PrefetchHandle for NoPrefetch {
        fn set_on_prefetch_head_received_callback(&self, _: Box<dyn Fn(&URLResponseHead)>) {}
        fn set_on_prefetch_completed_or_failed_callback(
            &self,
            _: PrefetchCompletedOrFailedCallback,
        ) {
        }
        fn is_alive(&self) -> bool {
            false
        }
        fn is_prefetch_stale(&self) -> bool {
            true
        }
        fn staleness_atomic_state(&self) -> Option<Arc<PrefetchStalenessAtomicState>> {
            None
        }
    }

    #[test]
    fn staleness_is_set_once() {
        let state = PrefetchStalenessAtomicState::new();
        assert!(!state.is_stale());
        state.set_stale();
        assert!(state.is_stale());
    }

    #[test]
    fn null_handle_gives_no_handle() {
        assert!(CrossThreadPrefetchHandle::create_on_ui_thread(None).is_none());
    }

    #[test]
    fn handle_without_state_is_always_stale() {
        let handle = CrossThreadPrefetchHandle::create_on_ui_thread(Some(Box::new(NoPrefetch)))
            .expect("a handle is given");
        assert!(handle.is_prefetch_stale());
    }
}
