// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/syncer.h` and `.cc`.
//!
//! Only part of the class is here. The sync cycle methods (`NormalSyncShare`,
//! `ConfigureSyncShare`, `PollSyncShare` and their helpers) run on
//! `SyncCycle`, `GetUpdatesProcessor` and the commit processors. None of them
//! has a crate, and their sources are in no slice, so those methods are not
//! ported. See the crate documentation.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_sync_base_2::{data_type_to_histogram_suffix, DataTypeSet};
use components_sync_s1::engine::cancelation_signal::CancelationSignal;
use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
use components_sync_s2::engine::syncer_error::{SyncerError, SyncerErrorType};
use components_sync_s2::engine::update_handler::NudgedUpdateResult;

/// `SyncerErrorValueForUma`: the values of the UMA histograms for a sync result.
///
/// The C++ comments the deprecated values out, and they are left out here too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncerErrorValueForUma {
    /// Connectivity failure.
    NetworkConnectionUnavailable = 2,
    /// Non-auth HTTP error.
    HttpError = 4,
    HttpAuthError = 5,
    /// Based on the values returned by the server. Most are defined in
    /// sync.proto.
    ServerReturnUnknownError = 7,
    ServerReturnThrottled = 8,
    ServerReturnTransientError = 9,
    ServerReturnMigrationDone = 10,
    ServerReturnNotMyBirthday = 12,
    ServerReturnConflict = 13,
    ProtocolViolationError = 14,
    ServerReturnDisabledByAdmin = 15,
    ServerReturnClientDataObsolete = 18,
    /// Was reported as `ServerReturnClientDataObsolete` until M133.
    ServerReturnEncryptionObsolete = 19,
    SyncerOk = 22,
    ServerReturnInvalidMessage = 23,
}

impl SyncerErrorValueForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ServerReturnInvalidMessage;
}

/// `GetSyncerErrorValueForUma(SyncProtocolErrorType)`.
///
/// Returns `None` for `SYNC_SUCCESS` and `PARTIAL_FAILURE`, which the C++
/// reaches with `NOTREACHED()`.
pub fn get_syncer_error_value_for_uma_protocol(
    protocol_error: SyncProtocolErrorType,
) -> Option<SyncerErrorValueForUma> {
    use SyncProtocolErrorType as P;
    Some(match protocol_error {
        P::SyncSuccess | P::PartialFailure => return None,
        P::NotMyBirthday => SyncerErrorValueForUma::ServerReturnNotMyBirthday,
        P::Throttled => SyncerErrorValueForUma::ServerReturnThrottled,
        P::TransientError => SyncerErrorValueForUma::ServerReturnTransientError,
        P::MigrationDone => SyncerErrorValueForUma::ServerReturnMigrationDone,
        P::DisabledByAdmin => SyncerErrorValueForUma::ServerReturnDisabledByAdmin,
        P::ClientDataObsolete => SyncerErrorValueForUma::ServerReturnClientDataObsolete,
        P::EncryptionObsolete => SyncerErrorValueForUma::ServerReturnEncryptionObsolete,
        P::UnknownError => SyncerErrorValueForUma::ServerReturnUnknownError,
        P::Conflict => SyncerErrorValueForUma::ServerReturnConflict,
        P::InvalidMessage => SyncerErrorValueForUma::ServerReturnInvalidMessage,
    })
}

/// `GetSyncerErrorValueForUma(const SyncerError&)`.
///
/// Returns `None` only where the protocol mapping does.
pub fn get_syncer_error_value_for_uma(error: &SyncerError) -> Option<SyncerErrorValueForUma> {
    match error.type_() {
        SyncerErrorType::Success => Some(SyncerErrorValueForUma::SyncerOk),
        SyncerErrorType::NetworkError => Some(SyncerErrorValueForUma::NetworkConnectionUnavailable),
        SyncerErrorType::HttpError => {
            if error.get_http_error_or_die().0 == 401 {
                Some(SyncerErrorValueForUma::HttpAuthError)
            } else {
                Some(SyncerErrorValueForUma::HttpError)
            }
        }
        SyncerErrorType::ProtocolError => {
            get_syncer_error_value_for_uma_protocol(error.get_protocol_error_or_die())
        }
        SyncerErrorType::ProtocolViolationError => {
            Some(SyncerErrorValueForUma::ProtocolViolationError)
        }
    }
}

/// `SyncerErrorToNudgedUpdateResult`. Returns `None` for a success, which the
/// C++ reaches with `NOTREACHED()`.
pub fn syncer_error_to_nudged_update_result(error: &SyncerError) -> Option<NudgedUpdateResult> {
    match error.type_() {
        SyncerErrorType::NetworkError => Some(NudgedUpdateResult::DownloadRequestNetworkError),
        SyncerErrorType::HttpError => {
            let status = error.get_http_error_or_die().0;
            if (400..500).contains(&status) {
                Some(NudgedUpdateResult::DownloadRequestClientHttpError)
            } else {
                // In practice this is a 5xx error, but any non-4xx HTTP error is
                // recorded here.
                Some(NudgedUpdateResult::DownloadRequestServerHttpError)
            }
        }
        // Every non-network error is a server error.
        SyncerErrorType::ProtocolError | SyncerErrorType::ProtocolViolationError => {
            Some(NudgedUpdateResult::DownloadRequestProtocolError)
        }
        SyncerErrorType::Success => None,
    }
}

