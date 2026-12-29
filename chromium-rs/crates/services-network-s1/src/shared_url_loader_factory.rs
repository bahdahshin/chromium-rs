// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/shared_url_loader_factory.h` and `.cc`.
//!
//! The C++ `base::RefCounted` object is an `Rc` here. The C++ `Clone()` that
//! returns a pending factory is `clone_pending`, and the mojo `Clone(receiver)`
//! is the `URLLoaderFactory::clone` method that this trait inherits.

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use std::rc::Rc;

/// `network::SharedURLLoaderFactory`.
pub trait SharedURLLoaderFactory: URLLoaderFactory {
    /// The C++ `Clone(PendingReceiver)` override of `mojom::URLLoaderFactory`,
    /// spelled as a method of this trait so that its row is here. It forwards to
    /// `URLLoaderFactory::clone`, which each implementation provides.
    fn clone_receiver(&self, receiver: PendingReceiver<dyn URLLoaderFactory>) {
        URLLoaderFactory::clone(self, receiver);
    }

    /// `Clone()`: a pending factory that can be turned into a
    /// `SharedURLLoaderFactory` on any thread. Pure in C++.
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory>;

    /// If this returns true, any redirect safety checks should be bypassed.
    fn bypass_redirect_checks(&self) -> bool {
        false
    }
}

impl dyn SharedURLLoaderFactory {
    /// `SharedURLLoaderFactory::Create()`: creates the factory from a pending one.
    pub fn create(
        pending_factory: Box<dyn PendingSharedURLLoaderFactory>,
    ) -> Rc<dyn SharedURLLoaderFactory> {
        pending_factory.create_factory()
    }
}

/// `network::PendingSharedURLLoaderFactory`.
pub trait PendingSharedURLLoaderFactory {
    /// `CreateFactory()`. Called only by `SharedURLLoaderFactory::create`, and
    /// at most once for each pending factory.
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory>;
}
