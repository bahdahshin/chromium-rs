// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/host_connection_metrics_logger.h`
//! and `.cc`.
//!
//! The C++ records its histograms with the UMA macros. Here they go to the
//! [`Histograms`] that the caller passes in. The C++ unit tests for this class
//! use the same kind of test histograms.
//!
//! The enum values are the bucket numbers of the histograms, so they are kept.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s9::tether::active_host::{ActiveHost, ActiveHostChangeInfo, ActiveHostStatus};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};

use crate::default_clock::DefaultClock;

const CONNECTION_TO_HOST_RESULT_END_RESULT: &str =
    "InstantTethering.ConnectionToHostResult.EndResult";
const PROVISIONING_FAILURE_RATE: &str =
    "InstantTethering.ConnectionToHostResult.ProvisioningFailureRate";
const FAILURE: &str = "InstantTethering.ConnectionToHostResult.Failure";
const FAILURE_CLIENT_CONNECTION: &str =
    "InstantTethering.ConnectionToHostResult.Failure.ClientConnection";
const FAILURE_TETHERING_TIMEOUT: &str =
    "InstantTethering.ConnectionToHostResult.Failure.TetheringTimeout";
const CONNECT_TO_HOST_DURATION_BACKGROUND: &str =
    "InstantTethering.Performance.ConnectToHostDuration.Background";
const UNAVOIDABLE_ERROR: &str = "InstantTethering.ConnectionToHostResult.UnavoidableError";
const SUCCESS_RATE_BACKGROUND: &str =
    "InstantTethering.ConnectionToHostResult.SuccessRate.Background";

/// `HostConnectionMetricsLogger::ConnectionToHostResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionToHostResult {
    Success = 0,
    InternalError = 1,
    UserCancellation = 2,
    ProvisioningFailure = 3,
    NoCellularData = 4,
    TetheringUnsupported = 5,
    CancelledForNewerConnection = 6,
    TetherShutdownDuringConnection = 7,
}

/// `HostConnectionMetricsLogger::ConnectionToHostResult::MAX`.
const CONNECTION_TO_HOST_RESULT_MAX: i64 = 8;

/// `HostConnectionMetricsLogger::ConnectionToHostInternalError`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionToHostInternalError {
    UnknownError,
    ClientConnectionTimeout,
    ClientConnectionInternalError,
    ClientConnectionNetworkConnectionHandlerFailed,
    ClientConnectionNetworkStateWasNull,
    ClientConnectionWifiFailedToEnable,
    TetheringTimedOutFirstTimeSetupRequired,
    TetheringTimedOutFirstTimeSetupNotRequired,
    EnablingHotspotFailed,
    EnablingHotspotTimeout,
    NoResponse,
    InvalidHotspotCredentials,
    SuccessfulRequestButNoResponse,
    UnrecognizedResponseError,
    InvalidActiveExistingSoftApConfig,
    InvalidNewSoftApConfig,
    InvalidWifiApConfig,
}

/// `ConnectionToHostResult_ProvisioningFailureEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProvisioningFailureEventType {
    ProvisioningFailed = 0,
    Other = 1,
}

const PROVISIONING_FAILURE_MAX: i64 = 2;

/// `ConnectionToHostResult_SuccessEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SuccessEventType {
    Success = 0,
    Failure = 1,
}

const SUCCESS_MAX: i64 = 2;

/// `ConnectionToHostResult_UnavoidableErrorEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnavoidableErrorEventType {
    Other = 0,
    ProvisioningFailed = 1,
    UserCancellation = 2,
    TetheringUnsupported = 3,
    NoCellularData = 4,
    ShutDownDuringConnection = 5,
    CancelledForNewerConnectionAttempt = 6,
}

