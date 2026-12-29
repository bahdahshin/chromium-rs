// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_manual_authentication_result.{h,cc}`.

use chromium_base::metrics::Histograms;
use components_password_manager_s15::remote_actor_utils::get_remote_actor_type_histogram_token;
use components_password_manager_s3::remote_actor_credential_sharing_policy::RemoteActorType;

/// Outcome of a remote actor manual authentication request
/// (`chrome.requestAgentManualAuthentication`).
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum RemoteActorManualAuthenticationResult {
    OtherError = 0,
    Success = 1,
    AccountMismatch = 2,
    BlockedByPolicy = 3,
    Cancelled = 4,
    UploadFailed = 5,
    RequestAlreadyInProgress = 6,
}

/// `kMaxValue`.
pub const REMOTE_ACTOR_MANUAL_AUTHENTICATION_RESULT_MAX_VALUE: i64 =
    RemoteActorManualAuthenticationResult::RequestAlreadyInProgress as i64;

/// Records `result` to the aggregate
/// `PasswordManager.RemoteActorManualAuthentication.Result` histogram and to the
/// per-actor `PasswordManager.RemoteActorManualAuthentication.{ActorType}.Result`
/// histogram. The histograms are passed in, as `UmaHistogramEnumeration` takes
/// no sink of its own.
pub fn log_remote_actor_manual_authentication_result(
    histograms: &Histograms,
    result: RemoteActorManualAuthenticationResult,
    actor_type: RemoteActorType,
) {
    let sample = result as i64;
    histograms.record(
        "PasswordManager.RemoteActorManualAuthentication.Result",
        sample,
    );
    let name = format!(
        "PasswordManager.RemoteActorManualAuthentication.{}.Result",
        get_remote_actor_type_histogram_token(actor_type)
    );
    histograms.record(&name, sample);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_to_aggregate_and_per_actor_histograms() {
        let histograms = Histograms::default();
        log_remote_actor_manual_authentication_result(
            &histograms,
            RemoteActorManualAuthenticationResult::Cancelled,
            RemoteActorType::Gemini,
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorManualAuthentication.Result"),
            vec![4]
        );
        let token = get_remote_actor_type_histogram_token(RemoteActorType::Gemini);
        assert_eq!(
            histograms.samples(&format!(
                "PasswordManager.RemoteActorManualAuthentication.{token}.Result"
            )),
            vec![4]
        );
    }

    #[test]
    fn max_value_is_last_entry() {
        assert_eq!(REMOTE_ACTOR_MANUAL_AUTHENTICATION_RESULT_MAX_VALUE, 6);
    }
}
