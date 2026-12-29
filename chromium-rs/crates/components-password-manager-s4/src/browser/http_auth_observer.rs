// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/http_auth_observer.h`.

/// `password_manager::HttpAuthObserver`: receives the credentials that the
/// model has matched to a pending HTTP auth login prompt.
///
/// The C++ destructor is protected, so an observer is only dropped as a
/// concrete type, never through this trait.
pub trait HttpAuthObserver {
    /// Called by the model when the credentials have been identified as a match
    /// for the pending login prompt.
    fn on_autofill_data_available(&self, username: &[u16], password: &[u16]);

    /// Called by the model when the login model is being destroyed.
    fn on_login_model_destroying(&self);
}
