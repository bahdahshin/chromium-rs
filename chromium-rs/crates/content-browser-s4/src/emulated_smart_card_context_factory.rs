// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/smart_card/emulation/emulated_smart_card_context_factory.{h,cc}`.
//!
//! Receives `CreateContext` calls from the browser and passes them on to the
//! manager. The receivers are kept in a set, and each one holds only a weak
//! reference to the factory.

use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingReceiver, ReceiverSet};

use crate::smart_card_emulation_manager::SmartCardEmulationManager;
use crate::smart_card_mojom::{
    Callback, SmartCardContextFactory, SmartCardCreateContextResult, SmartCardError, SmartCardTypes,
};

/// The target of each receiver. It holds a `Weak` reference, so the receivers
/// do not keep the factory alive.
struct FactoryTarget<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> {
    factory: Weak<EmulatedSmartCardContextFactory<T, M>>,
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> SmartCardContextFactory<T>
    for FactoryTarget<T, M>
{
    fn create_context(&self, callback: Callback<SmartCardCreateContextResult<T>>) {
        match self.factory.upgrade() {
            Some(factory) => factory.create_context(callback),
            None => callback(Err(SmartCardError::NoService)),
        }
    }
}

/// `content::EmulatedSmartCardContextFactory`.
///
/// The C++ holds the manager in a `raw_ref`, which the manager's ownership of
/// the factory guarantees. Here the factory holds a `Weak` reference instead.
/// When the manager is gone, `create_context` answers `NoService`.
pub struct EmulatedSmartCardContextFactory<
    T: SmartCardTypes,
    M: SmartCardEmulationManager<T> + 'static,
> {
    manager: Weak<M>,
    receivers: ReceiverSet<dyn SmartCardContextFactory<T>>,
    _types: PhantomData<fn() -> T>,
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static>
    EmulatedSmartCardContextFactory<T, M>
{
    /// Creates a factory that passes its calls to `manager`.
    pub fn new(manager: Weak<M>) -> Rc<Self> {
        Rc::new(Self {
            manager,
            receivers: ReceiverSet::default(),
            _types: PhantomData,
        })
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `BindReceiver`: adds a receiver for this factory to the set.
    pub fn bind_receiver(
        self: &Rc<Self>,
        receiver: PendingReceiver<dyn SmartCardContextFactory<T>>,
    ) {
        let target: Rc<dyn SmartCardContextFactory<T>> = Rc::new(FactoryTarget {
            factory: Rc::downgrade(self),
        });
        self.receivers.add(target, receiver);
    }
}

impl<T: SmartCardTypes, M: SmartCardEmulationManager<T> + 'static> SmartCardContextFactory<T>
    for EmulatedSmartCardContextFactory<T, M>
{
    /// `CreateContext`: the manager answers with the new context.
    fn create_context(&self, callback: Callback<SmartCardCreateContextResult<T>>) {
        match self.manager.upgrade() {
            Some(manager) => manager.on_create_context(callback),
            None => callback(Err(SmartCardError::NoService)),
        }
    }
}
