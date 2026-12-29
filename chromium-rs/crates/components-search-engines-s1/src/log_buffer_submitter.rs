// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `LogBufferSubmitter`, from `components/autofill/core/browser/logging/log_buffer_submitter.h`
//! and `.cc`.
//!
//! `components-autofill-s9` already ports this class in its
//! `log_buffer_submitter` module, next to the `LogManager` it submits to. The
//! port is used here, not copied: the items are re-exported.
//!
//! The three C++ tests of this file are ported in the `tests` module below. They
//! use `LogRouter` and the routing `LogManager` of `components-autofill-s9`.

pub use components_autofill_s9::log_buffer_submitter::{
    is_logging_active, log_af_to_manager, LogBufferSubmitter,
};

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::value::Dict;
    use components_autofill_s3::logging::log_buffer::LogBuffer;
    use components_autofill_s9::log_manager::create_routing_log_manager;
    use components_autofill_s9::log_router::{LogReceiver, LogRouter};

    /// The `MockLogReceiver` of the C++ test: it records each entry.
    #[derive(Default)]
    struct MockLogReceiver {
        entries: RefCell<Vec<Dict>>,
    }

    impl LogReceiver for MockLogReceiver {
        fn log_entry(&self, entry: &Dict) {
            self.entries.borrow_mut().push(entry.clone());
        }
    }

    #[test]
    fn verify_submission_on_destruction() {
        let mut buffer = LogBuffer::new();
        buffer.number(42);
        let expected = buffer
            .retrieve_result()
            .expect("an active buffer has a result");

        let receiver = Rc::new(MockLogReceiver::default());
        let receiver_dyn: Rc<dyn LogReceiver> = receiver.clone();
        let router = Rc::new(LogRouter::new());
        router.register_receiver(&receiver_dyn);

        let log_manager = create_routing_log_manager(Some(&router), None);
        {
            // `log_manager->Log() << 42;`: the submitter is destroyed at the end
            // of the statement, which submits the entry.
            let mut submitter = log_manager.log();
            submitter.buffer().number(42);
        }
        let entries = receiver.entries.borrow();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0], expected);
        drop(entries);
        router.unregister_receiver(&receiver_dyn);
    }

    #[test]
    fn no_empty_submission() {
        let receiver = Rc::new(MockLogReceiver::default());
        let receiver_dyn: Rc<dyn LogReceiver> = receiver.clone();
        let router = Rc::new(LogRouter::new());
        router.register_receiver(&receiver_dyn);

        let log_manager = create_routing_log_manager(Some(&router), None);
        // Nothing is written, so nothing is submitted.
        drop(log_manager.log());
        assert!(receiver.entries.borrow().is_empty());
        router.unregister_receiver(&receiver_dyn);
    }

    #[test]
    fn correct_activation() {
        let no_router = create_routing_log_manager(None, None);
        assert!(!no_router.log().buffer().active());

        let receiver: Rc<dyn LogReceiver> = Rc::new(MockLogReceiver::default());
        let router = Rc::new(LogRouter::new());
        router.register_receiver(&receiver);
        let with_router = create_routing_log_manager(Some(&router), None);
        assert!(with_router.log().buffer().active());
        router.unregister_receiver(&receiver);
    }
}
