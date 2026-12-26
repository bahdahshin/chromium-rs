// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_transaction_factory.h`.

use net_base_s2::request_priority::RequestPriority;

use crate::http_transaction::HttpTransaction;

/// `net::HttpTransactionFactory`: creates transactions. `HttpCache` and
/// `HttpNetworkSession` are not ported yet, so the implementation names
/// them through the associated types.
pub trait HttpTransactionFactory {
    /// `HttpCache`, the cache behind this factory.
    type Cache;
    /// `HttpNetworkSession`, the session behind this factory.
    type Session;

    /// `CreateTransaction`.
    fn create_transaction(&mut self, priority: RequestPriority) -> Box<dyn HttpTransaction>;

    /// `GetCache`. `None` where C++ returns a null pointer.
    fn get_cache(&mut self) -> Option<&mut Self::Cache>;

    /// `GetSession`. `None` where C++ returns a null pointer.
    fn get_session(&mut self) -> Option<&mut Self::Session>;
}
