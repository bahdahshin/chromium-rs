// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/update_service_internal.h`.

/// `updater::RpcError`.
pub type RpcError = i32;

/// `updater::UpdateServiceInternal`: the internal service of the updater. Its
/// callbacks run on the caller's sequence.
pub trait UpdateServiceInternal {
    fn run(&self, callback: Box<dyn FnOnce()>);
    fn hello(&self, callback: Box<dyn FnOnce()>);
}
