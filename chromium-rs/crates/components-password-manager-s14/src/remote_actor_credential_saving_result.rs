// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/remote_actor/remote_actor_credential_saving_result.{h,cc}`.

use chromium_base::metrics::Histograms;
use components_password_manager_s15::remote_actor_utils::get_remote_actor_type_histogram_token;
use components_password_manager_s3::remote_actor_credential_sharing_policy::RemoteActorType;

/// `RemoteActorCredentialSavingResult`. The values are recorded as histogram
/// samples, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum RemoteActorCredentialSavingResult {
    OtherError = 0,
    Success = 1,
    UserIdentityOrSyncStateInvalid = 2,
    NoSyncOrAccountStorage = 3,
    BlockedByPolicy = 4,
    SharingServiceUnavailable = 5,
    SharingFailed = 6,
    CredentialAlreadyExists = 7,
    Cancelled = 8,
}

impl RemoteActorCredentialSavingResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Cancelled;
}

/// `RemoteActorCredentialSavingMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteActorCredentialSavingMode {
    GpmOnly,
    PassboxOnly,
    GpmAndPassbox,
}

/// `GetSaveModeHistogramSuffix()`. The suffix is kept as in the histogram names.
fn get_save_mode_histogram_suffix(save_mode: RemoteActorCredentialSavingMode) -> &'static str {
    match save_mode {
        RemoteActorCredentialSavingMode::GpmOnly => ".GpmOnly",
        RemoteActorCredentialSavingMode::PassboxOnly => ".PassboxOnly",
        RemoteActorCredentialSavingMode::GpmAndPassbox => ".GpmAndPassbox",
    }
}

/// `LogRemoteActorCredentialSavingResult()`. Records the result in the
/// `UmaHistogramEnumeration` histograms: the overall one, the one for the save
/// mode, the one for the actor type, and the one for both.
pub fn log_remote_actor_credential_saving_result(
    histograms: &Histograms,
    result: RemoteActorCredentialSavingResult,
    actor_type: Option<RemoteActorType>,
    save_mode: Option<RemoteActorCredentialSavingMode>,
) {
    let sample = result as i64;
    histograms.record("PasswordManager.RemoteActorCredentialSaving.Result", sample);

    let mode_suffix = save_mode.map_or("", get_save_mode_histogram_suffix);
    if !mode_suffix.is_empty() {
        histograms.record(
            &format!("PasswordManager.RemoteActorCredentialSaving{mode_suffix}.Result"),
            sample,
        );
    }

    if let Some(actor_type) = actor_type {
        let actor_token = get_remote_actor_type_histogram_token(actor_type);
        histograms.record(
            &format!("PasswordManager.RemoteActorCredentialSaving.{actor_token}.Result"),
            sample,
        );
        if !mode_suffix.is_empty() {
            histograms.record(
                &format!(
                    "PasswordManager.RemoteActorCredentialSaving.{actor_token}{mode_suffix}.Result"
                ),
                sample,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_overall_mode_and_actor_histograms() {
        let histograms = Histograms::default();
        log_remote_actor_credential_saving_result(
            &histograms,
            RemoteActorCredentialSavingResult::Success,
            Some(RemoteActorType::Gemini),
            Some(RemoteActorCredentialSavingMode::GpmAndPassbox),
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSaving.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSaving.GpmAndPassbox.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSaving.Gemini.Result"),
            vec![1]
        );
        assert_eq!(
            histograms
                .samples("PasswordManager.RemoteActorCredentialSaving.Gemini.GpmAndPassbox.Result"),
            vec![1]
        );
        assert_eq!(
            histograms.total("PasswordManager.RemoteActorCredentialSaving.Result"),
            1
        );
    }

    #[test]
    fn records_only_overall_histogram_without_mode_or_actor() {
        let histograms = Histograms::default();
        log_remote_actor_credential_saving_result(
            &histograms,
            RemoteActorCredentialSavingResult::Cancelled,
            None,
            None,
        );
        assert_eq!(
            histograms.samples("PasswordManager.RemoteActorCredentialSaving.Result"),
            vec![8]
        );
        assert_eq!(
            histograms.total("PasswordManager.RemoteActorCredentialSaving.GpmOnly.Result"),
            0
        );
        assert_eq!(
            histograms.total("PasswordManager.RemoteActorCredentialSaving.Search.Result"),
            0
        );
    }

    #[test]
    fn mode_suffixes_match_histogram_names() {
        assert_eq!(
            get_save_mode_histogram_suffix(RemoteActorCredentialSavingMode::GpmOnly),
            ".GpmOnly"
        );
        assert_eq!(
            get_save_mode_histogram_suffix(RemoteActorCredentialSavingMode::PassboxOnly),
            ".PassboxOnly"
        );
        assert_eq!(
            get_save_mode_histogram_suffix(RemoteActorCredentialSavingMode::GpmAndPassbox),
            ".GpmAndPassbox"
        );
    }
}
