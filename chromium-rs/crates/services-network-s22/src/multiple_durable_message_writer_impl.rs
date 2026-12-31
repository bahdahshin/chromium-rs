// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/multiple_durable_message_writer_impl.{h,cc}`.
//!
//! The writer forwards to the messages through the trait
//! [`DevtoolsDurableMessage`] here, so that it does not depend on the concrete
//! class. The class itself is `services_network_s12::devtools_durable_msg`.
//! The C++ `WeakPtr` is a `Weak`: a message that has been dropped is skipped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_http_s1::source_stream_type::SourceStreamType;
use services_network_s1::devtools_durable_msg_writer::DevtoolsDurableMessageWriter;

/// The methods of `DevtoolsDurableMessage` that the writer calls.
pub trait DevtoolsDurableMessage {
    /// `AddBytes`.
    fn add_bytes(&mut self, bytes: &[u8]);
    /// `MarkComplete`.
    fn mark_complete(&mut self);
    /// `set_client_decoding_types`.
    fn set_client_decoding_types(&mut self, types: Vec<SourceStreamType>);
}

/// `network::MultipleDurableMessageWriterImpl`: forwards each call to every
/// message that is still alive.
pub struct MultipleDurableMessageWriterImpl {
    messages: Vec<Weak<RefCell<dyn DevtoolsDurableMessage>>>,
}

impl MultipleDurableMessageWriterImpl {
    /// `MultipleDurableMessageWriterImpl(messages)`.
    pub fn new(messages: Vec<Weak<RefCell<dyn DevtoolsDurableMessage>>>) -> Self {
        Self { messages }
    }

    /// Returns each message that is still alive. The borrow of each message
    /// ends before the next one, and before the caller returns.
    fn live_messages(&self) -> impl Iterator<Item = Rc<RefCell<dyn DevtoolsDurableMessage>>> + '_ {
        self.messages.iter().filter_map(Weak::upgrade)
    }
}

impl DevtoolsDurableMessageWriter for MultipleDurableMessageWriterImpl {
    /// `AddBytes`.
    fn add_bytes(&mut self, bytes: &[u8]) {
        for message in self.live_messages() {
            message.borrow_mut().add_bytes(bytes);
        }
    }

    /// `MarkComplete`.
    fn mark_complete(&mut self) {
        for message in self.live_messages() {
            message.borrow_mut().mark_complete();
        }
    }

