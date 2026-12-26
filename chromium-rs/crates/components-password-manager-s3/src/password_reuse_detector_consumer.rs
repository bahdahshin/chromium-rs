// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/password_reuse_detector_consumer.h`.

use std::rc::Weak;

use components_password_manager_s2::browser::password_hash_data::PasswordHashData;

/// `PasswordReuseDetectorConsumer`. The C++ header names
/// `MatchingReusedCredential`, which no crate has in Rust yet, so the trait
/// takes its type as `C`.
pub trait PasswordReuseDetectorConsumer<C> {
    /// `OnReuseCheckDone`. See the C++ comment for the meaning of each
    /// argument.
    #[allow(clippy::too_many_arguments)]
    fn on_reuse_check_done(
        &mut self,
        is_reuse_found: bool,
        password_length: usize,
        reused_protected_password_hash: Option<PasswordHashData>,
        matching_reused_credentials: &[C],
        saved_passwords: i32,
        domain: &str,
        reused_password_hash: u64,
    );

    /// `AsWeakPtr`. `Weak` replaces `base::WeakPtr`. An implementation returns
    /// a `Weak` to the `Rc` that holds it.
    fn as_weak_ptr(&self) -> Weak<dyn PasswordReuseDetectorConsumer<C>>;
}
