// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/smart_card/emulation/emulated_smart_card_connection.{h,cc}`.
//!
//! An active connection to an emulated smart card. Each call is passed on to
//! the manager, or answered with an error when the manager is gone.

use std::marker::PhantomData;
use std::rc::Weak;

use crate::smart_card_emulation_manager::SmartCardEmulationManager;
use crate::smart_card_mojom::{
    Callback, SmartCardConnection, SmartCardDataResult, SmartCardError, SmartCardResult,
    SmartCardStatusResult, SmartCardSuccess, SmartCardTransactionResult, SmartCardTypes,
};

/// `content::EmulatedSmartCardConnection`.
pub struct EmulatedSmartCardConnection<T: SmartCardTypes, M: SmartCardEmulationManager<T>> {
    manager: Weak<M>,
    handle: u32,
    _types: PhantomData<fn() -> T>,
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T>> EmulatedSmartCardConnection<T, M> {
    /// Creates a connection for `handle` that calls `manager`.
    pub fn new(manager: Weak<M>, handle: u32) -> Self {
        Self {
            manager,
            handle,
            _types: PhantomData,
        }
    }
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T>> SmartCardConnection<T>
    for EmulatedSmartCardConnection<T, M>
{
    /// If the manager is gone, the connection is already closed, and the
    /// disconnect succeeds, so that the client can tear down cleanly.
    fn disconnect(&self, disposition: T::Disposition, callback: Callback<SmartCardResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Ok(SmartCardSuccess::Ok));
            return;
        };
        manager.on_disconnect(self.handle, disposition, callback);
    }

