// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `Dispatcher` (dispatcher.h, dispatcher.cc) that the handle
//! table and the dispatchers in this crate need.
//!
//! The C++ base class has many more virtual methods (write, read, quotas,
//! serialization). Those belong to the concrete dispatchers, which are ported
//! as inherent methods on their own types. This trait holds only what the
//! handle table calls on any dispatcher, plus the base-class defaults.

/// `Dispatcher::Type`. The discriminants are the C++ values, so the derived
/// ordering matches the order of `std::map<Dispatcher::Type, ...>` in C++.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DispatcherType {
    Unknown = 0,
    MessagePipe = 1,
    DataPipeProducer = 2,
    DataPipeConsumer = 3,
    SharedBuffer = 4,
    Watcher = 5,
    Invitation = 6,
    PlatformHandle = -1,
}

/// A dispatcher that lives in a handle table.
pub trait Dispatcher: Send + Sync {
    fn get_type(&self) -> DispatcherType;

    /// Called when a handle is marked for transit. Returns false if the
    /// dispatcher cannot be sent right now.
    ///
    /// The default is `true`, as in `Dispatcher::BeginTransit()`.
    fn begin_transit(&self) -> bool {
        true
    }

    /// Called after the dispatcher was sent. Closes it. The default does
    /// nothing, as in `Dispatcher::CompleteTransitAndClose()`.
    fn complete_transit_and_close(&self) {}

    /// Called when a send failed. The dispatcher keeps working. The default
    /// does nothing, as in `Dispatcher::CancelTransit()`.
    fn cancel_transit(&self) {}
}
