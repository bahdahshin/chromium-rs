// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `mojo::MakeSelfOwnedReceiver`: serves a receiver on its own until the remote
//! end is dropped, then drops the implementation.
//!
//! The bound [`Receiver`] is kept in a per-thread table. The disconnect handler
//! of the receiver removes it from that table, so that the pipe closes. The
//! handler captures only the table key, which keeps the pipe free of a
//! reference cycle through the table.

use chromium_mojom::bindings::{PendingReceiver, Receiver};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    /// The receivers that serve their implementations, by key.
    static SELF_OWNED: RefCell<BTreeMap<u64, Box<dyn Any>>> = const { RefCell::new(BTreeMap::new()) };
    /// The key of the next receiver.
    static NEXT_KEY: Cell<u64> = const { Cell::new(0) };
}

/// Binds `receiver` to `target`, and keeps the binding until the remote end is
/// dropped. Must be called on the thread that serves the pipe, like the other
/// bindings of `chromium-mojom`.
pub(crate) fn make_self_owned<T: ?Sized + 'static>(receiver: PendingReceiver<T>, target: Rc<T>) {
    let key = NEXT_KEY.with(|next| {
        let key = next.get();
        next.set(key.wrapping_add(1));
        key
    });
    let bound: Receiver<T> = receiver.bind(target);
    bound.set_disconnect_handler(move || {
        // The receiver is dropped outside the borrow, which closes the pipe.
        let removed = SELF_OWNED.with(|table| table.borrow_mut().remove(&key));
        drop(removed);
    });
    SELF_OWNED.with(|table| {
        table.borrow_mut().insert(key, Box::new(bound));
    });
}

/// The number of receivers that are served now, on this thread.
#[cfg(test)]
pub(crate) fn live_count() -> usize {
    SELF_OWNED.with(|table| table.borrow().len())
}