/// `ConnectionToHostResult_FailureEventType`. The C++ never records the values
/// 3 (`TetheringUnsupported`) and 4 (`NoCellData`), so they are not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureEventType {
    UnknownError = 0,
    TetheringTimedOut = 1,
    ClientConnectionError = 2,
    EnablingHotspotFailed = 5,
    EnablingHotspotTimeout = 6,
    NoResponse = 7,
    InvalidHotspotCredentials = 8,
    SuccessfulRequestButNoResponse = 9,
    UnrecognizedResponseError = 10,
    InvalidActiveExistingSoftApConfig = 11,
    InvalidNewSoftApConfig = 12,
    InvalidWifiApConfig = 13,
}

const FAILURE_MAX: i64 = 14;

/// `ConnectionToHostResult_FailureClientConnectionEventType`. The value 1
/// (`CanceledByUser`) is obsolete in the C++ and is not recorded, so it is not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureClientConnectionEventType {
    Timeout = 0,
    InternalError = 2,
    NetworkConnectionHandlerFailed = 3,
    NetworkStateWasNull = 4,
    WifiFailedToEnabled = 5,
}

const FAILURE_CLIENT_CONNECTION_MAX: i64 = 6;

/// `ConnectionToHostResult_FailureTetheringTimeoutEventType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailureTetheringTimeoutEventType {
    FirstTimeSetupWasRequired = 0,
    FirstTimeSetupWasNotRequired = 1,
}

const FAILURE_TETHERING_TIMEOUT_MAX: i64 = 2;

/// `UNAVOIDABLE_ERROR` maximum (`kMax`).
const UNAVOIDABLE_ERROR_MAX: i64 = 7;

/// `ash::tether::HostConnectionMetricsLogger`.
///
/// It observes the [`ActiveHost`] and times how long a connection to a host
/// takes. The observer list of the active host keeps only a weak reference, so
/// the logger is removed from it when its last `Rc` goes.
pub struct HostConnectionMetricsLogger {
    clock: RefCell<Rc<dyn Clock>>,
    histograms: Histograms,
    connect_to_host_start_time: Cell<Time>,
}

impl HostConnectionMetricsLogger {
    /// The constructor. It observes `active_host`, as the C++ constructor does
    /// with a `ScopedObservation`.
    pub fn new(active_host: &ActiveHost<'_>, histograms: Histograms) -> Rc<Self> {
        let logger = Rc::new(Self {
            clock: RefCell::new(Rc::new(DefaultClock)),
            histograms,
            connect_to_host_start_time: Cell::new(Time::default()),
        });
        let observer: Rc<dyn chromeos_ash_s9::tether::active_host::Observer> = logger.clone();
        active_host.add_observer(&observer);
        logger
    }

    /// `RecordConnectionToHostResult()`. `internal_error` must be set exactly
    /// when `result` is `InternalError`.
    ///
    /// # Panics
    ///
    /// Panics if `internal_error` is set for another result, or is missing for
    /// `InternalError`, as the C++ CHECK does.
    pub fn record_connection_to_host_result(
        &self,
        result: ConnectionToHostResult,
        _device_id: &str,
        internal_error: Option<ConnectionToHostInternalError>,
    ) {
        self.record_unavoidable_error(result);
        assert_eq!(
            internal_error.is_some(),
            result == ConnectionToHostResult::InternalError,
            "an internal error is given for InternalError only"
        );
        if let Some(error) = internal_error {
            self.record_internal_error(error);
        }

        self.histograms.record(
            CONNECTION_TO_HOST_RESULT_END_RESULT,
            i64::from(result as i32),
        );
        debug_assert!(i64::from(result as i32) < CONNECTION_TO_HOST_RESULT_MAX);

        // Preserves the legacy ProvisioningFailureRate metric: a provisioning
        // failure counts as such, and every other result counts as "other".
        let event = if result == ConnectionToHostResult::ProvisioningFailure {
            ProvisioningFailureEventType::ProvisioningFailed
        } else {
            ProvisioningFailureEventType::Other
        };
        self.record(
            PROVISIONING_FAILURE_RATE,
            event as i64,
            PROVISIONING_FAILURE_MAX,
        );
    }

