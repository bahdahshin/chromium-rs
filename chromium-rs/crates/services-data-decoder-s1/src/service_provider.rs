// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/data_decoder/public/cpp/service_provider.h` and `.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::services::data_decoder::public::mojom::data_decoder_service::DataDecoderService;

/// `data_decoder::ServiceProvider`: an API that service embedders implement to
/// control how instances of the Data Decoder service are launched.
pub trait ServiceProvider {
    /// Binds `receiver` to an instance of the Data Decoder service.
    ///
    /// Implementations should assume that each call is a request for a new
    /// instance of the service, dedicated exclusively to `receiver`. In some
    /// cases, like unit tests or single-process environments, implementations
    /// may bind multiple receivers to the same instance.
    fn bind_data_decoder_service(&self, receiver: PendingReceiver<dyn DataDecoderService>);
}

thread_local! {
    // `g_provider`. The C++ global is a raw pointer that the embedder owns. Here
    // the provider is shared through `Rc`, and each thread has its own slot, so
    // the global is per thread.
    static PROVIDER: RefCell<Option<Rc<dyn ServiceProvider>>> = const { RefCell::new(None) };
}

/// `ServiceProvider::Set`. `None` clears the provider, as `nullptr` does in C++.
pub fn set(provider: Option<Rc<dyn ServiceProvider>>) {
    PROVIDER.with(|slot| *slot.borrow_mut() = provider);
}

/// `ServiceProvider::Get`. `None` if no provider was set.
pub fn get() -> Option<Rc<dyn ServiceProvider>> {
    PROVIDER.with(|slot| slot.borrow().clone())
}
