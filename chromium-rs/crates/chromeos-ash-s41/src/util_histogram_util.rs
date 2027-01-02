// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/util/histogram_util.h` and
//! `.cc`.
//!
//! `base::UmaHistogramEnumeration` writes to the histograms of the caller, which
//! are taken as a parameter. Each enum value is recorded as its number.

use chromium_base::metrics::Histograms;
use chromium_mojom::chromeos::ash::services::nearby::public::mojom::nearby_connections_types::Status;

/// `RecordStartDiscoveryResult`.
pub fn record_start_discovery_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.StartDiscovery",
        status as i64,
    );
}

/// `RecordInjectEndpointResult`.
pub fn record_inject_endpoint_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.InjectEndpoint",
        status as i64,
    );
}

/// `RecordStopDiscoveryResult`.
pub fn record_stop_discovery_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.StopDiscovery",
        status as i64,
    );
}

/// `RecordRequestConnectionResult`.
pub fn record_request_connection_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.RequestConnection",
        status as i64,
    );
}

/// `RecordAcceptConnectionResult`.
pub fn record_accept_connection_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.AcceptConnection",
        status as i64,
    );
}

/// `RecordSendPayloadResult`.
pub fn record_send_payload_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.SendPayload",
        status as i64,
    );
}

/// `RecordDisconnectFromEndpointResult`.
pub fn record_disconnect_from_endpoint_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.DisconnectFromEndpoint",
        status as i64,
    );
}

/// `RecordRegisterPayloadFilesResult`.
pub fn record_register_payload_files_result(histograms: &Histograms, status: Status) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.OperationResult.RegisterPayloadFiles",
        status as i64,
    );
}

/// `FileAction`. Keep in sync with `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    /// `kRegisteredFileReceived`.
    RegisteredFileReceived = 0,
    /// `kUnexpectedFileReceived`. Also `kMaxValue`.
    UnexpectedFileReceived = 1,
}

/// `LogFileAction`.
pub fn log_file_action(histograms: &Histograms, file_action: FileAction) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.FileAction",
        file_action as i64,
    );
}

/// `FileTransferResult`. Keep in sync with `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileTransferResult {
    /// `kFileTransferSuccess`.
    FileTransferSuccess = 0,
    /// `kFileTransferFailure`.
    FileTransferFailure = 1,
    /// `kFileTransferCanceled`. Also `kMaxValue`.
    FileTransferCanceled = 2,
}

/// `LogFileTransferResult`.
pub fn log_file_transfer_result(histograms: &Histograms, file_transfer_result: FileTransferResult) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.FileTransferResult",
        file_transfer_result as i64,
    );
}

/// `MessageAction`. Keep in sync with `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageAction {
    /// `kMessageSent`.
    MessageSent = 0,
    /// `kMessageReceived`. Also `kMaxValue`.
    MessageReceived = 1,
}

/// `LogMessageAction`.
pub fn log_message_action(histograms: &Histograms, message_action: MessageAction) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.MessageAction",
        message_action as i64,
    );
}

/// `NearbyDisconnectionReason`. Keep in sync with `tools/metrics/histograms/enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NearbyDisconnectionReason {
    /// `kDisconnectionRequestedByClient`.
    DisconnectionRequestedByClient = 0,
    /// `kFailedDiscovery`.
    FailedDiscovery = 1,
    /// `kTimeoutDuringDiscovery`.
    TimeoutDuringDiscovery = 2,
    /// `kFailedRequestingConnection`.
    FailedRequestingConnection = 3,
    /// `kTimeoutDuringRequestConnection`.
    TimeoutDuringRequestConnection = 4,
    /// `kFailedAcceptingConnection`.
    FailedAcceptingConnection = 5,
    /// `kTimeoutDuringAcceptConnection`.
    TimeoutDuringAcceptConnection = 6,
    /// `kConnectionRejected`.
    ConnectionRejected = 7,
    /// `kTimeoutWaitingForConnectionAccepted`.
    TimeoutWaitingForConnectionAccepted = 8,
    /// `kSendMessageFailed`.
    SendMessageFailed = 9,
    /// `kReceivedUnexpectedPayloadType`.
    ReceivedUnexpectedPayloadType = 10,
    /// `kConnectionLost`.
    ConnectionLost = 11,
    /// `kNearbyProcessCrash`.
    NearbyProcessCrash = 12,
    /// `kNearbyProcessMojoDisconnection`.
    NearbyProcessMojoDisconnection = 13,
    /// `kReceivedUnregisteredFilePayload`. Also `kMaxValue`.
    ReceivedUnregisteredFilePayload = 14,
}

/// `RecordNearbyDisconnection`.
pub fn record_nearby_disconnection(histograms: &Histograms, reason: NearbyDisconnectionReason) {
    histograms.record(
        "MultiDevice.SecureChannel.Nearby.DisconnectionReason",
        reason as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_recorded_as_numbers() {
        let histograms = Histograms::default();
        log_file_action(&histograms, FileAction::UnexpectedFileReceived);
        log_file_transfer_result(&histograms, FileTransferResult::FileTransferCanceled);
        log_message_action(&histograms, MessageAction::MessageReceived);
        record_nearby_disconnection(
            &histograms,
            NearbyDisconnectionReason::ReceivedUnregisteredFilePayload,
        );
        assert_eq!(
            histograms.samples("MultiDevice.SecureChannel.Nearby.FileAction"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("MultiDevice.SecureChannel.Nearby.FileTransferResult"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("MultiDevice.SecureChannel.Nearby.MessageAction"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("MultiDevice.SecureChannel.Nearby.DisconnectionReason"),
            vec![14]
        );
    }

    #[test]
    fn operation_results_use_their_histogram_names() {
        let histograms = Histograms::default();
        record_start_discovery_result(&histograms, Status::kError);
        record_register_payload_files_result(&histograms, Status::kSuccess);
        assert_eq!(
            histograms.samples("MultiDevice.SecureChannel.Nearby.OperationResult.StartDiscovery"),
            vec![Status::kError as i64]
        );
        assert_eq!(
            histograms
                .samples("MultiDevice.SecureChannel.Nearby.OperationResult.RegisterPayloadFiles"),
            vec![0]
        );
    }
}