    /// `RecordInternalError()`.
    fn record_internal_error(&self, internal_error: ConnectionToHostInternalError) {
        use ConnectionToHostInternalError as E;
        match internal_error {
            E::UnknownError => {
                self.record_connection_result_failure(FailureEventType::UnknownError)
            }
            E::ClientConnectionTimeout => self.record_connection_result_failure_client_connection(
                FailureClientConnectionEventType::Timeout,
            ),
            E::ClientConnectionInternalError => self
                .record_connection_result_failure_client_connection(
                    FailureClientConnectionEventType::InternalError,
                ),
            E::ClientConnectionWifiFailedToEnable => self
                .record_connection_result_failure_client_connection(
                    FailureClientConnectionEventType::WifiFailedToEnabled,
                ),
            E::ClientConnectionNetworkConnectionHandlerFailed => self
                .record_connection_result_failure_client_connection(
                    FailureClientConnectionEventType::NetworkConnectionHandlerFailed,
                ),
            E::ClientConnectionNetworkStateWasNull => self
                .record_connection_result_failure_client_connection(
                    FailureClientConnectionEventType::NetworkStateWasNull,
                ),
            E::TetheringTimedOutFirstTimeSetupRequired => self
                .record_connection_result_failure_tethering_timeout(
                    FailureTetheringTimeoutEventType::FirstTimeSetupWasRequired,
                ),
            E::TetheringTimedOutFirstTimeSetupNotRequired => self
                .record_connection_result_failure_tethering_timeout(
                    FailureTetheringTimeoutEventType::FirstTimeSetupWasNotRequired,
                ),
            E::EnablingHotspotFailed => {
                self.record_connection_result_failure(FailureEventType::EnablingHotspotFailed)
            }
            E::EnablingHotspotTimeout => {
                self.record_connection_result_failure(FailureEventType::EnablingHotspotTimeout)
            }
            E::NoResponse => self.record_connection_result_failure(FailureEventType::NoResponse),
            E::InvalidHotspotCredentials => {
                self.record_connection_result_failure(FailureEventType::InvalidHotspotCredentials)
            }
            E::SuccessfulRequestButNoResponse => self
                .record_connection_result_failure(FailureEventType::SuccessfulRequestButNoResponse),
            E::UnrecognizedResponseError => {
                self.record_connection_result_failure(FailureEventType::UnrecognizedResponseError)
            }
            E::InvalidActiveExistingSoftApConfig => self.record_connection_result_failure(
                FailureEventType::InvalidActiveExistingSoftApConfig,
            ),
            E::InvalidNewSoftApConfig => {
                self.record_connection_result_failure(FailureEventType::InvalidNewSoftApConfig)
            }
            E::InvalidWifiApConfig => {
                self.record_connection_result_failure(FailureEventType::InvalidWifiApConfig)
            }
        }
    }

    /// `RecordConnectionResultFailure()`.
    fn record_connection_result_failure(&self, event_type: FailureEventType) {
        self.record(FAILURE, event_type as i64, FAILURE_MAX);
    }

    /// `RecordConnectionResultFailureClientConnection()`. It also records the
    /// failure as a client connection error.
    fn record_connection_result_failure_client_connection(
        &self,
        event_type: FailureClientConnectionEventType,
    ) {
        self.record(
            FAILURE_CLIENT_CONNECTION,
            event_type as i64,
            FAILURE_CLIENT_CONNECTION_MAX,
        );
        self.record_connection_result_failure(FailureEventType::ClientConnectionError);
    }

    /// `RecordConnectionResultFailureTetheringTimeout()`. It also records the
    /// failure as a tethering timeout.
    fn record_connection_result_failure_tethering_timeout(
        &self,
        event_type: FailureTetheringTimeoutEventType,
    ) {
        self.record(
            FAILURE_TETHERING_TIMEOUT,
            event_type as i64,
            FAILURE_TETHERING_TIMEOUT_MAX,
        );
        self.record_connection_result_failure(FailureEventType::TetheringTimedOut);
    }

