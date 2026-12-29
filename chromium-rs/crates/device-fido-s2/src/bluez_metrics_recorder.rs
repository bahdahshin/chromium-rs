// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/bluez/metrics_recorder.h` and `.cc`: the metrics of the
//! BlueZ connections to a service, and the reasons for their failure.
//!
//! The error strings of BlueZ are bytes in C++. They are searched as bytes here,
//! so that a message that is not UTF-8 is searched in the same way.

use chromeos_ash_s8::uma::uma_histogram_enumeration;

/// `bluetooth::ConnectToServiceInsecurelyResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConnectToServiceInsecurelyResult {
    /// `kSuccess`.
    Success = 0,
    /// `kInvalidArgumentsError`.
    InvalidArgumentsError = 1,
    /// `kInProgressError`.
    InProgressError = 2,
    /// `kAlreadyExistsError`.
    AlreadyExistsError = 3,
    /// `kNotSupportedError`.
    NotSupportedError = 4,
    /// `kNotConnectedError`.
    NotConnectedError = 5,
    /// `kAlreadyConnectedError`.
    AlreadyConnectedError = 6,
    /// `kNotAvailableError`.
    NotAvailableError = 7,
    /// `kDoesNotExistError`.
    DoesNotExistError = 8,
    /// `kNotAuthorizedError`.
    NotAuthorizedError = 9,
    /// `kNotPermittedError`.
    NotPermittedError = 10,
    /// `kNoSuchAdapterError`.
    NoSuchAdapterError = 11,
    /// `kAgentNotAvailableError`.
    AgentNotAvailableError = 12,
    /// `kNotReadyError`.
    NotReadyError = 13,
    /// `kFailedError`.
    FailedError = 14,
    /// `kMojoReceivingPipeError`.
    MojoReceivingPipeError = 15,
    /// `kMojoSendingPipeError`.
    MojoSendingPipeError = 16,
    /// `kCouldNotConnectError`.
    CouldNotConnectError = 17,
    /// `kUnknownError`.
    UnknownError = 18,
}

impl ConnectToServiceInsecurelyResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnknownError;
}

/// `bluetooth::ConnectToServiceFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ConnectToServiceFailureReason {
    /// `kReasonConnectionAlreadyConnected`.
    ReasonConnectionAlreadyConnected = 0,
    /// `kReasonPageTimeout`.
    ReasonPageTimeout = 1,
    /// `kReasonProfileUnavailable`.
    ReasonProfileUnavailable = 2,
    /// `kReasonSdpSearch`.
    ReasonSdpSearch = 3,
    /// `kReasonCreateSocket`.
    ReasonCreateSocket = 4,
    /// `kReasonInvalidArgument`.
    ReasonInvalidArgument = 5,
    /// `kReasonAdapterNotPowered`.
    ReasonAdapterNotPowered = 6,
    /// `kReasonNotSupported`.
    ReasonNotSupported = 7,
    /// `kReasonBadSocket`.
    ReasonBadSocket = 8,
    /// `kReasonMemoryAllocation`.
    ReasonMemoryAllocation = 9,
    /// `kReasonBusy`.
    ReasonBusy = 10,
    /// `kReasonConcurrentConnectionLimit`.
    ReasonConcurrentConnectionLimit = 11,
    /// `kReasonTimeout`.
    ReasonTimeout = 12,
    /// `kReasonRefused`.
    ReasonRefused = 13,
    /// `kReasonAbortedByRemote`.
    ReasonAbortedByRemote = 14,
    /// `kReasonAbortedByLocal`.
    ReasonAbortedByLocal = 15,
    /// `kReasonLmpProtocolError`.
    ReasonLmpProtocolError = 16,
    /// `kReasonCanceled`.
    ReasonCanceled = 17,
    /// `kReasonUnknown`.
    ReasonUnknown = 18,
}

impl ConnectToServiceFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ReasonUnknown;
}

