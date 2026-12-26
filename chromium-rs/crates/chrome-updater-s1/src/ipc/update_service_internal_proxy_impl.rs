// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/ipc/update_service_internal_proxy_impl.h`.

use crate::update_service_internal::RpcError;

/// `updater::UpdateServiceInternalProxyImpl`: calls the internal service in
/// another process. Each callback gets the RPC error, if there was one.
pub trait UpdateServiceInternalProxyImpl {
    fn run(&self, callback: Box<dyn FnOnce(Option<RpcError>)>);
    fn hello(&self, callback: Box<dyn FnOnce(Option<RpcError>)>);
}