    /// `RecordConnectToHostDuration()`. The duration runs from the start of the
    /// connection, and the start is cleared afterwards.
    ///
    /// # Panics
    ///
    /// Debug builds panic if no start time was recorded, as the C++ DCHECK does.
    /// Release builds record a duration from the null time, as the C++ does.
    fn record_connect_to_host_duration(&self, _device_id: &str) {
        let start = self.connect_to_host_start_time.get();
        debug_assert!(!start.is_null());
        let duration = self.clock.borrow().now() - start;
        self.connect_to_host_start_time.set(Time::default());
        self.histograms
            .record(CONNECT_TO_HOST_DURATION_BACKGROUND, duration.in_millis());
    }

    /// `RecordUnavoidableError()`.
    fn record_unavoidable_error(&self, result: ConnectionToHostResult) {
        let event_type = match result {
            ConnectionToHostResult::NoCellularData => UnavoidableErrorEventType::NoCellularData,
            ConnectionToHostResult::TetheringUnsupported => {
                UnavoidableErrorEventType::TetheringUnsupported
            }
            ConnectionToHostResult::UserCancellation => UnavoidableErrorEventType::UserCancellation,
            ConnectionToHostResult::ProvisioningFailure => {
                UnavoidableErrorEventType::ProvisioningFailed
            }
            ConnectionToHostResult::CancelledForNewerConnection => {
                UnavoidableErrorEventType::CancelledForNewerConnectionAttempt
            }
            ConnectionToHostResult::TetherShutdownDuringConnection => {
                UnavoidableErrorEventType::ShutDownDuringConnection
            }
            _ => UnavoidableErrorEventType::Other,
        };
        self.record(UNAVOIDABLE_ERROR, event_type as i64, UNAVOIDABLE_ERROR_MAX);

        if event_type == UnavoidableErrorEventType::Other {
            let success = if result == ConnectionToHostResult::Success {
                SuccessEventType::Success
            } else {
                SuccessEventType::Failure
            };
            self.record(SUCCESS_RATE_BACKGROUND, success as i64, SUCCESS_MAX);
        }
    }

    /// `SetClockForTesting()`.
    pub fn set_clock_for_testing(&self, test_clock: Rc<dyn Clock>) {
        *self.clock.borrow_mut() = test_clock;
    }

    /// Records one sample of an enum histogram. `max` is the bucket limit that
    /// the UMA macro checks. It is checked in debug builds only.
    fn record(&self, name: &str, sample: i64, max: i64) {
        debug_assert!(sample < max);
        self.histograms.record(name, sample);
    }
}

impl chromeos_ash_s9::tether::active_host::Observer for HostConnectionMetricsLogger {
    /// `OnActiveHostChanged()`.
    fn on_active_host_changed(&self, change_info: &ActiveHostChangeInfo) {
        if change_info.new_status == ActiveHostStatus::Connecting {
            let now = self.clock.borrow().now();
            self.connect_to_host_start_time.set(now);
        } else if change_info.new_status == ActiveHostStatus::Connected {
            let device_id = change_info
                .new_active_host
                .as_ref()
                .map(|host| host.get_device_id())
                .unwrap_or_default();
            self.record_connect_to_host_duration(&device_id);
        }
    }
}

#[cfg(test)]
mod tests {
    // host_connection_metrics_logger_unittest.cc. The C++ test helper
    // `VerifyX` checks one unique sample in one histogram, which `verify` does
    // here.

