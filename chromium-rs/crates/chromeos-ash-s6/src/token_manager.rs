// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/token_manager.h`.
//!
//! This file is an interface only. The implementation is in `token_manager_impl`.

/// `ash::babelorca::TokenManager`.
pub trait TokenManager {
    /// `GetTokenString`: the token if it has been fetched and has not expired,
    /// otherwise `None`. C++ returns a pointer to the stored string. This
    /// returns a copy, so that the stored token can stay in shared state.
    fn get_token_string(&mut self) -> Option<String>;

    /// `GetFetchedVersion`: 0 means no token has been fetched.
    fn get_fetched_version(&mut self) -> i32;

    /// `ForceFetchToken`: `success_callback` is called with `true` when the
    /// fetch succeeds and `false` when it fails.
    fn force_fetch_token(&mut self, success_callback: Box<dyn FnOnce(bool)>);
}