const BLUEZ_INVALID_ARGUMENTS_ERROR: &str = "org.bluez.Error.InvalidArguments";
const BLUEZ_IN_PROGRESS_ERROR: &str = "org.bluez.Error.InProgress";
const BLUEZ_ALREADY_EXISTS_ERROR: &str = "org.bluez.Error.AlreadyExists";
const BLUEZ_NOT_SUPPORTED_ERROR: &str = "org.bluez.Error.NotSupported";
const BLUEZ_NOT_CONNECTED_ERROR: &str = "org.bluez.Error.NotConnected";
const BLUEZ_ALREADY_CONNECTED_ERROR: &str = "org.bluez.Error.AlreadyConnected";
const BLUEZ_NOT_AVAILABLE_ERROR: &str = "org.bluez.Error.NotAvailable";
const BLUEZ_DOES_NOT_EXIST_ERROR: &str = "org.bluez.Error.DoesNotExist";
const BLUEZ_NOT_AUTHORIZED_ERROR: &str = "org.bluez.Error.NotAuthorized";
const BLUEZ_NOT_PERMITTED_ERROR: &str = "org.bluez.Error.NotPermitted";
const BLUEZ_NO_SUCH_ADAPTER_ERROR: &str = "org.bluez.Error.NoSuchAdapter";
const BLUEZ_AGENT_NOT_AVAILABLE_ERROR: &str = "org.bluez.Error.AgentNotAvailable";
const BLUEZ_NOT_READY_ERROR: &str = "org.bluez.Error.NotReady";
const BLUEZ_FAILED_ERROR: &str = "org.bluez.Error.Failed";
const BLUEZ_CONNECTION_ALREADY_CONNECTED: &str = "br-connection-already-connected";
const BLUEZ_PAGE_TIMEOUT: &str = "br-connection-page-timeout";
const BLUEZ_PROFILE_UNAVAILABLE: &str = "br-connection-profile-unavailable";
const BLUEZ_SDP_SEARCH: &str = "br-connection-sdp-search";
const BLUEZ_CREATE_SOCKET: &str = "br-connection-create-socket";
const BLUEZ_INVALID_ARGUMENT: &str = "br-connection-invalid-argument";
const BLUEZ_ADAPTER_NOT_POWERED: &str = "br-connection-adapter-not-powered";
const BLUEZ_NOT_SUPPORTED: &str = "br-connection-not-supported";
const BLUEZ_BAD_SOCKET: &str = "br-connection-bad-socket";
const BLUEZ_MEMORY_ALLOCATION: &str = "br-connection-memory-allocation";
const BLUEZ_BUSY: &str = "br-connection-busy";
const BLUEZ_CONCURRENT_CONNECTION_LIMIT: &str = "br-connection-concurrent-connection-limit";
const BLUEZ_TIMEOUT: &str = "br-connection-timeout";
const BLUEZ_REFUSED: &str = "br-connection-refused";
const BLUEZ_ABORTED_BY_REMOTE: &str = "br-connection-aborted-by-remote";
const BLUEZ_ABORTED_BY_LOCAL: &str = "br-connection-aborted-by-local";
const BLUEZ_LMP_PROTOCOL_ERROR: &str = "br-connection-lmp-protocol-error";
const BLUEZ_CANCELED: &str = "br-connection-canceled";
const BLUEZ_UNKNOWN: &str = "br-connection-unknown";

