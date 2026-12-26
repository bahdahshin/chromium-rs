// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/client_cert_store.h`, the interface of `ClientCertStore`.
//!
//! The C++ class has only a pure virtual method, so it is a trait. The
//! implementations are in other files, which are not in this crate.

use std::sync::Arc;

use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;

use crate::client_cert_identity::ClientCertIdentityList;

/// Gets client certificates for a server's request, `ClientCertStore`.
pub trait ClientCertStore {
    /// Gets the client certs that match `cert_request_info` and passes them to
    /// `callback`. The callback may be called synchronously. If the store is
    /// destroyed, the callback is not called.
    fn get_client_certs(
        &self,
        cert_request_info: Arc<SSLCertRequestInfo>,
        callback: Box<dyn FnOnce(ClientCertIdentityList) + Send>,
    );
}
