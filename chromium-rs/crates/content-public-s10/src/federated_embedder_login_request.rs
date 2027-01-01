// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webid/federated_embedder_login_request.h`.
//!
//! The class is a `WebContentsUserData` and a `WebContentsObserver`. Its
//! `Set`, `Get`, `Remove`, and observer and timer members are defined in a `.cc`
//! file outside this slice and are not ported here. The inline members and the
//! result callback are ported.

use url_s3::origin::Origin;

/// `content::webid::FederatedEmbedderLoginRequest`. `R` is the
/// `FederatedLoginResult` enum, which is defined outside this header.
pub struct FederatedEmbedderLoginRequest<R> {
    idp_origin: Origin,
    account_id: String,
    on_federated_result_received_callback: Option<Box<dyn FnOnce(R)>>,
}

impl<R> FederatedEmbedderLoginRequest<R> {
    /// The constructor. `callback` runs once with the result.
    pub fn new(idp_origin: Origin, account_id: String, callback: Box<dyn FnOnce(R)>) -> Self {
        Self {
            idp_origin,
            account_id,
            on_federated_result_received_callback: Some(callback),
        }
    }

    /// `idp_origin()`.
    pub fn idp_origin(&self) -> &Origin {
        &self.idp_origin
    }

    /// `account_id()`.
    pub fn account_id(&self) -> &str {
        &self.account_id
    }

    /// `OnFederatedResultReceived(result)`: runs the callback once.
    pub fn on_federated_result_received(&mut self, result: R) {
        if let Some(callback) = self.on_federated_result_received_callback.take() {
            callback(result);
        }
    }
}