/// `LogCommitResult`: records the response and, on success, the latency, for
/// all the types of the commit.
///
/// The C++ takes the latency from `TimeTicks::Now()`. Here the caller passes
/// the latency. A result without a UMA value records nothing, where the C++
/// reaches `NOTREACHED()`.
pub fn log_commit_result(
    histograms: &Histograms,
    error: &SyncerError,
    request_types: DataTypeSet,
    latency: TimeDelta,
) {
    const COMMIT_LATENCY_PREFIX: &str = "Sync.CommitLatency";
    const COMMIT_RESPONSE_PREFIX: &str = "Sync.CommitResponse";

    let value = get_syncer_error_value_for_uma(error);
    let record_response = |name: &str| {
        if let Some(value) = value {
            histograms.record(name, value as i64);
        }
    };
    record_response(COMMIT_RESPONSE_PREFIX);

    let success = error.type_() == SyncerErrorType::Success;
    if success {
        histograms.record(COMMIT_LATENCY_PREFIX, latency.in_millis());
    }
    for data_type in request_types.iter() {
        let suffix = data_type_to_histogram_suffix(data_type);
        record_response(&format!("{COMMIT_RESPONSE_PREFIX}.{suffix}"));
        if success {
            histograms.record(
                &format!("{COMMIT_LATENCY_PREFIX}.{suffix}"),
                latency.in_millis(),
            );
        }
    }
}

/// `Syncer`: runs sync cycles. Only the state and the exit check are here, see
/// the module documentation.
pub struct Syncer<'a> {
    cancelation_signal: &'a CancelationSignal,
    /// Whether the syncer is in the middle of a sync attempt. The cycle methods
    /// that set it are not ported.
    is_syncing: bool,
}

impl<'a> Syncer<'a> {
    /// `Syncer::Syncer`.
    pub fn new(cancelation_signal: &'a CancelationSignal) -> Self {
        Syncer {
            cancelation_signal,
            is_syncing: false,
        }
    }

    /// `Syncer::IsSyncing`.
    pub fn is_syncing(&self) -> bool {
        self.is_syncing
    }

    /// `Syncer::ExitRequested`: whether the cancelation signal is set.
    pub fn exit_requested(&self) -> bool {
        self.cancelation_signal.is_signalled()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_sync_base_2::DataType;
    use components_sync_s2::engine::sync_protocol_error::SyncProtocolErrorType;
    use components_sync_s2::engine::syncer_error::SyncerError;
    use net_http_s1::http_status_code::HttpStatusCode;

    #[test]
    fn maps_each_protocol_error_to_its_uma_value() {
        assert_eq!(
            get_syncer_error_value_for_uma_protocol(SyncProtocolErrorType::Throttled),
            Some(SyncerErrorValueForUma::ServerReturnThrottled)
        );
        assert_eq!(
            get_syncer_error_value_for_uma_protocol(SyncProtocolErrorType::EncryptionObsolete),
            Some(SyncerErrorValueForUma::ServerReturnEncryptionObsolete)
        );
        assert_eq!(
            get_syncer_error_value_for_uma_protocol(SyncProtocolErrorType::SyncSuccess),
            None
        );
    }

    #[test]
    fn maps_http_401_to_auth_error() {
        let auth = SyncerError::http_error(HttpStatusCode(401));
        assert_eq!(
            get_syncer_error_value_for_uma(&auth),
            Some(SyncerErrorValueForUma::HttpAuthError)
        );
        let server = SyncerError::http_error(HttpStatusCode(503));
        assert_eq!(
            get_syncer_error_value_for_uma(&server),
            Some(SyncerErrorValueForUma::HttpError)
        );
    }

    #[test]
    fn nudged_result_for_http_errors_splits_client_and_server() {
        assert_eq!(
            syncer_error_to_nudged_update_result(&SyncerError::http_error(HttpStatusCode(404))),
            Some(NudgedUpdateResult::DownloadRequestClientHttpError)
        );
        assert_eq!(
            syncer_error_to_nudged_update_result(&SyncerError::http_error(HttpStatusCode(500))),
            Some(NudgedUpdateResult::DownloadRequestServerHttpError)
        );
        assert_eq!(
            syncer_error_to_nudged_update_result(&SyncerError::network_error(-1)),
            Some(NudgedUpdateResult::DownloadRequestNetworkError)
        );
        assert_eq!(
            syncer_error_to_nudged_update_result(&SyncerError::success()),
            None
        );
    }

    #[test]
    fn log_commit_result_records_per_type_names() {
        let histograms = Histograms::default();
        let types = DataTypeSet::from_types(&[DataType::Bookmarks]);
        log_commit_result(
            &histograms,
            &SyncerError::success(),
            types,
            TimeDelta::from_millis(250),
        );
        assert_eq!(histograms.count("Sync.CommitResponse", 22), 1);
        assert_eq!(histograms.total("Sync.CommitLatency"), 1);
        assert_eq!(histograms.samples("Sync.CommitLatency"), vec![250]);
        let suffix = data_type_to_histogram_suffix(DataType::Bookmarks);
        assert_eq!(
            histograms.count(&format!("Sync.CommitResponse.{suffix}"), 22),
            1
        );
        assert_eq!(histograms.total(&format!("Sync.CommitLatency.{suffix}")), 1);
    }

    #[test]
    fn new_syncer_is_not_syncing_and_follows_the_signal() {
        let signal = CancelationSignal::new();
        let syncer = Syncer::new(&signal);
        assert!(!syncer.is_syncing());
        assert!(!syncer.exit_requested());
        signal.signal();
        assert!(syncer.exit_requested());
    }
}
