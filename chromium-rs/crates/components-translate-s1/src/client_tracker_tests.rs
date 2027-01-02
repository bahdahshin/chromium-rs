// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/exo/wayland/client_tracker_unittest.cc`.
//!
//! The fake display stands in for `wl_display`. It keeps the clients, their
//! destroy listeners and their resources. Destroying a client runs the destroy
//! listeners first, then the destructors of its resources, as libwayland does.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::client_tracker::{ClientTracker, ListenerHandle, WlClient, WlDisplay};

#[derive(Default)]
struct FakeClient {
    destroy_listeners: Vec<(ListenerHandle, Box<dyn FnOnce()>)>,
    resource_destructors: Vec<Box<dyn FnOnce()>>,
}

/// A client-created listener, with its handle.
type CreatedListener = (ListenerHandle, Rc<dyn Fn(WlClient)>);

#[derive(Default)]
struct FakeDisplayState {
    next_handle: u64,
    next_client: usize,
    created_listeners: Vec<CreatedListener>,
    clients: BTreeMap<WlClient, FakeClient>,
}

/// A `wl_display` with its clients and listeners.
#[derive(Default)]
struct FakeDisplay {
    state: RefCell<FakeDisplayState>,
}

impl FakeDisplay {
    fn new_handle(&self) -> ListenerHandle {
        let mut state = self.state.borrow_mut();
        state.next_handle += 1;
        ListenerHandle(state.next_handle)
    }

    /// `wl_client_create`: creates a client, and runs the created listeners.
    fn create_client(&self) -> WlClient {
        let (client, listeners) = {
            let mut state = self.state.borrow_mut();
            state.next_client += 1;
            let client = WlClient(state.next_client);
            state.clients.insert(client, FakeClient::default());
            let listeners: Vec<Rc<dyn Fn(WlClient)>> = state
                .created_listeners
                .iter()
                .map(|(_, listener)| Rc::clone(listener))
                .collect();
            (client, listeners)
        };
        // The listeners run without the borrow, as they may call the display.
        for listener in listeners {
            listener(client);
        }
        client
    }

    /// `wl_resource_create` with a destructor.
    fn create_resource(&self, client: WlClient, destructor: Box<dyn FnOnce()>) {
        self.state
            .borrow_mut()
            .clients
            .get_mut(&client)
            .expect("the client exists")
            .resource_destructors
            .push(destructor);
    }

    /// `wl_client_destroy`: runs the destroy listeners, then the resource
    /// destructors.
    fn destroy_client(&self, client: WlClient) {
        let Some(fake_client) = self.state.borrow_mut().clients.remove(&client) else {
            return;
        };
        for (_, listener) in fake_client.destroy_listeners {
            listener();
        }
        for destructor in fake_client.resource_destructors {
            destructor();
        }
    }
}

impl WlDisplay for FakeDisplay {
    fn add_client_created_listener(&self, on_created: Rc<dyn Fn(WlClient)>) -> ListenerHandle {
        let handle = self.new_handle();
        self.state
            .borrow_mut()
            .created_listeners
            .push((handle, on_created));
        handle
    }

    fn remove_client_created_listener(&self, handle: ListenerHandle) -> bool {
        let mut state = self.state.borrow_mut();
        let before = state.created_listeners.len();
        state.created_listeners.retain(|(h, _)| *h != handle);
        state.created_listeners.len() != before
    }

    fn add_client_destroy_listener(
        &self,
        client: WlClient,
        on_destroyed: Box<dyn FnOnce()>,
    ) -> ListenerHandle {
        let handle = self.new_handle();
        self.state
            .borrow_mut()
            .clients
            .get_mut(&client)
            .expect("the client exists")
            .destroy_listeners
            .push((handle, on_destroyed));
        handle
    }

    fn remove_client_destroy_listener(&self, handle: ListenerHandle) -> bool {
        let mut state = self.state.borrow_mut();
        for fake_client in state.clients.values_mut() {
            let before = fake_client.destroy_listeners.len();
            fake_client.destroy_listeners.retain(|(h, _)| *h != handle);
            if fake_client.destroy_listeners.len() != before {
                return true;
            }
        }
        false
    }
}

/// Fixture of `WaylandClientTrackerTest`.
struct WaylandClientTrackerTest {
    display: Rc<FakeDisplay>,
    client_tracker: Option<Rc<ClientTracker>>,
    clients: Vec<WlClient>,
}

impl WaylandClientTrackerTest {
    fn new() -> Self {
        let display = Rc::new(FakeDisplay::default());
        let client_tracker = Rc::new(ClientTracker::new(Rc::clone(&display) as Rc<dyn WlDisplay>));
        Self {
            display,
            client_tracker: Some(client_tracker),
            clients: Vec::new(),
        }
    }

    fn tracker(&self) -> &ClientTracker {
        self.client_tracker.as_ref().expect("the tracker is alive")
    }

    /// Creates a client for this test's display.
    fn create_client(&mut self) -> WlClient {
        let client = self.display.create_client();
        self.clients.push(client);
        client
    }

    /// Destroys the client, if it exists.
    fn destroy_client(&mut self, client: WlClient) {
        if let Some(index) = self.clients.iter().position(|c| *c == client) {
            self.clients.remove(index);
            self.display.destroy_client(client);
        }
    }
}

impl Drop for WaylandClientTrackerTest {
    fn drop(&mut self) {
        // TearDown: destroys the remaining clients, then the tracker, then the
        // display.
        while let Some(client) = self.clients.last().copied() {
            self.destroy_client(client);
        }
        self.client_tracker.take();
    }
}

#[test]
fn client_registers_and_deregisters_successfully() {
    let mut test = WaylandClientTrackerTest::new();
    assert_eq!(0, test.tracker().num_clients_tracked_for_testing());

    // Creates two clients. Both report as not destroyed.
    let client_1 = test.create_client();
    assert_eq!(1, test.tracker().num_clients_tracked_for_testing());
    assert!(!test.tracker().is_client_destroyed(client_1));

    let client_2 = test.create_client();
    assert_eq!(2, test.tracker().num_clients_tracked_for_testing());
    assert!(!test.tracker().is_client_destroyed(client_2));

    // Destroys the second client. It leaves the tracker, and the first client
    // stays tracked.
    test.destroy_client(client_2);
    assert_eq!(1, test.tracker().num_clients_tracked_for_testing());
    assert!(!test.tracker().is_client_destroyed(client_1));

    // Destroys the first client. It leaves the tracker too.
    test.destroy_client(client_1);
    assert_eq!(0, test.tracker().num_clients_tracked_for_testing());
}

#[test]
fn client_tagged_destroyed_after_destruction_started() {
    let mut test = WaylandClientTrackerTest::new();
    let client = test.create_client();
    assert!(!test.tracker().is_client_destroyed(client));

    // A resource of the client, with a destructor that checks the client. The
    // client must already be destroyed when its resources are destroyed.
    let tracker = Rc::clone(test.client_tracker.as_ref().expect("the tracker is alive"));
    let checked = Rc::new(Cell::new(false));
    let checked_in_destructor = Rc::clone(&checked);
    test.display.create_resource(
        client,
        Box::new(move || {
            assert!(tracker.is_client_destroyed(client));
            checked_in_destructor.set(true);
        }),
    );
    test.destroy_client(client);
    assert!(checked.get(), "the resource destructor ran");
}
