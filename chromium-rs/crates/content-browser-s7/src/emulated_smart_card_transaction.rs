// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/smart_card/emulation/emulated_smart_card_transaction.{h,cc}`.

use std::rc::Weak;

use content_browser_s3::smart_card_emulation_manager::device_mojom::{
    EndTransactionCallback, SmartCardDisposition, SmartCardError, SmartCardResult,
    SmartCardTransaction,
};
use content_browser_s3::smart_card_emulation_manager::SmartCardEmulationManager;

/// `content::EmulatedSmartCardTransaction`: the transaction of an emulated
/// smart card. It refers to the manager weakly, so that a transaction that
/// outlives the manager reports that the service stopped.
pub struct EmulatedSmartCardTransaction {
    manager: Weak<dyn SmartCardEmulationManager>,
    handle: u32,
}

impl EmulatedSmartCardTransaction {
    /// `EmulatedSmartCardTransaction(manager, handle)`.
    pub fn new(manager: Weak<dyn SmartCardEmulationManager>, handle: u32) -> Self {
        Self { manager, handle }
    }
}

impl SmartCardTransaction for EmulatedSmartCardTransaction {
    /// `EndTransaction`. If the manager is gone, the callback gets the
    /// `kServiceStopped` error. Otherwise the manager ends the transaction.
    fn end_transaction(&self, disposition: SmartCardDisposition, callback: EndTransactionCallback) {
        let Some(manager) = self.manager.upgrade() else {
            callback(SmartCardResult::Error(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_end_transaction(self.handle, disposition, callback);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use content_browser_s3::smart_card_emulation_manager::device_mojom::{
        BeginTransactionCallback, CancelCallback, ConnectCallback, ControlCallback,
        CreateContextCallback, DisconnectCallback, GetAttribCallback, GetStatusChangeCallback,
        ListReadersCallback, SetAttribCallback, SmartCardProtocol, SmartCardProtocols,
        SmartCardReaderStateIn, SmartCardShareMode, StatusCallback, TransmitCallback,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records the `OnEndTransaction` calls, and answers with success.
    #[derive(Default)]
    struct FakeManager {
        calls: RefCell<Vec<(u32, SmartCardDisposition)>>,
    }

    /// The calls that a transaction does not make drop their callback.
    impl SmartCardEmulationManager for FakeManager {
        fn on_create_context(&self, callback: CreateContextCallback) {
            drop(callback);
        }

        fn on_list_readers(&self, _context_id: u32, callback: ListReadersCallback) {
            drop(callback);
        }

        fn on_get_status_change(
            &self,
            _context_id: u32,
            _timeout: TimeDelta,
            _reader_states: Vec<SmartCardReaderStateIn>,
            callback: GetStatusChangeCallback,
        ) {
            drop(callback);
        }

        fn on_cancel(&self, _context_id: u32, callback: CancelCallback) {
            drop(callback);
        }

        fn on_release_context(&self, _context_id: u32, callback: Box<dyn FnOnce(SmartCardResult)>) {
            drop(callback);
        }

        fn on_connect(
            &self,
            _context_id: u32,
            _reader: &str,
            _share_mode: SmartCardShareMode,
            _preferred_protocols: Box<SmartCardProtocols>,
            callback: ConnectCallback,
        ) {
            drop(callback);
        }

        fn on_disconnect(
            &self,
            _connection_id: u32,
            _disposition: SmartCardDisposition,
            callback: DisconnectCallback,
        ) {
            drop(callback);
        }

        fn on_control(
            &self,
            _connection_id: u32,
            _control_code: u32,
            _data: &[u8],
            callback: ControlCallback,
        ) {
            drop(callback);
        }

        fn on_get_attrib(&self, _connection_id: u32, _id: u32, callback: GetAttribCallback) {
            drop(callback);
        }

        fn on_transmit(
            &self,
            _connection_id: u32,
            _protocol: SmartCardProtocol,
            _data: &[u8],
            callback: TransmitCallback,
        ) {
            drop(callback);
        }

        fn on_status(&self, _connection_id: u32, callback: StatusCallback) {
            drop(callback);
        }

        fn on_set_attrib(
            &self,
            _connection_id: u32,
            _id: u32,
            _data: &[u8],
            callback: SetAttribCallback,
        ) {
            drop(callback);
        }

        fn on_begin_transaction(&self, _connection_id: u32, callback: BeginTransactionCallback) {
            drop(callback);
        }

        fn on_end_transaction(
            &self,
            connection_id: u32,
            disposition: SmartCardDisposition,
            callback: EndTransactionCallback,
        ) {
            self.calls.borrow_mut().push((connection_id, disposition));
            callback(SmartCardResult::Error(SmartCardError::ServiceStopped));
        }
    }

    fn fake_manager_and_transaction(
        handle: u32,
    ) -> (Rc<FakeManager>, EmulatedSmartCardTransaction) {
        let manager = Rc::new(FakeManager::default());
        let weak: Weak<dyn SmartCardEmulationManager> = Rc::downgrade(&manager) as _;
        (manager, EmulatedSmartCardTransaction::new(weak, handle))
    }

    #[test]
    fn end_transaction_is_forwarded_to_the_manager_with_the_handle() {
        let (manager, transaction) = fake_manager_and_transaction(42);
        let answered = Rc::new(RefCell::new(None));
        let shared = Rc::clone(&answered);
        transaction.end_transaction(
            SmartCardDisposition::Reset,
            Box::new(move |result| *shared.borrow_mut() = Some(result)),
        );
        assert_eq!(
            *manager.calls.borrow(),
            vec![(42, SmartCardDisposition::Reset)]
        );
        // The manager's answer is passed on unchanged.
        assert_eq!(
            *answered.borrow(),
            Some(SmartCardResult::Error(SmartCardError::ServiceStopped))
        );
    }

    #[test]
    fn a_gone_manager_reports_that_the_service_stopped() {
        let (manager, transaction) = fake_manager_and_transaction(7);
        drop(manager);
        let answered = Rc::new(RefCell::new(None));
        let shared = Rc::clone(&answered);
        transaction.end_transaction(
            SmartCardDisposition::Leave,
            Box::new(move |result| *shared.borrow_mut() = Some(result)),
        );
        assert_eq!(
            *answered.borrow(),
            Some(SmartCardResult::Error(SmartCardError::ServiceStopped))
        );
    }
}
