// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/signin/public/identity_manager/diagnostics_provider.h`.

use chromium_base::time::TimeDelta;

use crate::load_credentials_state::LoadCredentialsState;

/// Reports the state of the identity manager for diagnostics.
pub trait DiagnosticsProvider {
    fn get_detailed_state_of_loading_of_refresh_tokens(&self) -> LoadCredentialsState;
    fn get_delay_before_making_access_token_requests(&self) -> TimeDelta;
    fn get_delay_before_making_cookie_requests(&self) -> TimeDelta;
}