/// `std::string::contains(const char*)` on bytes. An empty `needle` is always
/// found.
fn contains(haystack: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    needle.is_empty()
        || haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `ExtractResultFromErrorString`: the result of the BlueZ error in
/// `error_string`, or `None` if it is not one of the known errors.
pub fn extract_result_from_error_string(
    error_string: &[u8],
) -> Option<ConnectToServiceInsecurelyResult> {
    use ConnectToServiceInsecurelyResult as R;
    let table = [
        (BLUEZ_INVALID_ARGUMENTS_ERROR, R::InvalidArgumentsError),
        (BLUEZ_IN_PROGRESS_ERROR, R::InProgressError),
        (BLUEZ_ALREADY_EXISTS_ERROR, R::AlreadyExistsError),
        (BLUEZ_NOT_SUPPORTED_ERROR, R::NotSupportedError),
        (BLUEZ_NOT_CONNECTED_ERROR, R::NotConnectedError),
        (BLUEZ_ALREADY_CONNECTED_ERROR, R::AlreadyConnectedError),
        (BLUEZ_NOT_AVAILABLE_ERROR, R::NotAvailableError),
        (BLUEZ_DOES_NOT_EXIST_ERROR, R::DoesNotExistError),
        (BLUEZ_NOT_AUTHORIZED_ERROR, R::NotAuthorizedError),
        (BLUEZ_NOT_PERMITTED_ERROR, R::NotPermittedError),
        (BLUEZ_NO_SUCH_ADAPTER_ERROR, R::NoSuchAdapterError),
        (BLUEZ_AGENT_NOT_AVAILABLE_ERROR, R::AgentNotAvailableError),
        (BLUEZ_NOT_READY_ERROR, R::NotReadyError),
        (BLUEZ_FAILED_ERROR, R::FailedError),
    ];
    // The first name that is found decides, in the order of the table.
    table
        .into_iter()
        .find(|(name, _)| contains(error_string, name))
        .map(|(_, result)| result)
}

/// `ExtractFailureReasonFromErrorString`: the failure reason in `error_string`.
/// Anything that is not known is `ReasonUnknown`.
pub fn extract_failure_reason_from_error_string(
    error_string: &[u8],
) -> ConnectToServiceFailureReason {
    use ConnectToServiceFailureReason as F;
    let table = [
        (
            BLUEZ_CONNECTION_ALREADY_CONNECTED,
            F::ReasonConnectionAlreadyConnected,
        ),
        (BLUEZ_PAGE_TIMEOUT, F::ReasonPageTimeout),
        (BLUEZ_PROFILE_UNAVAILABLE, F::ReasonProfileUnavailable),
        (BLUEZ_SDP_SEARCH, F::ReasonSdpSearch),
        (BLUEZ_CREATE_SOCKET, F::ReasonCreateSocket),
        (BLUEZ_INVALID_ARGUMENT, F::ReasonInvalidArgument),
        (BLUEZ_ADAPTER_NOT_POWERED, F::ReasonAdapterNotPowered),
        (BLUEZ_NOT_SUPPORTED, F::ReasonNotSupported),
        (BLUEZ_BAD_SOCKET, F::ReasonBadSocket),
        (BLUEZ_MEMORY_ALLOCATION, F::ReasonMemoryAllocation),
        (BLUEZ_BUSY, F::ReasonBusy),
        (
            BLUEZ_CONCURRENT_CONNECTION_LIMIT,
            F::ReasonConcurrentConnectionLimit,
        ),
        (BLUEZ_TIMEOUT, F::ReasonTimeout),
        (BLUEZ_REFUSED, F::ReasonRefused),
        (BLUEZ_ABORTED_BY_REMOTE, F::ReasonAbortedByRemote),
        (BLUEZ_ABORTED_BY_LOCAL, F::ReasonAbortedByLocal),
        (BLUEZ_LMP_PROTOCOL_ERROR, F::ReasonLmpProtocolError),
        (BLUEZ_CANCELED, F::ReasonCanceled),
        (BLUEZ_UNKNOWN, F::ReasonUnknown),
    ];
    table
        .into_iter()
        .find(|(name, _)| contains(error_string, name))
        .map_or(F::ReasonUnknown, |(_, reason)| reason)
}

/// `RecordConnectToServiceInsecurelyResult`.
pub fn record_connect_to_service_insecurely_result(result: ConnectToServiceInsecurelyResult) {
    uma_histogram_enumeration(
        "Bluetooth.Linux.ConnectToServiceInsecurelyResult",
        i64::from(result as i32),
    );
}

/// `RecordConnectToServiceFailureReason`.
pub fn record_connect_to_service_failure_reason(reason: ConnectToServiceFailureReason) {
    uma_histogram_enumeration(
        "Bluetooth.Linux.ConnectToService.FailureReason",
        i64::from(reason as i32),
    );
}

/// `RecordBondedConnectToServiceFailureReason`.
pub fn record_bonded_connect_to_service_failure_reason(reason: ConnectToServiceFailureReason) {
    uma_histogram_enumeration(
        "Bluetooth.Linux.ConnectToService.Bonded.FailureReason",
        i64::from(reason as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s8::uma::histograms;

    #[test]
    fn error_string_results() {
        assert_eq!(
            extract_result_from_error_string(b"org.bluez.Error.Failed: oops"),
            Some(ConnectToServiceInsecurelyResult::FailedError)
        );
        assert_eq!(
            extract_result_from_error_string(b"org.bluez.Error.NotReady"),
            Some(ConnectToServiceInsecurelyResult::NotReadyError)
        );
        assert_eq!(
            extract_result_from_error_string(b"br-connection-busy"),
            None
        );
        assert_eq!(extract_result_from_error_string(b""), None);
    }

    #[test]
    fn error_string_failure_reasons() {
        assert_eq!(
            extract_failure_reason_from_error_string(b"br-connection-page-timeout"),
            ConnectToServiceFailureReason::ReasonPageTimeout
        );
        assert_eq!(
            extract_failure_reason_from_error_string(b"br-connection-busy"),
            ConnectToServiceFailureReason::ReasonBusy
        );
        assert_eq!(
            extract_failure_reason_from_error_string(b"something else"),
            ConnectToServiceFailureReason::ReasonUnknown
        );
        // Bytes that are not UTF-8 are searched as they are.
        assert_eq!(
            extract_failure_reason_from_error_string(b"\xff br-connection-refused \xfe"),
            ConnectToServiceFailureReason::ReasonRefused
        );
    }

    #[test]
    fn records_the_enumerators() {
        record_connect_to_service_insecurely_result(ConnectToServiceInsecurelyResult::FailedError);
        record_connect_to_service_failure_reason(ConnectToServiceFailureReason::ReasonBusy);
        record_bonded_connect_to_service_failure_reason(ConnectToServiceFailureReason::ReasonBusy);
        let histograms = histograms();
        assert_eq!(
            histograms.count("Bluetooth.Linux.ConnectToServiceInsecurelyResult", 14),
            1
        );
        assert_eq!(
            histograms.count("Bluetooth.Linux.ConnectToService.FailureReason", 10),
            1
        );
        assert_eq!(
            histograms.count("Bluetooth.Linux.ConnectToService.Bonded.FailureReason", 10),
            1
        );
        assert_eq!(ConnectToServiceInsecurelyResult::MAX_VALUE as i32, 18);
        assert_eq!(ConnectToServiceFailureReason::MAX_VALUE as i32, 18);
    }
}
