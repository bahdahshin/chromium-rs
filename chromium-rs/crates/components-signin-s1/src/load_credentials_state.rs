// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/load_credentials_state.h`.

/// The state of loading the refresh tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoadCredentialsState {
    NotStarted,
    InProgress,
    FinishedWithSuccess,
    FinishedWithDbCannotBeOpened,
    FinishedWithDbErrors,
    FinishedWithDecryptErrors,
    FinishedWithNoTokenForPrimaryAccount,
    FinishedWithUnknownErrors,
}