    use chromeos_ash_s5::tether::tether_host_fetcher::TetherHostFetcher;
    use chromeos_ash_s8::tether::pref_names::{
        ACTIVE_HOST_DEVICE_ID, ACTIVE_HOST_STATUS, TETHER_NETWORK_GUID as TETHER_NETWORK_GUID_PREF,
        WIFI_NETWORK_GUID as WIFI_NETWORK_GUID_PREF,
    };
    use chromium_base::time::{TestClock, TimeDelta};
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};

    use super::*;
    use crate::test_fakes::create_remote_device_ref_list_for_test;
    use crate::test_prefs::make_service;

    const CONNECT_TO_HOST_TIME_SECONDS: i64 = 13;
    const TETHER_NETWORK_GUID: &str = "tetherNetworkGuid";
    const WIFI_NETWORK_GUID: &str = "wifiNetworkGuid";

    const PROVISIONING_FAILURE_RATE_NAME: &str =
        "InstantTethering.ConnectionToHostResult.ProvisioningFailureRate";
    const END_RESULT_NAME: &str = "InstantTethering.ConnectionToHostResult.EndResult";
    const CONNECT_TO_HOST_DURATION_NAME: &str =
        "InstantTethering.Performance.ConnectToHostDuration.Background";

    /// Registers the preferences that `ActiveHost::register_prefs` registers.
    /// That function takes a `PrefRegistrySimple`, which cannot give the owned
    /// `PrefRegistry` that the service needs, so the same entries are added here.
    fn register_active_host_prefs(registry: &PrefRegistry) {
        let disconnected = ActiveHostStatus::Disconnected as i32;
        registry.register_preference(
            ACTIVE_HOST_STATUS,
            Value::Int(disconnected),
            0,
            RegisteredPrefType::Other,
        );
        for name in [
            ACTIVE_HOST_DEVICE_ID,
            TETHER_NETWORK_GUID_PREF,
            WIFI_NETWORK_GUID_PREF,
        ] {
            registry.register_preference(
                name,
                Value::String(String::new()),
                0,
                RegisteredPrefType::Other,
            );
        }
    }

    /// The objects of a test. The logger observes `active_host`.
    struct Harness<'b, 'a> {
        logger: Rc<HostConnectionMetricsLogger>,
        active_host: &'b ActiveHost<'a>,
        histograms: Histograms,
        clock: TestClock,
        device_ids: Vec<String>,
    }

    /// Runs `test` with a logger that observes a real active host.
    fn with_harness(test: impl FnOnce(&Harness<'_, '_>)) {
        let devices = create_remote_device_ref_list_for_test(2);
        // The active host asks the fetcher for the tether host when its state
        // changes, so the fetcher returns the first test device.
        let mut fetcher = TetherHostFetcher::new();
        fetcher.tether_host = Some(devices[0].clone());
        let prefs = make_service(register_active_host_prefs);
        let active_host = ActiveHost::new(&fetcher, &prefs);
        let histograms = Histograms::default();
        let clock = TestClock::default();
        let logger = HostConnectionMetricsLogger::new(&active_host, histograms.clone());
        let fake_clock: Rc<dyn Clock> = Rc::new(clock.clone());
        logger.set_clock_for_testing(fake_clock);
        let device_ids = devices
            .iter()
            .map(|device| device.get_device_id())
            .collect();
        test(&Harness {
            logger,
            active_host: &active_host,
            histograms,
            clock,
            device_ids,
        });
    }

    impl Harness<'_, '_> {
        fn device(&self, index: usize) -> String {
            self.device_ids[index].clone()
        }

        fn set_active_host_to_connecting(&self, device_id: &str) {
            self.active_host
                .set_active_host_connecting(device_id, TETHER_NETWORK_GUID);
        }

        fn record(
            &self,
            result: ConnectionToHostResult,
            device_id: &str,
            internal_error: Option<ConnectionToHostInternalError>,
        ) {
            self.logger
                .record_connection_to_host_result(result, device_id, internal_error);
        }

        /// `ExpectUniqueSample()`: the histogram has exactly this one sample.
        fn verify(&self, name: &str, sample: i64) {
            assert_eq!(
                vec![sample],
                self.histograms.samples(name),
                "histogram {name}"
            );
        }

        fn verify_provisioning_failure(&self, event: ProvisioningFailureEventType) {
            self.verify(PROVISIONING_FAILURE_RATE_NAME, event as i64);
        }

        fn verify_success(&self, event: SuccessEventType) {
            self.verify(SUCCESS_RATE_BACKGROUND, event as i64);
        }

        fn verify_failure(&self, event: FailureEventType) {
            self.verify(FAILURE, event as i64);
        }

        fn verify_end_result(&self, result: ConnectionToHostResult) {
            self.verify(END_RESULT_NAME, result as i64);
        }

        fn verify_failure_client_connection(&self, event: FailureClientConnectionEventType) {
            self.verify(FAILURE_CLIENT_CONNECTION, event as i64);
        }

        fn verify_unavoidable_error_result(&self, event: UnavoidableErrorEventType) {
            self.verify(UNAVOIDABLE_ERROR, event as i64);
        }

        fn verify_failure_tethering_timeout(&self, event: FailureTetheringTimeoutEventType) {
            self.verify(FAILURE_TETHERING_TIMEOUT, event as i64);
        }

        /// The checks that a generic failure makes: the success rate is a
        /// failure, the provisioning failure is other, the end result is
        /// `InternalError`, and the unavoidable error is other.
        fn verify_generic_internal_failure(&self) {
            self.verify_success(SuccessEventType::Failure);
            self.verify_provisioning_failure(ProvisioningFailureEventType::Other);
            self.verify_end_result(ConnectionToHostResult::InternalError);
            self.verify_unavoidable_error_result(UnavoidableErrorEventType::Other);
        }
    }

    #[test]
    fn record_connection_result_provisioning_failure() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::ProvisioningFailure,
                &h.device(0),
                None,
            );
            h.verify_provisioning_failure(ProvisioningFailureEventType::ProvisioningFailed);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::ProvisioningFailed);
        });
    }

    #[test]
    fn record_connection_result_success() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(ConnectionToHostResult::Success, &h.device(0), None);
            h.verify_success(SuccessEventType::Success);
            h.verify_provisioning_failure(ProvisioningFailureEventType::Other);
            h.verify_end_result(ConnectionToHostResult::Success);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::Other);
        });
    }

    #[test]
    fn record_connection_result_success_background_different_device() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(ConnectionToHostResult::Success, &h.device(1), None);
            h.verify_success(SuccessEventType::Success);
            h.verify_provisioning_failure(ProvisioningFailureEventType::Other);
            h.verify_end_result(ConnectionToHostResult::Success);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::Other);
        });
    }

    #[test]
    fn record_connection_result_failure() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::UnknownError),
            );
            h.verify_failure(FailureEventType::UnknownError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_background_different_device() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(1),
                Some(ConnectionToHostInternalError::UnknownError),
            );
            h.verify_failure(FailureEventType::UnknownError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_client_connection_network_connection_handler_failed() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::ClientConnectionNetworkConnectionHandlerFailed),
            );
            h.verify_failure_client_connection(
                FailureClientConnectionEventType::NetworkConnectionHandlerFailed,
            );
            h.verify_failure(FailureEventType::ClientConnectionError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_client_connection_network_state_was_null() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::ClientConnectionNetworkStateWasNull),
            );
            h.verify_failure_client_connection(
                FailureClientConnectionEventType::NetworkStateWasNull,
            );
            h.verify_failure(FailureEventType::ClientConnectionError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_client_connection_timeout() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::ClientConnectionTimeout),
            );
            h.verify_failure_client_connection(FailureClientConnectionEventType::Timeout);
            h.verify_failure(FailureEventType::ClientConnectionError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_invalid_wifi_ap_config() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::InvalidWifiApConfig),
            );
            h.verify_failure(FailureEventType::InvalidWifiApConfig);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_invalid_active_existing_soft_ap_config() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::InvalidActiveExistingSoftApConfig),
            );
            h.verify_failure(FailureEventType::InvalidActiveExistingSoftApConfig);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_invalid_new_soft_ap_config() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::InvalidNewSoftApConfig),
            );
            h.verify_failure(FailureEventType::InvalidNewSoftApConfig);
            h.verify_generic_internal_failure();
        });
    }

    // DISABLED_RecordConnectionResultFailureClientConnection_CanceledByUser is
    // DISABLED_ in the C++ test file, so it is not run there, and not ported.

    #[test]
    fn record_connection_result_failure_client_connection_wifi_failed_to_enable() {
        with_harness(|h| {
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::ClientConnectionWifiFailedToEnable),
            );
            h.verify_failure_client_connection(
                FailureClientConnectionEventType::WifiFailedToEnabled,
            );
            h.verify_failure(FailureEventType::ClientConnectionError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_client_connection_internal_error() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::ClientConnectionInternalError),
            );
            h.verify_failure_client_connection(FailureClientConnectionEventType::InternalError);
            h.verify_failure(FailureEventType::ClientConnectionError);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_tethering_timeout_setup_required() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::TetheringTimedOutFirstTimeSetupRequired),
            );
            h.verify_failure_tethering_timeout(
                FailureTetheringTimeoutEventType::FirstTimeSetupWasRequired,
            );
            h.verify_failure(FailureEventType::TetheringTimedOut);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_tethering_timeout_setup_not_required() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::TetheringTimedOutFirstTimeSetupNotRequired),
            );
            h.verify_failure_tethering_timeout(
                FailureTetheringTimeoutEventType::FirstTimeSetupWasNotRequired,
            );
            h.verify_failure(FailureEventType::TetheringTimedOut);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_tethering_unsupported() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::TetheringUnsupported,
                &h.device(0),
                None,
            );
            h.verify_end_result(ConnectionToHostResult::TetheringUnsupported);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::TetheringUnsupported);
        });
    }

    #[test]
    fn record_connection_result_failure_no_cell_data() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(ConnectionToHostResult::NoCellularData, &h.device(0), None);
            h.verify_end_result(ConnectionToHostResult::NoCellularData);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::NoCellularData);
        });
    }

    #[test]
    fn record_connection_result_failure_shut_down_during_connection_attempt() {
        with_harness(|h| {
            h.record(
                ConnectionToHostResult::TetherShutdownDuringConnection,
                &h.device(0),
                None,
            );
            h.verify_end_result(ConnectionToHostResult::TetherShutdownDuringConnection);
            h.verify_unavoidable_error_result(UnavoidableErrorEventType::ShutDownDuringConnection);
        });
    }

    #[test]
    fn record_connection_result_failure_cancelled_for_newer_connection() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::CancelledForNewerConnection,
                &h.device(0),
                None,
            );
            h.verify_end_result(ConnectionToHostResult::CancelledForNewerConnection);
            h.verify_unavoidable_error_result(
                UnavoidableErrorEventType::CancelledForNewerConnectionAttempt,
            );
        });
    }

    #[test]
    fn record_connection_result_failure_enabling_hotspot_failed() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::EnablingHotspotFailed),
            );
            h.verify_failure(FailureEventType::EnablingHotspotFailed);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_enabling_hotspot_timeout() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::EnablingHotspotTimeout),
            );
            h.verify_failure(FailureEventType::EnablingHotspotTimeout);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connect_to_host_duration() {
        with_harness(|h| {
            let device_id = h.device(0);
            h.set_active_host_to_connecting(&device_id);
            h.clock
                .advance(TimeDelta::from_secs(CONNECT_TO_HOST_TIME_SECONDS));
            h.active_host.set_active_host_connected(
                &device_id,
                TETHER_NETWORK_GUID,
                WIFI_NETWORK_GUID,
            );
            h.verify(
                CONNECT_TO_HOST_DURATION_NAME,
                TimeDelta::from_secs(CONNECT_TO_HOST_TIME_SECONDS).in_millis(),
            );
        });
    }

    #[test]
    fn record_connection_result_failure_no_response() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::NoResponse),
            );
            h.verify_failure(FailureEventType::NoResponse);
            h.verify_generic_internal_failure();
        });
    }

    #[test]
    fn record_connection_result_failure_invalid_hotspot_credentials() {
        with_harness(|h| {
            h.set_active_host_to_connecting(&h.device(0));
            h.record(
                ConnectionToHostResult::InternalError,
                &h.device(0),
                Some(ConnectionToHostInternalError::InvalidHotspotCredentials),
            );
            h.verify_failure(FailureEventType::InvalidHotspotCredentials);
            h.verify_generic_internal_failure();
        });
    }
}
