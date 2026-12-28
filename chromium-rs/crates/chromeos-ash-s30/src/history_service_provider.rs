// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/history/history_service_provider.{h,cc}`.
//!
//! The C++ class is an abstract singleton: the embedder subclasses it, and
//! `Get()` returns the registered instance. Here the trait is the abstract
//! class, [`HistoryServiceProvider`] is the registration point, and [`register`] and
//! [`get`] are the C++ constructor and `Get()`. The provider is per thread.
//!
//! The service type `history::HistoryService` is in no crate, so the trait takes it as an
//! associated type. The embedder names it.

use std::rc::Rc;

use components_user_manager_s1::account_id::AccountId;

use crate::provider_registry::{self, Registration};

/// The key of the abstract class in the registry: one provider of this class
/// is registered at a time, as the C++ `g_instance` is per class.
struct Class;

/// `ash::HistoryServiceProvider`: finds the service of a user.
pub trait HistoryServiceProvider: 'static {
    /// The service type, `history::HistoryService` in C++.
    type Service: ?Sized;

    /// Returns the HistoryService associated with `account_id` (with
    /// EXPLICIT_ACCESS), or nullptr if none is available.
    /// The returned service is owned by the embedder's keyed-service
    /// infrastructure, and must not be dropped by the caller.
    fn find(&self, account_id: &AccountId) -> Option<&Self::Service>;
}

/// `HistoryServiceProvider()`: registers `provider` as the process-wide instance.
///
/// # Panics
///
/// Panics when a provider of this class is already registered, whatever its subtype.
pub fn register<P: HistoryServiceProvider>(provider: Rc<P>) -> Registration<P> {
    provider_registry::register_keyed::<Class, P>(provider)
}

/// `HistoryServiceProvider::Get()`: the registered provider of type `P`.
///
/// # Panics
///
/// Panics when no provider of this class is registered, or when it is not a `P`.
pub fn get<P: HistoryServiceProvider>() -> Rc<P> {
    provider_registry::get_keyed::<Class, P>()
}