    fn transmit(
        &self,
        protocol: T::Protocol,
        data: Vec<u8>,
        callback: Callback<SmartCardDataResult>,
    ) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_transmit(self.handle, protocol, data, callback);
    }

    fn control(&self, control_code: u32, data: Vec<u8>, callback: Callback<SmartCardDataResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_control(self.handle, control_code, data, callback);
    }

    fn get_attrib(&self, id: u32, callback: Callback<SmartCardDataResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_get_attrib(self.handle, id, callback);
    }

    fn set_attrib(&self, id: u32, data: Vec<u8>, callback: Callback<SmartCardResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_set_attrib(self.handle, id, data, callback);
    }

    fn status(&self, callback: Callback<SmartCardStatusResult<T>>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_status(self.handle, callback);
    }

    fn begin_transaction(&self, callback: Callback<SmartCardTransactionResult<T>>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::ServiceStopped));
            return;
        };
        manager.on_begin_transaction(self.handle, callback);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::time::TimeDelta;

    use super::*;
    use crate::smart_card_mojom::{
        SmartCardConnectResult, SmartCardCreateContextResult, SmartCardListReadersResult,
        SmartCardStatusChangeResult,
    };

    /// The mojom types of the tests: strings stand for the payloads.
    struct Types;

    impl SmartCardTypes for Types {
        type ShareMode = u8;
        type Protocols = u8;
        type Protocol = u8;
        type Disposition = u8;
        type ReaderStateIn = u8;
        type ReaderStateOut = u8;
        type Status = u8;
    }

    /// A manager that records the handle and the disposition of each call, and
    /// answers `on_disconnect` and `on_transmit` with success.
    #[derive(Default)]
    struct FakeManager {
        calls: RefCell<Vec<String>>,
    }

    impl SmartCardEmulationManager<Types> for FakeManager {
        fn on_create_context(&self, _callback: Callback<SmartCardCreateContextResult<Types>>) {
            self.calls.borrow_mut().push("create_context".into());
        }
        fn on_release_context(&self, _id: u32, _callback: Callback<SmartCardResult>) {
            self.calls.borrow_mut().push("release_context".into());
        }
        fn on_list_readers(&self, _id: u32, _callback: Callback<SmartCardListReadersResult>) {
            self.calls.borrow_mut().push("list_readers".into());
        }
        fn on_connect(
            &self,
            _id: u32,
            _reader: String,
            _share_mode: u8,
            _preferred_protocols: u8,
            _callback: Callback<SmartCardConnectResult<Types>>,
        ) {
            self.calls.borrow_mut().push("connect".into());
        }
        fn on_get_status_change(
            &self,
            _id: u32,
            _timeout: TimeDelta,
            _reader_states: Vec<u8>,
            _callback: Callback<SmartCardStatusChangeResult<Types>>,
        ) {
            self.calls.borrow_mut().push("get_status_change".into());
        }
        fn on_cancel(&self, _id: u32, _callback: Callback<SmartCardResult>) {
            self.calls.borrow_mut().push("cancel".into());
        }
        fn on_disconnect(&self, handle: u32, disposition: u8, callback: Callback<SmartCardResult>) {
            self.calls
                .borrow_mut()
                .push(format!("disconnect {handle} {disposition}"));
            callback(Ok(SmartCardSuccess::Ok));
        }
        fn on_transmit(
            &self,
            handle: u32,
            protocol: u8,
            data: Vec<u8>,
            callback: Callback<SmartCardDataResult>,
        ) {
            self.calls
                .borrow_mut()
                .push(format!("transmit {handle} {protocol} {data:?}"));
            callback(Ok(data));
        }
        fn on_control(
            &self,
            handle: u32,
            control_code: u32,
            _data: Vec<u8>,
            _callback: Callback<SmartCardDataResult>,
        ) {
            self.calls
                .borrow_mut()
                .push(format!("control {handle} {control_code}"));
        }
        fn on_get_attrib(&self, handle: u32, id: u32, _callback: Callback<SmartCardDataResult>) {
            self.calls
                .borrow_mut()
                .push(format!("get_attrib {handle} {id}"));
        }
        fn on_set_attrib(
            &self,
            handle: u32,
            id: u32,
            _data: Vec<u8>,
            _callback: Callback<SmartCardResult>,
        ) {
            self.calls
                .borrow_mut()
                .push(format!("set_attrib {handle} {id}"));
        }
        fn on_status(&self, handle: u32, _callback: Callback<SmartCardStatusResult<Types>>) {
            self.calls.borrow_mut().push(format!("status {handle}"));
        }
        fn on_begin_transaction(
            &self,
            handle: u32,
            _callback: Callback<SmartCardTransactionResult<Types>>,
        ) {
            self.calls
                .borrow_mut()
                .push(format!("begin_transaction {handle}"));
        }
    }

    #[test]
    fn calls_are_passed_on_with_the_handle() {
        let manager = Rc::new(FakeManager::default());
        let connection =
            EmulatedSmartCardConnection::<Types, FakeManager>::new(Rc::downgrade(&manager), 7);

        let replies = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&replies);
        connection.transmit(
            3,
            vec![1, 2],
            Box::new(move |result| sink.borrow_mut().push(result)),
        );
        connection.control(9, vec![], Box::new(|_| {}));
        connection.get_attrib(4, Box::new(|_| {}));
        connection.set_attrib(5, vec![], Box::new(|_| {}));
        connection.status(Box::new(|_| {}));
        connection.begin_transaction(Box::new(|_| {}));
        connection.disconnect(2, Box::new(|_| {}));

        assert_eq!(
            *manager.calls.borrow(),
            vec![
                "transmit 7 3 [1, 2]",
                "control 7 9",
                "get_attrib 7 4",
                "set_attrib 7 5",
                "status 7",
                "begin_transaction 7",
                "disconnect 7 2",
            ]
        );
        assert_eq!(*replies.borrow(), vec![Ok(vec![1, 2])]);
    }

    #[test]
    fn calls_fail_with_service_stopped_when_the_manager_is_gone() {
        let manager = Rc::new(FakeManager::default());
        let connection =
            EmulatedSmartCardConnection::<Types, FakeManager>::new(Rc::downgrade(&manager), 1);
        drop(manager);

        let replies = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&replies);
        connection.transmit(
            0,
            vec![],
            Box::new(move |result| sink.borrow_mut().push(result)),
        );
        assert_eq!(*replies.borrow(), vec![Err(SmartCardError::ServiceStopped)]);

        // Disconnect succeeds instead, so that the client can tear down.
        let disconnects = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&disconnects);
        connection.disconnect(0, Box::new(move |result| sink.borrow_mut().push(result)));
        assert_eq!(*disconnects.borrow(), vec![Ok(SmartCardSuccess::Ok)]);
    }
}
