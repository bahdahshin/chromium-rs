// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/wayland/client_tracker.h` and `.cc`.
//!
//! The libwayland-server calls of the C++ are the [`WlDisplay`] trait, which the
//! caller implements. A `wl_client` is a [`WlClient`], the handle that the
//! display gives out.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// A `wl_client*`, as the display gives it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WlClient(pub usize);

/// Identifies a listener that is registered with the display, so that it can
/// be removed again. It stands for the `wl_listener` link of the C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerHandle(pub u64);

/// The calls of libwayland-server that the tracker makes.
pub trait WlDisplay {
    /// `wl_display_add_client_created_listener`: `on_created` runs for every
    /// client that the display creates.
    fn add_client_created_listener(&self, on_created: Rc<dyn Fn(WlClient)>) -> ListenerHandle;

    /// Removes a listener from the display's client-created signal. Returns
    /// false if it is not registered.
    fn remove_client_created_listener(&self, handle: ListenerHandle) -> bool;

    /// `wl_client_add_destroy_listener`: `on_destroyed` runs when destruction of
    /// `client` begins, before its resources are freed.
    fn add_client_destroy_listener(
        &self,
        client: WlClient,
        on_destroyed: Box<dyn FnOnce()>,
    ) -> ListenerHandle;

    /// Removes a listener from the client's destroy signal. Returns false if it
    /// is not registered.
    fn remove_client_destroy_listener(&self, handle: ListenerHandle) -> bool;
}

/// State that the listeners of the tracker share.
struct Inner {
    display: Rc<dyn WlDisplay>,
    // Presence means the client was created and has not begun destruction.
    client_destroyed_listeners: BTreeMap<WlClient, ListenerHandle>,
}

/// `exo::wayland::ClientTracker`: keeps track of the clients of a display that
/// have not begun destruction.
pub struct ClientTracker {
    inner: Rc<RefCell<Inner>>,
    client_created_listener: ListenerHandle,
}

impl ClientTracker {
    /// Starts tracking the clients of `display`.
    pub fn new(display: Rc<dyn WlDisplay>) -> Self {
        let inner = Rc::new(RefCell::new(Inner {
            display: Rc::clone(&display),
            client_destroyed_listeners: BTreeMap::new(),
        }));
        // The listener holds a `Weak`, so that the display does not keep the
        // tracker alive.
        let weak = Rc::downgrade(&inner);
        let client_created_listener = display.add_client_created_listener(Rc::new(move |client| {
            if let Some(inner) = weak.upgrade() {
                handle_client_created(&inner, client);
            }
        }));
        Self {
            inner,
            client_created_listener,
        }
    }

    /// Returns true if `client` has begun destruction. Its resources must not be
    /// queried after that.
    pub fn is_client_destroyed(&self, client: WlClient) -> bool {
        !self
            .inner
            .borrow()
            .client_destroyed_listeners
            .contains_key(&client)
    }

    /// The number of clients that are tracked, for the tests.
    pub fn num_clients_tracked_for_testing(&self) -> usize {
        self.inner.borrow().client_destroyed_listeners.len()
    }
}

impl Drop for ClientTracker {
    fn drop(&mut self) {
        // The listeners are removed in the order of the clients, as the C++
        // removes the first entry until the map is empty. The borrow is
        // released before the display is called.
        let (display, listeners) = {
            let mut inner = self.inner.borrow_mut();
            let listeners = std::mem::take(&mut inner.client_destroyed_listeners);
            (Rc::clone(&inner.display), listeners)
        };
        for (_, handle) in listeners {
            display.remove_client_destroy_listener(handle);
        }
        // Remove the listener from the display's client-created signal.
        display.remove_client_created_listener(self.client_created_listener);
    }
}

/// `ClientTracker::HandleClientCreated`: sets up the destruction listener of a
/// new client.
fn handle_client_created(inner: &Rc<RefCell<Inner>>, client: WlClient) {
    let display = {
        let inner = inner.borrow();
        if inner.client_destroyed_listeners.contains_key(&client) {
            // The entry of the C++ map is kept as it is.
            return;
        }
        Rc::clone(&inner.display)
    };
    let weak = Rc::downgrade(inner);
    let handle = display.add_client_destroy_listener(
        client,
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                handle_client_destroyed(&inner, client);
            }
        }),
    );
    inner
        .borrow_mut()
        .client_destroyed_listeners
        .insert(client, handle);
}

/// `ClientTracker::HandleClientDestroyed`: removes the destruction listener of
/// the client, and the client from the map.
fn handle_client_destroyed(inner: &Rc<RefCell<Inner>>, client: WlClient) {
    let (display, handle) = {
        let mut inner = inner.borrow_mut();
        let handle = inner
            .client_destroyed_listeners
            .remove(&client)
            .expect("a client that is destroyed was created and tracked");
        (Rc::clone(&inner.display), handle)
    };
    display.remove_client_destroy_listener(handle);
}
