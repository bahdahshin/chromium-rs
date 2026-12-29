// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/invalidations/invalidation_service_delegate.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

/// `ash::boca::InvalidationServiceDelegate`.
pub trait InvalidationServiceDelegate {
    /// Uploads the FCM token. `on_token_uploaded_cb` is called with whether the
    /// upload succeeded.
    fn upload_token(&mut self, fcm_token: &str, on_token_uploaded_cb: Box<dyn FnOnce(bool)>);

    /// Called when an invalidation is received. `payload` is the data of the
    /// message, which can hold any bytes.
    fn on_invalidation_received(&mut self, payload: &[u8]);
}
