// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/smart_card/emulation/emulated_smart_card_context.{h,cc}`.
//!
//! A context of an emulated smart card. It passes each call on to the manager,
//! and answers with `NoService` when the manager is gone.
//!
//! The C++ class is owned by its own receiver (`mojo::MakeSelfOwnedReceiver`).
//! Here the pipe keeps the context alive through its target, and the context
//! keeps the receiver. When the remote is dropped, the receiver is taken out
//! and dropped, which breaks the cycle and releases the context.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{pipe, PendingRemote, Receiver};

use crate::smart_card_emulation_manager::SmartCardEmulationManager;
use crate::smart_card_mojom::{
    call_did_release, Callback, SmartCardConnectResult, SmartCardContext,
    SmartCardContextReleaseObserver, SmartCardError, SmartCardListReadersResult, SmartCardResult,
    SmartCardStatusChangeResult, SmartCardTypes,
};

/// Runs `callback` with `default` if it is dropped without running, as
/// `mojo::WrapCallbackWithDefaultInvokeIfNotRun`.
fn wrap_with_default_invoke(
    callback: Callback<SmartCardResult>,
    default: SmartCardResult,
) -> Callback<SmartCardResult> {
    struct DefaultInvoke {
        callback: Option<Callback<SmartCardResult>>,
        default: SmartCardResult,
    }
    impl Drop for DefaultInvoke {
        fn drop(&mut self) {
            if let Some(callback) = self.callback.take() {
                callback(self.default);
            }
        }
    }

    let mut wrapper = DefaultInvoke {
        callback: Some(callback),
        default,
    };
    Box::new(move |result| {
        if let Some(callback) = wrapper.callback.take() {
            callback(result);
        }
    })
}

/// `content::EmulatedSmartCardContext`.
pub struct EmulatedSmartCardContext<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> {
    manager: Weak<M>,
    id: u32,
    /// The receiver that the remote is bound to. It is empty when the context
    /// is not bound, or after `release`.
    receiver: RefCell<Option<Receiver<dyn SmartCardContext<T>>>>,
    released: Cell<bool>,
    _types: PhantomData<fn() -> T>,
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> EmulatedSmartCardContext<T, M> {
    /// A context constructed directly, as the C++ constructor does. It has no
    /// receiver, so `release` closes no pipe.
    pub fn new(manager: Weak<M>, id: u32) -> Self {
        Self {
            manager,
            id,
            receiver: RefCell::new(None),
            released: Cell::new(false),
            _types: PhantomData,
        }
    }

    /// Creates a context that is owned by the pipe of the returned remote.
    ///
    /// `queue` is the task queue of the pipe.
    pub fn create(
        manager: Weak<M>,
        id: u32,
        queue: &TaskQueue,
    ) -> PendingRemote<dyn SmartCardContext<T>> {
        let context = Rc::new(Self::new(manager, id));
        let (remote, pending_receiver) = pipe::<dyn SmartCardContext<T>>(queue);
        let target: Rc<dyn SmartCardContext<T>> = context.clone();
        let receiver = pending_receiver.bind(target);

        // When the remote is dropped, the receiver is released, which ends
        // the cycle between the context and its receiver. The handler holds
        // only a weak reference.
        let weak = Rc::downgrade(&context);
        receiver.set_disconnect_handler(move || {
            if let Some(context) = weak.upgrade() {
                let receiver = context.receiver.borrow_mut().take();
                drop(receiver);
            }
        });
        *context.receiver.borrow_mut() = Some(receiver);
        remote
    }
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> Drop
    for EmulatedSmartCardContext<T, M>
{
    fn drop(&mut self) {
        if !self.released.get() {
            if let Some(manager) = self.manager.upgrade() {
                manager.on_release_context(self.id, Box::new(|_| {}));
            }
        }
    }
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> SmartCardContext<T>
    for EmulatedSmartCardContext<T, M>
{
    fn list_readers(&self, callback: Callback<SmartCardListReadersResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::NoService));
            return;
        };
        manager.on_list_readers(self.id, callback);
    }

    fn get_status_change(
        &self,
        timeout: TimeDelta,
        reader_states: Vec<T::ReaderStateIn>,
        callback: Callback<SmartCardStatusChangeResult<T>>,
    ) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::NoService));
            return;
        };
        manager.on_get_status_change(self.id, timeout, reader_states, callback);
    }

    fn cancel(&self, callback: Callback<SmartCardResult>) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::NoService));
            return;
        };
        manager.on_cancel(self.id, callback);
    }

    fn connect(
        &self,
        reader: String,
        share_mode: T::ShareMode,
        preferred_protocols: T::Protocols,
        callback: Callback<SmartCardConnectResult<T>>,
    ) {
        let Some(manager) = self.manager.upgrade() else {
            callback(Err(SmartCardError::NoService));
            return;
        };
        manager.on_connect(self.id, reader, share_mode, preferred_protocols, callback);
    }

    fn release(&self, observer: PendingRemote<dyn SmartCardContextReleaseObserver<T>>) {
        self.released.set(true);
        let observer_remote = observer.bind();
        let notify_observer: Callback<SmartCardResult> =
            Box::new(move |result| call_did_release(&observer_remote, result));

        match self.manager.upgrade() {
            None => notify_observer(Err(SmartCardError::NoService)),
            Some(manager) => manager.on_release_context(
                self.id,
                wrap_with_default_invoke(notify_observer, Err(SmartCardError::NoService)),
            ),
        }

        // `receiver_ref_->Close()`. The receiver is taken out before it is
        // dropped, so that dropping it does not run with the borrow held.
        let receiver = self.receiver.borrow_mut().take();
        drop(receiver);
    }
}
