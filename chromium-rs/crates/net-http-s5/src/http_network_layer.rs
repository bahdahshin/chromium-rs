// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_network_layer.{h,cc}`.
//!
//! `HttpNetworkTransaction` and `HttpNetworkSession` are not ported. The
//! session is a type parameter `S`, and the transaction is made by a
//! [`NetworkTransactionFactory`] that the caller supplies.

use std::convert::Infallible;

use net_base_s2::request_priority::RequestPriority;
use net_http_s4::http_transaction::HttpTransaction;
use net_http_s4::http_transaction_factory::HttpTransactionFactory;

/// Makes the network transactions that `HttpNetworkLayer` returns from
/// `CreateTransaction`. The C++ code does `make_unique<HttpNetworkTransaction>`.
pub trait NetworkTransactionFactory<S> {
    /// Makes a transaction on `session`, at `priority`.
    fn create_network_transaction(
        &self,
        priority: RequestPriority,
        session: &mut S,
    ) -> Box<dyn HttpTransaction>;
}

/// `net::HttpNetworkLayer`: a transaction factory with no cache. It keeps
/// the session it was given, which is not null in C++ (the constructor
/// `DCHECK`s it). `GetCache` returns null in C++, which is `None` here.
pub struct HttpNetworkLayer<S, F> {
    session: S,
    factory: F,
}

impl<S, F: NetworkTransactionFactory<S>> HttpNetworkLayer<S, F> {
    /// `HttpNetworkLayer::HttpNetworkLayer`.
    pub fn new(session: S, factory: F) -> Self {
        Self { session, factory }
    }
}

impl<S, F: NetworkTransactionFactory<S>> HttpTransactionFactory for HttpNetworkLayer<S, F> {
    /// `HttpCache`, which this layer never returns.
    type Cache = Infallible;
    type Session = S;

    /// `HttpNetworkLayer::CreateTransaction`.
    fn create_transaction(&mut self, priority: RequestPriority) -> Box<dyn HttpTransaction> {
        self.factory
            .create_network_transaction(priority, &mut self.session)
    }

    /// `HttpNetworkLayer::GetCache`: always null.
    fn get_cache(&mut self) -> Option<&mut Infallible> {
        None
    }

    /// `HttpNetworkLayer::GetSession`.
    fn get_session(&mut self) -> Option<&mut S> {
        Some(&mut self.session)
    }
}