    /// `SetClientDecodingTypes`.
    fn set_client_decoding_types(&mut self, types: Vec<SourceStreamType>) {
        for message in self.live_messages() {
            message
                .borrow_mut()
                .set_client_decoding_types(types.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_network_s1::devtools_durable_msg_accounting_delegate::DevtoolsDurableMessageAccountingDelegate;
    use services_network_s12::devtools_durable_msg::DevtoolsDurableMessage as DurableMessage;

    /// Records the accounting calls of the real class.
    struct Recorder {
        log: RefCell<Vec<String>>,
    }

    impl DevtoolsDurableMessageAccountingDelegate<DurableMessage<'static>> for Recorder {
        fn will_add_bytes(&self, message: &mut DurableMessage<'static>, chunk_size: i64) {
            self.log
                .borrow_mut()
                .push(format!("add {} {}", message.request_id(), chunk_size));
        }
        fn will_remove_bytes(&self, message: &mut DurableMessage<'static>) {
            self.log
                .borrow_mut()
                .push(format!("remove {}", message.request_id()));
        }
        fn will_destroy_message(&self, message: &mut DurableMessage<'static>) {
            self.log
                .borrow_mut()
                .push(format!("destroy {}", message.request_id()));
        }
    }

    fn recorder() -> &'static Recorder {
        Box::leak(Box::new(Recorder {
            log: RefCell::new(Vec::new()),
        }))
    }

    fn entries(delegate: &Recorder, prefix: &str) -> Vec<String> {
        delegate
            .log
            .borrow()
            .iter()
            .filter(|entry| entry.starts_with(prefix))
            .cloned()
            .collect()
    }

    /// Holds a message of the real class. The writer keeps a `Weak` to this
    /// wrapper, and the wrapper calls the real message through its own `Weak`,
    /// so the real `AddBytes` with its accounting runs.
    struct Live {
        inner: Rc<RefCell<DurableMessage<'static>>>,
    }

    impl DevtoolsDurableMessage for Live {
        fn add_bytes(&mut self, bytes: &[u8]) {
            DurableMessage::add_bytes(&Rc::downgrade(&self.inner), bytes);
        }
        fn mark_complete(&mut self) {
            self.inner.borrow_mut().mark_complete();
        }
        fn set_client_decoding_types(&mut self, types: Vec<SourceStreamType>) {
            self.inner.borrow_mut().set_client_decoding_types(types);
        }
    }

    fn new_message(request_id: &str, delegate: &'static Recorder) -> Rc<RefCell<Live>> {
        Rc::new(RefCell::new(Live {
            inner: DurableMessage::new(request_id.to_string(), delegate),
        }))
    }

    fn weak_of(message: &Rc<RefCell<Live>>) -> Weak<RefCell<dyn DevtoolsDurableMessage>> {
        let weak: Weak<RefCell<Live>> = Rc::downgrade(message);
        weak
    }

    #[test]
    fn forwards_add_bytes() {
        let delegate = recorder();
        let msg1 = new_message("req1", delegate);
        let msg2 = new_message("req2", delegate);
        let mut writer =
            MultipleDurableMessageWriterImpl::new(vec![weak_of(&msg1), weak_of(&msg2)]);
        writer.add_bytes(b"test data");
        assert_eq!(msg1.borrow().inner.borrow().size(), 9);
        assert_eq!(msg2.borrow().inner.borrow().size(), 9);
        assert_eq!(
            entries(delegate, "add "),
            vec!["add req1 9".to_string(), "add req2 9".to_string()]
        );
        drop(msg1);
        drop(msg2);
        assert_eq!(
            entries(delegate, "destroy "),
            vec!["destroy req1".to_string(), "destroy req2".to_string()]
        );
    }

    #[test]
    fn forwards_mark_complete() {
        let delegate = recorder();
        let msg1 = new_message("req1", delegate);
        let msg2 = new_message("req2", delegate);
        let mut writer =
            MultipleDurableMessageWriterImpl::new(vec![weak_of(&msg1), weak_of(&msg2)]);
        writer.mark_complete();
        assert!(msg1.borrow().inner.borrow().is_complete());
        assert!(msg2.borrow().inner.borrow().is_complete());
        drop(msg1);
        drop(msg2);
        assert_eq!(
            entries(delegate, "destroy "),
            vec!["destroy req1".to_string(), "destroy req2".to_string()]
        );
    }

    #[test]
    fn forwards_set_client_decoding_types() {
        let delegate = recorder();
        let msg1 = new_message("req1", delegate);
        let msg2 = new_message("req2", delegate);
        let mut writer =
            MultipleDurableMessageWriterImpl::new(vec![weak_of(&msg1), weak_of(&msg2)]);
        let types = vec![SourceStreamType::Gzip];
        writer.set_client_decoding_types(types.clone());
        assert_eq!(
            msg1.borrow()
                .inner
                .borrow()
                .get_client_decoding_types_for_testing(),
            types.as_slice()
        );
        assert_eq!(
            msg2.borrow()
                .inner
                .borrow()
                .get_client_decoding_types_for_testing(),
            types.as_slice()
        );
        drop(msg1);
        drop(msg2);
        assert_eq!(
            entries(delegate, "destroy "),
            vec!["destroy req1".to_string(), "destroy req2".to_string()]
        );
    }

    #[test]
    fn handles_destroyed_messages() {
        let delegate = recorder();
        let msg1 = new_message("req1", delegate);
        let msg2 = new_message("req2", delegate);
        let mut writer =
            MultipleDurableMessageWriterImpl::new(vec![weak_of(&msg1), weak_of(&msg2)]);
        drop(msg1);
        assert_eq!(
            entries(delegate, "destroy "),
            vec!["destroy req1".to_string()]
        );
        writer.add_bytes(b"test data");
        writer.mark_complete();
        assert_eq!(entries(delegate, "add "), vec!["add req2 9".to_string()]);
        assert!(msg2.borrow().inner.borrow().is_complete());
        assert_eq!(msg2.borrow().inner.borrow().size(), 9);
        drop(msg2);
        assert_eq!(
            entries(delegate, "destroy "),
            vec!["destroy req1".to_string(), "destroy req2".to_string()]
        );
    }

    #[test]
    fn empty_list_does_nothing() {
        let mut writer = MultipleDurableMessageWriterImpl::new(vec![]);
        writer.add_bytes(b"x");
        writer.mark_complete();
        writer.set_client_decoding_types(vec![]);
    }
}
