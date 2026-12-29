// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/credentials_mode.{h,cc}`.

use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;

/// `GetOmitCredentialsModeForGaiaRequests`: the credentials mode of requests to
/// Gaia, with the workaround for bug 775438.
pub fn get_omit_credentials_mode_for_gaia_requests() -> CredentialsMode {
    CredentialsMode::kOmitBug_775438_Workaround
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaia_requests_use_the_775438_workaround_mode() {
        assert_eq!(
            get_omit_credentials_mode_for_gaia_requests(),
            CredentialsMode::kOmitBug_775438_Workaround
        );
        assert_ne!(
            get_omit_credentials_mode_for_gaia_requests(),
            CredentialsMode::kOmit
        );
    }
}
