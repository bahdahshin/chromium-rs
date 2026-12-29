// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_request_data_provider.h`.
//!
//! This file is an interface only. The implementation is not in this crate.

/// `ash::babelorca::TachyonRequestDataProvider`: the data that all Tachyon
/// requests have in common.
pub trait TachyonRequestDataProvider {
    /// Signs in to Tachyon, then calls `on_response_cb` with `true` on success and
    /// with `false` otherwise.
    fn signin_to_tachyon_and_respond(&mut self, on_response_cb: Box<dyn FnOnce(bool)>);

    /// The session id, if known.
    fn session_id(&self) -> Option<String>;

    /// The Tachyon token, if known.
    fn tachyon_token(&self) -> Option<String>;

    /// The group id, if known.
    fn group_id(&self) -> Option<String>;

    /// The email address of the sender, if known.
    fn sender_email(&self) -> Option<String>;
}
