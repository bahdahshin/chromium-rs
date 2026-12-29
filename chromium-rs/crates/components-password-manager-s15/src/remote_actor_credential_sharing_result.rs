// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_sharing_result.cc`.

use chromium_base::metrics::Histograms;
use components_password_manager_s3::remote_actor_credential_sharing_policy::RemoteActorType;

use crate::remote_actor_utils::get_remote_actor_type_histogram_token;

/// `password_manager::RemoteActorCredentialSharingResult`. The values are
/// recorded in histograms, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteActorCredentialSharingResult {
    OtherError = 0,
    Success = 1,
    UserIdentityOrSyncStateInvalid = 2,
    NoSyncOrAccountStorage = 3,
    NoPasswordsFound = 4,
    UserCancelledDialog = 5,
    AuthenticatorFailed = 6,
    SharingServiceUnavailable = 7,
    SharingFailed = 8,
    RequestAlreadyInProgress = 9,
    BlockedByPolicy = 10,
}

/// `kMaxValue` of `RemoteActorCredentialSharingResult`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_RESULT_MAX_VALUE: RemoteActorCredentialSharingResult =
    RemoteActorCredentialSharingResult::BlockedByPolicy;

/// `password_manager::LogRemoteActorCredentialSharingResult`. Records the
/// result in the overall histogram, and in the histogram of `actor_type` when
/// there is one.
pub fn log_remote_actor_credential_sharing_result(
    histograms: &Histograms,
    result: RemoteActorCredentialSharingResult,
    actor_type: Option<RemoteActorType>,
) {
    let sample = result as i64;
    histograms.record(
        "PasswordManager.RemoteActorCredentialSharing.Result",
        sample,
    );
    if let Some(actor_type) = actor_type {
        let name = format!(
            "PasswordManager.RemoteActorCredentialSharing.{}.Result",
            get_remote_actor_type_histogram_token(actor_type)
        );
        histograms.record(&name, sample);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_overall_and_per_actor_histograms() {
        let histograms = Histograms::default();
        log_remote_actor_credential_sharing_result(
            &histograms,
            RemoteActorCredentialSharingResult::Success,
            Some(RemoteActorType::Gemini),
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSharing.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSharing.Gemini.Result"),
            vec![1]
        );
    }

    #[test]
    fn records_only_overall_without_actor_type() {
        let histograms = Histograms::default();
        log_remote_actor_credential_sharing_result(
            &histograms,
            RemoteActorCredentialSharingResult::BlockedByPolicy,
            None,
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSharing.Result"),
            vec![10]
        );
        assert_eq!(
            histograms.total("PasswordManager.RemoteActorCredentialSharing.Search.Result"),
            0
        );
    }
}
