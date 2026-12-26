// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/clipboard_filter.{h,cc}`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_proto::remoting::proto::event::ClipboardEvent;
use remoting_base_s2::protocol::clipboard_stub::ClipboardStub;

/// Forwards clipboard events to a stub, while enabled, and truncates their
/// data to a maximum size.
pub struct ClipboardFilter {
    clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>,
    enabled: bool,
    max_size: Option<usize>,
}

impl Default for ClipboardFilter {
    /// The C++ default constructor: no stub, enabled, and no size limit.
    fn default() -> Self {
        Self {
            clipboard_stub: None,
            enabled: true,
            max_size: None,
        }
    }
}

impl ClipboardFilter {
    /// A filter that forwards to `clipboard_stub`, and is enabled.
    pub fn new(clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>) -> Self {
        Self {
            clipboard_stub,
            ..Self::default()
        }
    }

    /// Sets the ClipboardStub that events will be forwarded to.
    pub fn set_clipboard_stub(&mut self, clipboard_stub: Option<Weak<RefCell<dyn ClipboardStub>>>) {
        self.clipboard_stub = clipboard_stub;
    }

    /// Enables or disables forwarding of clipboard events to the stub.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Whether forwarding is enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Sets the largest data size that is forwarded. Longer data is truncated.
    pub fn set_max_size(&mut self, max_size: usize) {
        self.max_size = Some(max_size);
    }
}

impl ClipboardStub for ClipboardFilter {
    fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
        if !self.enabled {
            return;
        }
        let Some(stub) = self.clipboard_stub.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        // Not reported to the client yet (crbug.com/588598319): the client should
        // get a generic response when clipboard data is dropped or truncated for
        // exceeding `max_size`.
        if self.max_size == Some(0) {
            return;
        }
        match self.max_size {
            Some(max_size) if max_size < event.data().len() => {
                let mut resized_event = event.clone();
                resized_event.data =
                    Some(event.data().get(..max_size).unwrap_or_default().to_vec());
                stub.borrow_mut().inject_clipboard_event(&resized_event);
            }
            _ => stub.borrow_mut().inject_clipboard_event(event),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct MockClipboardStub {
        received: Vec<ClipboardEvent>,
    }

    impl ClipboardStub for MockClipboardStub {
        fn inject_clipboard_event(&mut self, event: &ClipboardEvent) {
            self.received.push(event.clone());
        }
    }

    fn make_clipboard_event(mime_type: &str, data: &str) -> ClipboardEvent {
        ClipboardEvent {
            mime_type: Some(mime_type.to_string()),
            data: Some(data.as_bytes().to_vec()),
            ..ClipboardEvent::default()
        }
    }

    /// Returns the stub, and the filter that forwards to it.
    fn filter_for_stub() -> (Rc<RefCell<MockClipboardStub>>, ClipboardFilter) {
        let stub = Rc::new(RefCell::new(MockClipboardStub::default()));
        let stub_dyn: Rc<RefCell<dyn ClipboardStub>> = stub.clone();
        let filter = ClipboardFilter::new(Some(Rc::downgrade(&stub_dyn)));
        (stub, filter)
    }

    #[test]
    fn events_pass_through_filter() {
        let (stub, mut filter) = filter_for_stub();
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "foo")]
        );
    }

    #[test]
    fn payload_larger_than_max_size() {
        let (stub, mut filter) = filter_for_stub();
        filter.set_max_size(2);
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "fo")]
        );
    }

    #[test]
    fn payload_equal_to_max_size() {
        let (stub, mut filter) = filter_for_stub();
        filter.set_max_size(3);
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "foo")]
        );
    }

    #[test]
    fn payload_smaller_than_max_size() {
        let (stub, mut filter) = filter_for_stub();
        filter.set_max_size(4);
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert_eq!(
            stub.borrow().received,
            vec![make_clipboard_event("text", "foo")]
        );
    }

    #[test]
    fn max_size_set_to_zero() {
        let (stub, mut filter) = filter_for_stub();
        filter.set_max_size(0);
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert!(stub.borrow().received.is_empty());
    }

    #[test]
    fn ignore_events_if_disabled() {
        let (stub, mut filter) = filter_for_stub();
        filter.set_enabled(false);
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
        assert!(stub.borrow().received.is_empty());
    }

    #[test]
    fn ignore_events_if_not_configured() {
        let mut filter = ClipboardFilter::default();
        filter.inject_clipboard_event(&make_clipboard_event("text", "foo"));
    }
}
