// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/clipboard_echo_filter.{h,cc}`.
//!
//! The filter sits between the client and the host. It keeps the last item that
//! the client sent, and does not send that item back to the client.
//!
//! The C++ class hands out two `ClipboardStub` objects that it owns. Here they
//! are two `Rc<RefCell<_>>` objects that share the state of the filter. Each
//! call returns the same object, as the C++ getters do.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;

/// The state that the two filters share.
struct State {
    host_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
    client_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
    /// The latest item received from the client.
    client_latest_mime_type: String,
    client_latest_data: Vec<u8>,
}

/// Filters the events that go to the client and to the host.
pub struct ClipboardEchoFilter {
    state: Rc<RefCell<State>>,
    client_filter: Rc<RefCell<ClientFilter>>,
    host_filter: Rc<RefCell<HostFilter>>,
}

impl Default for ClipboardEchoFilter {
    fn default() -> Self {
        let state = Rc::new(RefCell::new(State {
            host_stub: None,
            client_stub: None,
            client_latest_mime_type: String::new(),
            client_latest_data: Vec::new(),
        }));
        Self {
            client_filter: Rc::new(RefCell::new(ClientFilter {
                state: state.clone(),
            })),
            host_filter: Rc::new(RefCell::new(HostFilter {
                state: state.clone(),
            })),
            state,
        }
    }
}

impl ClipboardEchoFilter {
    /// Creates a filter with no stubs set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the ClipboardStub that sends events to the client.
    pub fn set_client_stub(&mut self, client_stub: Option<Weak<RefCell<dyn ClipboardStub>>>) {
        self.state.borrow_mut().client_stub = client_stub;
    }

    /// Sets the ClipboardStub that sends events to the host.
    pub fn set_host_stub(&mut self, host_stub: Option<Weak<RefCell<dyn ClipboardStub>>>) {
        self.state.borrow_mut().host_stub = host_stub;
    }

    /// The ClipboardStub that sends events through this filter and on to the
    /// client.
    pub fn client_filter(&self) -> Rc<RefCell<ClientFilter>> {
        self.client_filter.clone()
    }

    /// The ClipboardStub that sends events through this filter and on to the
    /// host.
    pub fn host_filter(&self) -> Rc<RefCell<HostFilter>> {
        self.host_filter.clone()
    }
}

/// The stub that the client's events come through. It forwards to the client
/// unless the event is the one the client sent last.
pub struct ClientFilter {
    state: Rc<RefCell<State>>,
}

impl ClientFilter {
    fn inject_clipboard_event_to_client(&self, event: &ClipboardEvent) {
        let client_stub = self.state.borrow().client_stub.clone();
        let Some(client_stub) = client_stub.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        {
            let state = self.state.borrow();
            if event.mime_type() == state.client_latest_mime_type
                && event.data() == state.client_latest_data
            {
                return;
            }
        }
        // The state is not borrowed while the stub runs, so the stub may call
        // back into the filter.
        client_stub.borrow_mut().inject_clipboard_event(event);
    }
}

impl ClipboardStub for ClientFilter {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.inject_clipboard_event_to_client(event);
    }
}

/// The stub that the host's events come through. It remembers the item and
/// forwards it to the host.
pub struct HostFilter {
    state: Rc<RefCell<State>>,
}

impl HostFilter {
    fn inject_clipboard_event_to_host(&self, event: &ClipboardEvent) {
        let host_stub = {
            let mut state = self.state.borrow_mut();
            state.client_latest_mime_type = event.mime_type().to_string();
            state.client_latest_data = event.data().to_vec();
            state.host_stub.clone()
        };
        if let Some(host_stub) = host_stub.as_ref().and_then(Weak::upgrade) {
            host_stub.borrow_mut().inject_clipboard_event(event);
        }
    }
}

impl ClipboardStub for HostFilter {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        self.inject_clipboard_event_to_host(event);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// Records the events of a stub, with the name of the stub, into a log that
    /// several stubs share, so that the order of the calls can be checked.
    struct MockClipboardStub {
        name: &'static str,
        log: Rc<RefCell<Vec<(&'static str, ClipboardEvent)>>>,
    }

    impl ClipboardStub for MockClipboardStub {
        fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
            self.log.borrow_mut().push((self.name, event.clone()));
        }
    }

    fn make_clipboard_event(mime_type: &str, data: &str) -> ClipboardEvent {
        ClipboardEvent {
            mime_type: Some(mime_type.to_string()),
            data: Some(data.as_bytes().to_vec()),
            ..ClipboardEvent::default()
        }
    }

    type Log = Rc<RefCell<Vec<(&'static str, ClipboardEvent)>>>;

    fn new_stub(name: &'static str, log: &Log) -> Rc<RefCell<dyn ClipboardStub>> {
        Rc::new(RefCell::new(MockClipboardStub {
            name,
            log: log.clone(),
        }))
    }

    #[test]
    fn from_client_blocks_identical_event_to_client() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let client_stub = new_stub("client", &log);
        let host_stub = new_stub("host", &log);
        let mut filter = ClipboardEchoFilter::new();
        filter.set_client_stub(Some(Rc::downgrade(&client_stub)));
        filter.set_host_stub(Some(Rc::downgrade(&host_stub)));

        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("text", "a"));
        // The client has sent ("text", "a") to the host, so the filter stops the
        // host echoing that item back to the client.
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("text", "a"));
        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("text", "b"));
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("text", "a"));
        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("image", "a"));
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&make_clipboard_event("text", "a"));

        assert_eq!(
            *log.borrow(),
            vec![
                ("host", make_clipboard_event("text", "a")),
                ("host", make_clipboard_event("text", "b")),
                ("client", make_clipboard_event("text", "a")),
                ("host", make_clipboard_event("image", "a")),
                ("client", make_clipboard_event("text", "a")),
            ]
        );
    }

    #[test]
    fn no_host_stub() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let client_stub = new_stub("client", &log);
        let host_stub = new_stub("host", &log);
        let mut filter = ClipboardEchoFilter::new();
        let event = make_clipboard_event("text", "a");
        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        filter.set_client_stub(Some(Rc::downgrade(&client_stub)));
        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        filter.set_host_stub(Some(Rc::downgrade(&host_stub)));
        filter
            .host_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        assert_eq!(*log.borrow(), vec![("host", event)]);
    }

    #[test]
    fn no_client_stub() {
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let client_stub = new_stub("client", &log);
        let host_stub = new_stub("host", &log);
        let mut filter = ClipboardEchoFilter::new();
        let event = make_clipboard_event("text", "a");
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        filter.set_host_stub(Some(Rc::downgrade(&host_stub)));
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        filter.set_client_stub(Some(Rc::downgrade(&client_stub)));
        filter
            .client_filter()
            .borrow_mut()
            .inject_clipboard_event(&event);
        assert_eq!(*log.borrow(), vec![("client", event)]);
    }
}
