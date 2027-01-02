// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/client_cert_store_empty.h` and `net/ssl/client_cert_store_empty.cc`.
//!
//! `ClientCertStoreEmpty` is a store that has no client certificates. It passes
//! an empty list to its callback, at once.

use std::sync::Arc;

use net_cert_s3::client_cert_identity::ClientCertIdentityList;
use net_cert_s3::client_cert_store::ClientCertStore;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;

/// `net::ClientCertStoreEmpty`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ClientCertStoreEmpty;

impl ClientCertStoreEmpty {
    /// Creates the store.
    pub fn new() -> Self {
        Self
    }
}

impl ClientCertStore for ClientCertStoreEmpty {
    /// Passes an empty list to `callback`, without waiting.
    fn get_client_certs(
        &self,
        _cert_request_info: Arc<SSLCertRequestInfo>,
        callback: Box<dyn FnOnce(ClientCertIdentityList) + Send>,
    ) {
        callback(ClientCertIdentityList::new());
    }
}
