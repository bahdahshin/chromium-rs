// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/base/consent_level.h`.

/// Which consent a client asks for. `Sync` is deprecated and kept only for the
/// flows that still use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConsentLevel {
    /// No specific consent required. Operations are allowed if the user is
    /// signed in to Chrome.
    Signin,
    /// Deprecated. Browser sync consent. It will be removed.
    Sync,
}
