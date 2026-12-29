// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/quick_start/quick_start_metrics.h` and `.cc`.
//!
//! The C++ records into the process-wide UMA system and into the structured
//! metrics client. Here both go into a [`MetricsSink`] that the caller passes in:
//! its [`Histograms`] stand in for `base::UmaHistogram*`, and its event list
//! stands in for `metrics::structured::StructuredMetricsClient::Record`, with
//! [`StructuredEvent`] for the generated `cr_os_events` classes. The static
//! functions take the sink as their first argument.
//!
//! Timers are `std::time::Instant`. A histogram of a time records milliseconds.
//! Enum samples are the enum's numeric value, as `UmaHistogramEnumeration` does.
//!
//! `CHECK` is `assert!`, and the C++ `QS_LOG` calls are left out (logging is not
//! ported).
//!
//! The header declares `RecordCapturePortalEncountered`,
//! `RecordRedirectToEnterpriseEnrollment` and `RecordForcedUpdateRequired`. No
//! definition of them is in the source tree, so they are not ported.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::time::Instant;

use chromeos_ash_s8::quick_start::quick_start_response_type::QuickStartResponseType;
use chromium_base::metrics::Histograms;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

const CHALLENGE_BYTES_FETCH_DURATION_HISTOGRAM_NAME: &str =
    "QuickStart.ChallengeBytes.FetchDuration";
const CHALLENGE_BYTES_FAILURE_REASON_HISTOGRAM_NAME: &str =
    "QuickStart.ChallengeBytes.FailureReason";
const CHALLENGE_BYTES_FETCH_RESULT_HISTOGRAM_NAME: &str = "QuickStart.ChallengeBytes.FetchResult";
const ATTESTATION_CERTIFICATE_FAILURE_REASON_HISTOGRAM_NAME: &str =
    "QuickStart.AttestationCertificate.FailureReason";
const ATTESTATION_CERTIFICATE_FETCH_RESULT_HISTOGRAM_NAME: &str =
    "QuickStart.AttestationCertificate.FetchResult";
const ATTESTATION_CERTIFICATE_FETCH_DURATION_HISTOGRAM_NAME: &str =
    "QuickStart.AttestationCertificate.FetchDuration";
const WIFI_TRANSFER_RESULT_HISTOGRAM_NAME: &str = "QuickStart.WifiTransferResult";
const WIFI_TRANSFER_RESULT_FAILURE_REASON_HISTOGRAM_NAME: &str =
    "QuickStart.WifiTransferResult.FailureReason";
const FAST_PAIR_ADVERTISEMENT_ENDED_SUCCEEDED_HISTOGRAM_NAME: &str =
    "QuickStart.FastPairAdvertisementEnded.Succeeded";
const FAST_PAIR_ADVERTISEMENT_ENDED_DURATION_HISTOGRAM_NAME: &str =
    "QuickStart.FastPairAdvertisementEnded.Duration";
const FAST_PAIR_ADVERTISEMENT_ENDED_ERROR_CODE_HISTOGRAM_NAME: &str =
    "QuickStart.FastPairAdvertisementEnded.ErrorCode";
const FAST_PAIR_ADVERTISEMENT_STARTED_SUCCEEDED_HISTOGRAM_NAME: &str =
    "QuickStart.FastPairAdvertisementStarted.Succeeded";
const FAST_PAIR_ADVERTISEMENT_STARTED_ERROR_CODE_HISTOGRAM_NAME: &str =
    "QuickStart.FastPairAdvertisementStarted.ErrorCode";
const NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_SUCCEEDED_HISTOGRAM_NAME: &str =
    "QuickStart.NearbyConnectionsAdvertisementEnded.Succeeded";
const NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_DURATION_HISTOGRAM_NAME: &str =
    "QuickStart.NearbyConnectionsAdvertisementEnded.Duration";
const NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_ERROR_CODE_HISTOGRAM_NAME: &str =
    "QuickStart.NearbyConnectionsAdvertisementEnded.ErrorCode";
const NEARBY_CONNECTIONS_ADVERTISEMENT_STARTED_SUCCEEDED_HISTOGRAM_NAME: &str =
    "QuickStart.NearbyConnectionsAdvertisementStarted.Succeeded";
const NEARBY_CONNECTIONS_ADVERTISEMENT_STARTED_ERROR_CODE_HISTOGRAM_NAME: &str =
    "QuickStart.NearbyConnectionsAdvertisementStarted.ErrorCode";
const AUTHENTICATION_METHOD_HISTOGRAM_NAME: &str = "QuickStart.AuthenticationMethod";
const MESSAGE_RECEIVED_WIFI_CREDENTIALS: &str = "QuickStart.MessageReceived.WifiCredentials";
const MESSAGE_RECEIVED_BOOTSTRAP_CONFIGURATIONS: &str =
    "QuickStart.MessageReceived.BootstrapConfigurations";
const MESSAGE_RECEIVED_HANDSHAKE: &str = "QuickStart.MessageReceived.Handshake";
const MESSAGE_RECEIVED_NOTIFY_SOURCE_OF_UPDATE: &str =
    "QuickStart.MessageReceived.NotifySourceOfUpdate";
const MESSAGE_RECEIVED_GET_INFO: &str = "QuickStart.MessageReceived.GetInfo";
const MESSAGE_RECEIVED_ASSERTION: &str = "QuickStart.MessageReceived.Assertion";
const MESSAGE_RECEIVED_BOOTSTRAP_STATE_CANCEL: &str =
    "QuickStart.MessageReceived.BootstrapStateCancel";
const MESSAGE_RECEIVED_BOOTSTRAP_STATE_COMPLETE: &str =
    "QuickStart.MessageReceived.BootstrapStateComplete";
const MESSAGE_RECEIVED_DESIRED_MESSAGE_TYPE_NAME: &str =
    "QuickStart.MessageReceived.DesiredMessageType";
const MESSAGE_SENT_MESSAGE_TYPE_NAME: &str = "QuickStart.MessageSent.MessageType";
const HANDSHAKE_RESULT_SUCCEEDED_NAME: &str = "QuickStart.HandshakeResult.Succeeded";
const HANDSHAKE_RESULT_DURATION_NAME: &str = "QuickStart.HandshakeResult.Duration";
const HANDSHAKE_RESULT_ERROR_CODE_NAME: &str = "QuickStart.HandshakeResult.ErrorCode";
const HANDSHAKE_STARTED_NAME: &str = "QuickStart.HandshakeStarted";
const GAIA_TRANSFER_RESULT_NAME: &str = "QuickStart.GaiaTransferResult";
const GAIA_TRANSFER_RESULT_FAILURE_REASON_NAME: &str =
    "QuickStart.GaiaTransferResult.FailureReason";
const GAIA_AUTHENTICATION_RESULT_HISTOGRAM_NAME: &str = "QuickStart.GaiaAuthentication.Result";
const GAIA_AUTHENTICATION_DURATION_HISTOGRAM_NAME: &str = "QuickStart.GaiaAuthentication.Duration";
const SCREEN_OPENED: &str = "QuickStart.ScreenOpened";
const SCREEN_CLOSED_ADD_CHILD: &str = "QuickStart.ScreenClosed.AddChild";
const SCREEN_CLOSED_CHECKING_FOR_UPDATE_AND_DETERMINING_DEVICE_CONFIGURATION: &str =
    "QuickStart.ScreenClosed.CheckingForUpdateAndDeterminingDeviceConfiguration";
const SCREEN_CLOSED_CHOOSE_CHROMEBOOK_SETUP: &str = "QuickStart.ScreenClosed.ChooseChromebookSetup";
const SCREEN_CLOSED_CONSUMER_UPDATE: &str = "QuickStart.ScreenClosed.ConsumerUpdate";
const SCREEN_CLOSED_GAIA_INFO_SCREEN: &str = "QuickStart.ScreenClosed.GaiaInfoScreen";
const SCREEN_CLOSED_GAIA_SCREEN: &str = "QuickStart.ScreenClosed.GaiaScreen";
const SCREEN_CLOSED_NETWORK_SCREEN: &str = "QuickStart.ScreenClosed.NetworkScreen";
const SCREEN_CLOSED_NONE: &str = "QuickStart.ScreenClosed.None";
const SCREEN_CLOSED_OTHER: &str = "QuickStart.ScreenClosed.Other";
const SCREEN_CLOSED_QS_COMPLETE: &str = "QuickStart.ScreenClosed.QSComplete";
const SCREEN_CLOSED_QS_CONNECTING_TO_WIFI: &str = "QuickStart.ScreenClosed.QSConnectingToWifi";
const SCREEN_CLOSED_QS_CONNECTING_TO_PHONE: &str = "QuickStart.ScreenClosed.QSConnectingToPhone";
const SCREEN_CLOSED_QS_SELECT_GOOGLE_ACCOUNT: &str =
    "QuickStart.ScreenClosed.QSSelectGoogleAccount";
const SCREEN_CLOSED_QS_SET_UP_WITH_ANDROID_PHONE: &str =
    "QuickStart.ScreenClosed.QSSetUpWithAndroidPhone";
const SCREEN_CLOSED_QS_WIFI_CREDENTIALS_RECEIVED: &str =
    "QuickStart.ScreenClosed.QSWifiCredentialsReceived";
const SCREEN_CLOSED_REVIEW_PRIVACY_AND_TERMS: &str =
    "QuickStart.ScreenClosed.ReviewPrivacyAndTerms";
const SCREEN_CLOSED_SETUP_DEVICE_PIN: &str = "QuickStart.ScreenClosed.SetupDevicePIN";
const SCREEN_CLOSED_UNIFIED_SETUP: &str = "QuickStart.ScreenClosed.UnifiedSetup";
const SCREEN_CLOSED_WELCOME_SCREEN: &str = "QuickStart.ScreenClosed.WelcomeScreen";
const SCREEN_CLOSED_QS_GETTING_GOOGLE_ACCOUNT_INFO: &str =
    "QuickStart.ScreenClosed.QSGettingGoogleAccountInfo";
const SCREEN_CLOSED_QS_CREATING_ACCOUNT: &str = "QuickStart.ScreenClosed.QSCreatingAccount";
const SCREEN_CLOSED_QS_FALLBACK_URL: &str = "QuickStart.ScreenClosed.QSFallbackURL";
const SETUP_COMPLETE_HISTOGRAM_NAME: &str = "QuickStart.SetupComplete";
const ABORT_FLOW_REASON_HISTOGRAM_NAME: &str = "QuickStart.FlowAborted.Reason";
const ENTRY_POINT_HISTOGRAM_NAME: &str = "QuickStart.EntryPoint";
const ENTRY_POINT_VISIBLE_HISTOGRAM_NAME: &str = "QuickStart.EntryPointVisible";
const CONSUMER_UPDATE_STARTED_HISTOGRAM_NAME: &str = "QuickStart.ConsumerUpdateStarted";
const CONSUMER_UPDATE_CANCELLED_HISTOGRAM_NAME: &str = "QuickStart.ConsumerUpdateCancelled";
const FORCED_UPDATE_STARTED_HISTOGRAM_NAME: &str = "QuickStart.ForcedUpdateStarted";

/// The structured metrics events that this file records. Each field is the
/// value that the C++ passes to a `Set...` setter, as the integer that the
/// `static_cast` gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StructuredEvent {
    /// `QuickStart_GetWifiCredentials().SetSuccess`.
    GetWifiCredentials { success: bool },
    /// `QuickStart_FlowAborted().SetReason`.
    FlowAborted { reason: i32 },
    /// `QuickStart_AccountTransferStarted()`.
    AccountTransferStarted,
    /// `QuickStart_AccountTransferComplete().SetSuccess`.
    AccountTransferComplete { success: bool },
    /// `QuickStart_Initiated().SetEntryPoint`.
    Initiated { entry_point: i32 },
    /// `QuickStart_InstallForcedUpdate()`.
    InstallForcedUpdate,
    /// `QuickStart_InstallConsumerUpdate()`.
    InstallConsumerUpdate,
    /// `QuickStart_ConsumerUpdateCancelled()`.
    ConsumerUpdateCancelled,
    /// `QuickStart_AutomaticResumeAfterUpdate().SetSuccess`.
    AutomaticResumeAfterUpdate { success: bool },
    /// `QuickStart_EstablishConnection().SetSuccess`.
    EstablishConnection { success: bool },
    /// `QuickStart_ScreenOpened().SetScreenName`.
    ScreenOpened { screen_name: i32 },
    /// `QuickStart_ScreenClosed().SetScreenName`.
    ScreenClosed { screen_name: i32 },
}

/// The histograms and the structured events that the metrics code records into.
/// Clones share the same samples and events.
#[derive(Clone, Debug, Default)]
pub struct MetricsSink {
    histograms: Histograms,
    events: Rc<RefCell<Vec<StructuredEvent>>>,
}

impl MetricsSink {
    /// The histograms that `base::UmaHistogram*` records into.
    pub fn histograms(&self) -> &Histograms {
        &self.histograms
    }

    /// `StructuredMetricsClient::Record`.
    pub fn record_event(&self, event: StructuredEvent) {
        self.events.borrow_mut().push(event);
    }

    /// The structured events recorded so far, in order.
    pub fn events(&self) -> Vec<StructuredEvent> {
        self.events.borrow().clone()
    }
}

/// `QuickStartMetrics::ScreenName`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum ScreenName {
    /// We don't expect this value to ever be emitted.
    Other = 0,
    /// There is no previous screen when automatically resuming after an update.
    #[default]
    None = 1,
    /// Quick Start entry point 1.
    WelcomeScreen = 2,
    /// Quick Start entry point 2, or in the middle of Quick Start.
    NetworkScreen = 3,
    /// Quick Start entry point 4.
    GaiaScreen = 4,
    /// Beginning of Quick Start flow.
    QSSetUpWithAndroidPhone = 5,
    /// Transferring wifi with Quick Start.
    QSConnectingToWifi = 6,
    /// Critical update.
    CheckingForUpdateAndDeterminingDeviceConfiguration = 7,
    ChooseChromebookSetup = 8,
    ConsumerUpdate = 9,
    /// UI when advertising without a QR code.
    QSConnectingToPhone = 10,
    QSGettingGoogleAccountInfo = 11,
    QSComplete = 12,
    /// After Quick Start flow is complete.
    SetupDevicePIN = 13,
    /// Only for Unicorn accounts.
    AddChild = 14,
    /// Only for Unicorn accounts.
    ReviewPrivacyAndTerms = 15,
    /// After Quick Start flow is complete, connect host.
    UnifiedSetup = 16,
    /// Quick Start entry point 3.
    GaiaInfoScreen = 17,
    /// Quick Start UI when wifi credentials are received.
    QSWifiCredentialsReceived = 18,
    /// Quick Start UI informing user to confirm the account.
    QSSelectGoogleAccount = 19,
    /// Quick Start UI attempting to login with the account.
    QSCreatingAccount = 20,
    /// Quick Start screen when a signin challenge needs a fallback URL.
    QSFallbackURL = 21,
}

impl ScreenName {
    /// `kMaxValue`.
    pub const MAX_VALUE: ScreenName = ScreenName::QSFallbackURL;
}

impl fmt::Display for ScreenName {
    /// `operator<<(std::ostream&, const ScreenName&)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ScreenName::Other => "[other]",
            ScreenName::None => "[none]",
            ScreenName::WelcomeScreen => "[welcome screen]",
            ScreenName::NetworkScreen => "[network screen]",
            ScreenName::GaiaScreen => "[gaia screen]",
            ScreenName::QSSetUpWithAndroidPhone => "[QS setup with Android phone]",
            ScreenName::QSConnectingToWifi => "[QS connecting to wifi]",
            ScreenName::CheckingForUpdateAndDeterminingDeviceConfiguration => {
                "[checking for update and determining device configuration]"
            }
            ScreenName::ChooseChromebookSetup => "[choose Chromebook setup]",
            ScreenName::ConsumerUpdate => "[consumer update]",
            ScreenName::QSConnectingToPhone => "[QS Connecting to Phone]",
            ScreenName::QSGettingGoogleAccountInfo => "[QS getting Google account info]",
            ScreenName::QSComplete => "[QS complete]",
            ScreenName::SetupDevicePIN => "[setup device PIN]",
            ScreenName::AddChild => "[add child]",
            ScreenName::ReviewPrivacyAndTerms => "[review privacy and terms]",
            ScreenName::UnifiedSetup => "[unified setup]",
            ScreenName::GaiaInfoScreen => "[gaia info screen]",
            ScreenName::QSWifiCredentialsReceived => "[QS wifi credentials received]",
            ScreenName::QSSelectGoogleAccount => "[QS select Google account]",
            ScreenName::QSCreatingAccount => "[QS creating account]",
            ScreenName::QSFallbackURL => "[QS fallback URL]",
        })
    }
}

/// `QuickStartMetrics::ScreenClosedReason` (unscoped in C++).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ScreenClosedReason {
    /// User moved to next screen as expected via flow.
    AdvancedInFlow = 0,
    /// User clicked cancel.
    UserCancelled = 1,
    /// User clicked back.
    UserClickedBack = 2,
    /// User finished Quick Start.
    SetupComplete = 3,
    /// An error occurred.
    Error = 4,
}

impl ScreenClosedReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: ScreenClosedReason = ScreenClosedReason::Error;
}

/// `QuickStartMetrics::ExitReason`. Declared in the header and not used by the
/// C++ file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExitReason {
    AdvancedInFlow,
    UserCancelled,
}

/// `QuickStartMetrics::AuthenticationMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AuthenticationMethod {
    Pin = 0,
    QRCode = 1,
    ResumeAfterUpdate = 2,
}

impl AuthenticationMethod {
    /// `kMaxValue`.
    pub const MAX_VALUE: AuthenticationMethod = AuthenticationMethod::ResumeAfterUpdate;
}

/// `QuickStartMetrics::FastPairAdvertisingErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FastPairAdvertisingErrorCode {
    UnsupportedPlatform = 0,
    AdvertisementAlreadyExists = 1,
    AdvertisementDoesNotExist = 2,
    AdvertisementInvalidLength = 3,
    StartingAdvertisement = 4,
    ResetAdvertising = 5,
    AdapterPoweredOff = 6,
    InvalidAdvertisementInterval = 7,
    InvalidAdvertisementErrorCode = 8,
}

impl FastPairAdvertisingErrorCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: FastPairAdvertisingErrorCode =
        FastPairAdvertisingErrorCode::InvalidAdvertisementErrorCode;
}

/// `QuickStartMetrics::NearbyConnectionsAdvertisingErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NearbyConnectionsAdvertisingErrorCode {
    Error = 0,
    OutOfOrderApiCall = 1,
    AlreadyHaveActiveStrategy = 2,
    AlreadyAdvertising = 3,
    BluetoothError = 4,
    BleError = 5,
    Unknown = 6,
    Timeout = 7,
    Other = 8,
}

impl NearbyConnectionsAdvertisingErrorCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: NearbyConnectionsAdvertisingErrorCode =
        NearbyConnectionsAdvertisingErrorCode::Other;
}

/// `QuickStartMetrics::HandshakeErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum HandshakeErrorCode {
    FailedToReadResponse = 0,
    FailedToParse = 1,
    FailedToDecryptAuthPayload = 2,
    FailedToParseAuthPayload = 3,
    UnexpectedAuthPayloadRole = 4,
    UnexpectedAuthPayloadAuthToken = 5,
    InvalidHandshakeErrorCode = 6,
}

impl HandshakeErrorCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: HandshakeErrorCode = HandshakeErrorCode::InvalidHandshakeErrorCode;
}

/// `QuickStartMetrics::MessageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MessageType {
    WifiCredentials = 0,
    BootstrapConfigurations = 1,
    Handshake = 2,
    NotifySourceOfUpdate = 3,
    GetInfo = 4,
    Assertion = 5,
    BootstrapStateCancel = 6,
    BootstrapStateComplete = 7,
}

impl MessageType {
    /// `kMaxValue`.
    pub const MAX_VALUE: MessageType = MessageType::BootstrapStateComplete;
}

/// `QuickStartMetrics::MessageReceivedErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MessageReceivedErrorCode {
    TimeOut = 0,
    DeserializationFailure = 1,
    UnknownError = 2,
}

impl MessageReceivedErrorCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: MessageReceivedErrorCode = MessageReceivedErrorCode::UnknownError;
}

/// `QuickStartMetrics::AttestationCertificateRequestErrorCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AttestationCertificateRequestErrorCode {
    UnknownError = 0,
    BadRequest = 1,
    AttestationNotSupportedOnDevice = 2,
}

impl AttestationCertificateRequestErrorCode {
    /// `kMaxValue`.
    pub const MAX_VALUE: AttestationCertificateRequestErrorCode =
        AttestationCertificateRequestErrorCode::AttestationNotSupportedOnDevice;
}

/// `QuickStartMetrics::GaiaAuthenticationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GaiaAuthenticationResult {
    UnknownError = 0,
    Success = 1,
    ResponseParsingError = 2,
    Rejection = 3,
    AdditionalChallengesOnSource = 4,
    AdditionalChallengesOnTarget = 5,
}

impl GaiaAuthenticationResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: GaiaAuthenticationResult =
        GaiaAuthenticationResult::AdditionalChallengesOnTarget;
}

/// `QuickStartMetrics::WifiTransferResultFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum WifiTransferResultFailureReason {
    ConnectionDroppedDuringAttempt = 0,
    EmptyResponseBytes = 1,
    UnableToReadAsJson = 2,
    WifiNetworkInformationNotFound = 3,
    SsidNotFound = 4,
    EmptySsid = 5,
    SecurityTypeNotFound = 6,
    InvalidSecurityType = 7,
    PasswordFoundAndOpenNetwork = 8,
    PasswordNotFoundAndNotOpenNetwork = 9,
    WifiHideStatusNotFound = 10,
}

impl WifiTransferResultFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: WifiTransferResultFailureReason =
        WifiTransferResultFailureReason::WifiHideStatusNotFound;
}

/// `QuickStartMetrics::GaiaTransferResultFailureReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GaiaTransferResultFailureReason {
    NoAccountOnPhone = 0,
    FailedFetchingChallengeBytesFromGaia = 1,
    ConnectionLost = 2,
    GaiaAssertionNotReceived = 3,
    FailedFetchingAttestationCertificate = 4,
    FailedFetchingRefreshToken = 5,
    FallbackUrlRequired = 6,
    ErrorReceivingFidoAssertion = 7,
    ObfuscatedGaiaIdMissing = 8,
}

impl GaiaTransferResultFailureReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: GaiaTransferResultFailureReason =
        GaiaTransferResultFailureReason::ObfuscatedGaiaIdMissing;
}

/// `QuickStartMetrics::AbortFlowReason`. The variants are the C++ enumerators in
/// Rust style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum AbortFlowReason {
    UserClickedBack = 0,
    UserClickedCancel = 1,
    SigninSchool = 2,
    EnterpriseEnrollment = 3,
    Error = 4,
    AddChild = 5,
}

impl AbortFlowReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: AbortFlowReason = AbortFlowReason::AddChild;
}

/// `QuickStartMetrics::EntryPoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum EntryPoint {
    WelcomeScreen = 0,
    NetworkScreen = 1,
    GaiaInfoScreen = 2,
    GaiaScreen = 3,
    AutoResumeAfterUpdate = 4,
}

impl EntryPoint {
    /// `kMaxValue`.
    pub const MAX_VALUE: EntryPoint = EntryPoint::AutoResumeAfterUpdate;
}

/// `QuickStartMetrics`.
pub struct QuickStartMetrics {
    sink: MetricsSink,
    last_screen_opened: ScreenName,
    fast_pair_advertising_timer: Option<Instant>,
    nearby_connections_advertising_timer: Option<Instant>,
    screen_opened_view_duration_timer: Option<Instant>,
    handshake_elapsed_timer: Option<Instant>,
    message_elapsed_timer: Option<Instant>,
    challenge_bytes_fetch_timer: Option<Instant>,
    attestation_certificate_timer: Option<Instant>,
    gaia_authentication_timer: Option<Instant>,
}

/// `MapMessageTypeToMetric` (anonymous namespace).
fn map_message_type_to_metric(message_type: MessageType) -> &'static str {
    match message_type {
        MessageType::WifiCredentials => MESSAGE_RECEIVED_WIFI_CREDENTIALS,
        MessageType::BootstrapConfigurations => MESSAGE_RECEIVED_BOOTSTRAP_CONFIGURATIONS,
        MessageType::Handshake => MESSAGE_RECEIVED_HANDSHAKE,
        MessageType::NotifySourceOfUpdate => MESSAGE_RECEIVED_NOTIFY_SOURCE_OF_UPDATE,
        MessageType::GetInfo => MESSAGE_RECEIVED_GET_INFO,
        MessageType::Assertion => MESSAGE_RECEIVED_ASSERTION,
        MessageType::BootstrapStateCancel => MESSAGE_RECEIVED_BOOTSTRAP_STATE_CANCEL,
        MessageType::BootstrapStateComplete => MESSAGE_RECEIVED_BOOTSTRAP_STATE_COMPLETE,
    }
}

/// `MapScreenNameToMetric` (anonymous namespace). `Other` and any other value
/// map to the "Other" name.
fn map_screen_name_to_metric(screen_name: ScreenName) -> &'static str {
    match screen_name {
        ScreenName::None => SCREEN_CLOSED_NONE,
        ScreenName::WelcomeScreen => SCREEN_CLOSED_WELCOME_SCREEN,
        ScreenName::NetworkScreen => SCREEN_CLOSED_NETWORK_SCREEN,
        ScreenName::GaiaScreen => SCREEN_CLOSED_GAIA_SCREEN,
        ScreenName::QSSetUpWithAndroidPhone => SCREEN_CLOSED_QS_SET_UP_WITH_ANDROID_PHONE,
        ScreenName::QSConnectingToWifi => SCREEN_CLOSED_QS_CONNECTING_TO_WIFI,
        ScreenName::CheckingForUpdateAndDeterminingDeviceConfiguration => {
            SCREEN_CLOSED_CHECKING_FOR_UPDATE_AND_DETERMINING_DEVICE_CONFIGURATION
        }
        ScreenName::ChooseChromebookSetup => SCREEN_CLOSED_CHOOSE_CHROMEBOOK_SETUP,
        ScreenName::ConsumerUpdate => SCREEN_CLOSED_CONSUMER_UPDATE,
        ScreenName::QSConnectingToPhone => SCREEN_CLOSED_QS_CONNECTING_TO_PHONE,
        ScreenName::QSGettingGoogleAccountInfo => SCREEN_CLOSED_QS_GETTING_GOOGLE_ACCOUNT_INFO,
        ScreenName::QSComplete => SCREEN_CLOSED_QS_COMPLETE,
        ScreenName::SetupDevicePIN => SCREEN_CLOSED_SETUP_DEVICE_PIN,
        ScreenName::AddChild => SCREEN_CLOSED_ADD_CHILD,
        ScreenName::ReviewPrivacyAndTerms => SCREEN_CLOSED_REVIEW_PRIVACY_AND_TERMS,
        ScreenName::UnifiedSetup => SCREEN_CLOSED_UNIFIED_SETUP,
        ScreenName::GaiaInfoScreen => SCREEN_CLOSED_GAIA_INFO_SCREEN,
        ScreenName::QSWifiCredentialsReceived => SCREEN_CLOSED_QS_WIFI_CREDENTIALS_RECEIVED,
        ScreenName::QSSelectGoogleAccount => SCREEN_CLOSED_QS_SELECT_GOOGLE_ACCOUNT,
        ScreenName::QSCreatingAccount => SCREEN_CLOSED_QS_CREATING_ACCOUNT,
        ScreenName::QSFallbackURL => SCREEN_CLOSED_QS_FALLBACK_URL,
        ScreenName::Other => SCREEN_CLOSED_OTHER,
    }
}

/// `ms` of a duration, as the histogram sample of a time.
fn millis(elapsed: std::time::Duration) -> i64 {
    elapsed.as_millis().min(i64::MAX as u128) as i64
}

impl QuickStartMetrics {
    /// `QuickStartMetrics::QuickStartMetrics()`.
    pub fn new(sink: MetricsSink) -> Self {
        Self {
            sink,
            last_screen_opened: ScreenName::None,
            fast_pair_advertising_timer: None,
            nearby_connections_advertising_timer: None,
            screen_opened_view_duration_timer: None,
            handshake_elapsed_timer: None,
            message_elapsed_timer: None,
            challenge_bytes_fetch_timer: None,
            attestation_certificate_timer: None,
            gaia_authentication_timer: None,
        }
    }

    /// The sink that this object records into.
    pub fn sink(&self) -> &MetricsSink {
        &self.sink
    }

    /// `MapResponseToMessageType`.
    pub fn map_response_to_message_type(response_type: QuickStartResponseType) -> MessageType {
        match response_type {
            QuickStartResponseType::WifiCredentials => MessageType::WifiCredentials,
            QuickStartResponseType::BootstrapConfigurations => MessageType::BootstrapConfigurations,
            QuickStartResponseType::Handshake => MessageType::Handshake,
            QuickStartResponseType::NotifySourceOfUpdate => MessageType::NotifySourceOfUpdate,
            QuickStartResponseType::GetInfo => MessageType::GetInfo,
            QuickStartResponseType::Assertion => MessageType::Assertion,
            QuickStartResponseType::BootstrapStateCancel => MessageType::BootstrapStateCancel,
            QuickStartResponseType::BootstrapStateComplete => MessageType::BootstrapStateComplete,
        }
    }

    /// `MapAbortFlowReasonToScreenClosedReason`.
    pub fn map_abort_flow_reason_to_screen_closed_reason(
        reason: AbortFlowReason,
    ) -> ScreenClosedReason {
        match reason {
            AbortFlowReason::UserClickedBack => ScreenClosedReason::UserClickedBack,
            AbortFlowReason::UserClickedCancel => ScreenClosedReason::UserCancelled,
            AbortFlowReason::SigninSchool
            | AbortFlowReason::AddChild
            | AbortFlowReason::EnterpriseEnrollment => ScreenClosedReason::AdvancedInFlow,
            AbortFlowReason::Error => ScreenClosedReason::Error,
        }
    }

    /// `RecordWifiTransferResult`.
    ///
    /// # Panics
    ///
    /// Panics if `succeeded` and `failure_reason` do not agree (CHECK).
    pub fn record_wifi_transfer_result(
        sink: &MetricsSink,
        succeeded: bool,
        failure_reason: Option<WifiTransferResultFailureReason>,
    ) {
        if succeeded {
            assert!(failure_reason.is_none(), "a success has no failure reason");
        } else {
            let reason = failure_reason.expect("a failure has a failure reason");
            sink.histograms().record(
                WIFI_TRANSFER_RESULT_FAILURE_REASON_HISTOGRAM_NAME,
                reason as i64,
            );
        }
        sink.histograms()
            .record(WIFI_TRANSFER_RESULT_HISTOGRAM_NAME, succeeded as i64);
        sink.record_event(StructuredEvent::GetWifiCredentials { success: succeeded });
    }

    /// `RecordGaiaTransferStarted`.
    pub fn record_gaia_transfer_started(sink: &MetricsSink) {
        sink.record_event(StructuredEvent::AccountTransferStarted);
    }

    /// `RecordGaiaTransferResult`.
    ///
    /// # Panics
    ///
    /// Panics if `succeeded` and `failure_reason` do not agree (CHECK).
    pub fn record_gaia_transfer_result(
        sink: &MetricsSink,
        succeeded: bool,
        failure_reason: Option<GaiaTransferResultFailureReason>,
    ) {
        if succeeded {
            assert!(failure_reason.is_none(), "a success has no failure reason");
        } else {
            let reason = failure_reason.expect("a failure has a failure reason");
            sink.histograms()
                .record(GAIA_TRANSFER_RESULT_FAILURE_REASON_NAME, reason as i64);
        }
        sink.histograms()
            .record(GAIA_TRANSFER_RESULT_NAME, succeeded as i64);
        sink.record_event(StructuredEvent::AccountTransferComplete { success: succeeded });
    }

    /// `RecordAbortFlowReason`.
    pub fn record_abort_flow_reason(sink: &MetricsSink, reason: AbortFlowReason) {
        sink.histograms()
            .record(ABORT_FLOW_REASON_HISTOGRAM_NAME, reason as i64);
        sink.record_event(StructuredEvent::FlowAborted {
            reason: reason as i32,
        });
    }

    /// `RecordEntryPoint`.
    pub fn record_entry_point(sink: &MetricsSink, entry_point: EntryPoint) {
        sink.histograms()
            .record(ENTRY_POINT_HISTOGRAM_NAME, entry_point as i64);
        sink.record_event(StructuredEvent::Initiated {
            entry_point: entry_point as i32,
        });
    }

    /// `RecordEntryPointVisible`.
    pub fn record_entry_point_visible(sink: &MetricsSink, entry_point: EntryPoint) {
        sink.histograms()
            .record(ENTRY_POINT_VISIBLE_HISTOGRAM_NAME, entry_point as i64);
    }

    /// `RecordAuthenticationMethod`.
    pub fn record_authentication_method(sink: &MetricsSink, auth_method: AuthenticationMethod) {
        sink.histograms()
            .record(AUTHENTICATION_METHOD_HISTOGRAM_NAME, auth_method as i64);
    }

    /// `RecordUpdateStarted`.
    pub fn record_update_started(sink: &MetricsSink, is_forced: bool) {
        if is_forced {
            sink.histograms()
                .record(FORCED_UPDATE_STARTED_HISTOGRAM_NAME, 1);
            sink.record_event(StructuredEvent::InstallForcedUpdate);
        } else {
            sink.histograms()
                .record(CONSUMER_UPDATE_STARTED_HISTOGRAM_NAME, 1);
            sink.record_event(StructuredEvent::InstallConsumerUpdate);
        }
    }

    /// `RecordConsumerUpdateCancelled`.
    pub fn record_consumer_update_cancelled(sink: &MetricsSink) {
        sink.histograms()
            .record(CONSUMER_UPDATE_CANCELLED_HISTOGRAM_NAME, 1);
        sink.record_event(StructuredEvent::ConsumerUpdateCancelled);
    }

    /// `RecordEstablishConnection`.
    pub fn record_establish_connection(
        sink: &MetricsSink,
        success: bool,
        is_automatic_resume: bool,
    ) {
        if is_automatic_resume {
            sink.record_event(StructuredEvent::AutomaticResumeAfterUpdate { success });
        } else {
            sink.record_event(StructuredEvent::EstablishConnection { success });
        }
    }

    /// `RecordSetupComplete`.
    pub fn record_setup_complete(sink: &MetricsSink) {
        sink.histograms().record(SETUP_COMPLETE_HISTOGRAM_NAME, 1);
    }

    /// `RecordScreenOpened`.
    pub fn record_screen_opened(&mut self, screen: ScreenName) {
        self.sink.histograms().record(SCREEN_OPENED, screen as i64);
        self.sink.record_event(StructuredEvent::ScreenOpened {
            screen_name: screen as i32,
        });
        self.screen_opened_view_duration_timer = Some(Instant::now());
        self.last_screen_opened = screen;
    }

    /// `RecordScreenClosed`. A close with no open timer, or for a screen other
    /// than the last one opened, is ignored (the C++ logs an error and returns).
    pub fn record_screen_closed(&mut self, screen: ScreenName, reason: ScreenClosedReason) {
        let Some(start) = self.screen_opened_view_duration_timer else {
            return;
        };
        if screen != self.last_screen_opened {
            return;
        }
        self.sink.record_event(StructuredEvent::ScreenClosed {
            screen_name: screen as i32,
        });
        let metric = map_screen_name_to_metric(screen);
        self.sink
            .histograms()
            .record(&format!("{metric}.Reason"), reason as i64);
        self.sink
            .histograms()
            .record(&format!("{metric}.ViewDuration"), millis(start.elapsed()));
        self.screen_opened_view_duration_timer = None;
    }

    /// `RecordChallengeBytesRequested`.
    ///
    /// # Panics
    ///
    /// Panics if a challenge bytes request is already active (CHECK).
    pub fn record_challenge_bytes_requested(&mut self) {
        assert!(
            self.challenge_bytes_fetch_timer.is_none(),
            "Only 1 challenge bytes request can be active at a time"
        );
        self.challenge_bytes_fetch_timer = Some(Instant::now());
    }

    /// `RecordChallengeBytesRequestEnded`.
    ///
    /// # Panics
    ///
    /// Panics if no challenge bytes request is active (CHECK).
    pub fn record_challenge_bytes_request_ended(&mut self, status: &GoogleServiceAuthError) {
        let start = self
            .challenge_bytes_fetch_timer
            .expect("Challenge bytes request timer was not active. Unexpected response.");
        let is_success =
            status.state() == google_apis_gaia_s1::google_service_auth_error::State::None;
        self.sink.histograms().record(
            CHALLENGE_BYTES_FETCH_RESULT_HISTOGRAM_NAME,
            is_success as i64,
        );
        self.sink.histograms().record(
            CHALLENGE_BYTES_FAILURE_REASON_HISTOGRAM_NAME,
            status.state() as i64,
        );
        self.sink.histograms().record(
            CHALLENGE_BYTES_FETCH_DURATION_HISTOGRAM_NAME,
            millis(start.elapsed()),
        );
        self.challenge_bytes_fetch_timer = None;
    }

    /// `RecordAttestationCertificateRequested`.
    pub fn record_attestation_certificate_requested(&mut self) {
        // The timer may already exist if the user entered and cancelled Quick Start.
        self.attestation_certificate_timer = Some(Instant::now());
    }

    /// `RecordAttestationCertificateRequestEnded`.
    pub fn record_attestation_certificate_request_ended(
        &mut self,
        error_code: Option<AttestationCertificateRequestErrorCode>,
    ) {
        match error_code {
            Some(code) => {
                self.sink.histograms().record(
                    ATTESTATION_CERTIFICATE_FAILURE_REASON_HISTOGRAM_NAME,
                    code as i64,
                );
                self.sink
                    .histograms()
                    .record(ATTESTATION_CERTIFICATE_FETCH_RESULT_HISTOGRAM_NAME, 0);
            }
            None => {
                self.sink
                    .histograms()
                    .record(ATTESTATION_CERTIFICATE_FETCH_RESULT_HISTOGRAM_NAME, 1);
            }
        }
        if let Some(start) = self.attestation_certificate_timer.take() {
            self.sink.histograms().record(
                ATTESTATION_CERTIFICATE_FETCH_DURATION_HISTOGRAM_NAME,
                millis(start.elapsed()),
            );
        }
    }

    /// `RecordGaiaAuthenticationStarted`.
    ///
    /// # Panics
    ///
    /// Panics if a Gaia authentication request is already active (CHECK).
    pub fn record_gaia_authentication_started(&mut self) {
        assert!(
            self.gaia_authentication_timer.is_none(),
            "Only 1 Gaia authentication request can be active at a time"
        );
        self.gaia_authentication_timer = Some(Instant::now());
    }

    /// `RecordGaiaAuthenticationRequestEnded`.
    ///
    /// # Panics
    ///
    /// Panics if no Gaia authentication request is active (CHECK).
    pub fn record_gaia_authentication_request_ended(&mut self, result: GaiaAuthenticationResult) {
        let start = self
            .gaia_authentication_timer
            .expect("Gaia authentication request timer was not active. Unexpected response.");
        self.sink
            .histograms()
            .record(GAIA_AUTHENTICATION_RESULT_HISTOGRAM_NAME, result as i64);
        self.sink.histograms().record(
            GAIA_AUTHENTICATION_DURATION_HISTOGRAM_NAME,
            millis(start.elapsed()),
        );
        self.gaia_authentication_timer = None;
    }

    /// `RecordFastPairAdvertisementStarted`.
    ///
    /// # Panics
    ///
    /// Panics if `succeeded` and `error_code` do not agree (CHECK).
    pub fn record_fast_pair_advertisement_started(
        &mut self,
        succeeded: bool,
        error_code: Option<FastPairAdvertisingErrorCode>,
    ) {
        // The timer may already exist if the user has cancelled and re-entered.
        self.fast_pair_advertising_timer = None;
        if succeeded {
            assert!(error_code.is_none(), "a success has no error code");
            self.fast_pair_advertising_timer = Some(Instant::now());
        } else {
            let code = error_code.expect("a failure has an error code");
            self.sink.histograms().record(
                FAST_PAIR_ADVERTISEMENT_STARTED_ERROR_CODE_HISTOGRAM_NAME,
                code as i64,
            );
        }
        self.sink.histograms().record(
            FAST_PAIR_ADVERTISEMENT_STARTED_SUCCEEDED_HISTOGRAM_NAME,
            succeeded as i64,
        );
    }

    /// `RecordFastPairAdvertisementEnded`.
    ///
    /// # Panics
    ///
    /// Panics if no advertisement is active, or if `succeeded` and `error_code`
    /// do not agree (CHECK).
    pub fn record_fast_pair_advertisement_ended(
        &mut self,
        succeeded: bool,
        error_code: Option<FastPairAdvertisingErrorCode>,
    ) {
        let start = self
            .fast_pair_advertising_timer
            .expect("fast pair advertising timer must be active");
        let duration = start.elapsed();
        if succeeded {
            assert!(error_code.is_none(), "a success has no error code");
            self.sink.histograms().record(
                FAST_PAIR_ADVERTISEMENT_ENDED_DURATION_HISTOGRAM_NAME,
                millis(duration),
            );
        } else {
            let code = error_code.expect("a failure has an error code");
            self.sink.histograms().record(
                FAST_PAIR_ADVERTISEMENT_ENDED_ERROR_CODE_HISTOGRAM_NAME,
                code as i64,
            );
        }
        self.sink.histograms().record(
            FAST_PAIR_ADVERTISEMENT_ENDED_SUCCEEDED_HISTOGRAM_NAME,
            succeeded as i64,
        );
        self.fast_pair_advertising_timer = None;
    }

    /// `RecordNearbyConnectionsAdvertisementStarted`.
    ///
    /// # Panics
    ///
    /// Panics if `succeeded` and `error_code` do not agree (CHECK).
    pub fn record_nearby_connections_advertisement_started(
        &mut self,
        succeeded: bool,
        error_code: Option<NearbyConnectionsAdvertisingErrorCode>,
    ) {
        // The timer may already exist if the user has cancelled and re-entered.
        self.nearby_connections_advertising_timer = None;
        if succeeded {
            assert!(error_code.is_none(), "a success has no error code");
            self.nearby_connections_advertising_timer = Some(Instant::now());
        } else {
            let code = error_code.expect("a failure has an error code");
            self.sink.histograms().record(
                NEARBY_CONNECTIONS_ADVERTISEMENT_STARTED_ERROR_CODE_HISTOGRAM_NAME,
                code as i64,
            );
        }
        self.sink.histograms().record(
            NEARBY_CONNECTIONS_ADVERTISEMENT_STARTED_SUCCEEDED_HISTOGRAM_NAME,
            succeeded as i64,
        );
    }

    /// `RecordNearbyConnectionsAdvertisementEnded`.
    ///
    /// # Panics
    ///
    /// Panics if no advertisement is active, or if `succeeded` and `error_code`
    /// do not agree (CHECK).
    pub fn record_nearby_connections_advertisement_ended(
        &mut self,
        succeeded: bool,
        error_code: Option<NearbyConnectionsAdvertisingErrorCode>,
    ) {
        let start = self
            .nearby_connections_advertising_timer
            .expect("nearby connections advertising timer must be active");
        let duration = start.elapsed();
        if succeeded {
            assert!(error_code.is_none(), "a success has no error code");
            self.sink.histograms().record(
                NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_DURATION_HISTOGRAM_NAME,
                millis(duration),
            );
        } else {
            let code = error_code.expect("a failure has an error code");
            self.sink.histograms().record(
                NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_ERROR_CODE_HISTOGRAM_NAME,
                code as i64,
            );
        }
        self.sink.histograms().record(
            NEARBY_CONNECTIONS_ADVERTISEMENT_ENDED_SUCCEEDED_HISTOGRAM_NAME,
            succeeded as i64,
        );
        self.nearby_connections_advertising_timer = None;
    }

    /// `RecordHandshakeStarted`.
    pub fn record_handshake_started(&mut self) {
        self.sink.histograms().record(HANDSHAKE_STARTED_NAME, 1);
        // Replaces a timer from an earlier handshake.
        self.handshake_elapsed_timer = Some(Instant::now());
    }

    /// `RecordHandshakeResult`.
    ///
    /// # Panics
    ///
    /// Panics if no handshake was started, or if `succeeded` is false and
    /// `error_code` is None (CHECK).
    pub fn record_handshake_result(
        &mut self,
        succeeded: bool,
        error_code: Option<HandshakeErrorCode>,
    ) {
        let start = self
            .handshake_elapsed_timer
            .expect("RecordHandshakeStarted must be called first");
        if !succeeded {
            let code = error_code.expect("a failure has an error code");
            self.sink
                .histograms()
                .record(HANDSHAKE_RESULT_ERROR_CODE_NAME, code as i64);
        }
        self.sink
            .histograms()
            .record(HANDSHAKE_RESULT_SUCCEEDED_NAME, succeeded as i64);
        self.sink
            .histograms()
            .record(HANDSHAKE_RESULT_DURATION_NAME, millis(start.elapsed()));
        self.handshake_elapsed_timer = None;
    }

    /// `RecordMessageSent`.
    pub fn record_message_sent(&mut self, message_type: MessageType) {
        self.message_elapsed_timer = Some(Instant::now());
        self.sink
            .histograms()
            .record(MESSAGE_SENT_MESSAGE_TYPE_NAME, message_type as i64);
    }

    /// `RecordMessageReceived`.
    ///
    /// # Panics
    ///
    /// Panics if `succeeded` and `error_code` do not agree (CHECK).
    pub fn record_message_received(
        &mut self,
        desired_message_type: MessageType,
        succeeded: bool,
        error_code: Option<MessageReceivedErrorCode>,
    ) {
        let metric_name = map_message_type_to_metric(desired_message_type);
        if succeeded {
            assert!(error_code.is_none(), "a success has no error code");
        } else {
            let code = error_code.expect("a failure has an error code");
            self.sink
                .histograms()
                .record(&format!("{metric_name}.ErrorCode"), code as i64);
        }
        self.sink
            .histograms()
            .record(&format!("{metric_name}.Succeeded"), succeeded as i64);
        if let Some(start) = self.message_elapsed_timer {
            self.sink.histograms().record(
                &format!("{metric_name}.ListenDuration"),
                millis(start.elapsed()),
            );
        }
        self.sink.histograms().record(
            MESSAGE_RECEIVED_DESIRED_MESSAGE_TYPE_NAME,
            desired_message_type as i64,
        );
        self.message_elapsed_timer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_response_to_message_type_covers_every_response() {
        assert_eq!(
            QuickStartMetrics::map_response_to_message_type(QuickStartResponseType::Handshake),
            MessageType::Handshake
        );
        assert_eq!(
            QuickStartMetrics::map_response_to_message_type(
                QuickStartResponseType::BootstrapStateComplete
            ),
            MessageType::BootstrapStateComplete
        );
    }

    #[test]
    fn abort_reason_maps_to_screen_closed_reason() {
        assert_eq!(
            QuickStartMetrics::map_abort_flow_reason_to_screen_closed_reason(
                AbortFlowReason::UserClickedBack
            ),
            ScreenClosedReason::UserClickedBack
        );
        for reason in [
            AbortFlowReason::SigninSchool,
            AbortFlowReason::AddChild,
            AbortFlowReason::EnterpriseEnrollment,
        ] {
            assert_eq!(
                QuickStartMetrics::map_abort_flow_reason_to_screen_closed_reason(reason),
                ScreenClosedReason::AdvancedInFlow
            );
        }
        assert_eq!(
            QuickStartMetrics::map_abort_flow_reason_to_screen_closed_reason(
                AbortFlowReason::Error
            ),
            ScreenClosedReason::Error
        );
    }

    #[test]
    fn wifi_transfer_result_records_histogram_and_event() {
        let sink = MetricsSink::default();
        QuickStartMetrics::record_wifi_transfer_result(&sink, true, None);
        QuickStartMetrics::record_wifi_transfer_result(
            &sink,
            false,
            Some(WifiTransferResultFailureReason::SsidNotFound),
        );
        assert_eq!(
            sink.histograms()
                .samples(WIFI_TRANSFER_RESULT_HISTOGRAM_NAME),
            vec![1, 0]
        );
        assert_eq!(
            sink.histograms()
                .samples(WIFI_TRANSFER_RESULT_FAILURE_REASON_HISTOGRAM_NAME),
            vec![4]
        );
        assert_eq!(
            sink.events(),
            vec![
                StructuredEvent::GetWifiCredentials { success: true },
                StructuredEvent::GetWifiCredentials { success: false },
            ]
        );
    }

    #[test]
    #[should_panic(expected = "a failure has a failure reason")]
    fn wifi_transfer_failure_without_reason_panics() {
        let sink = MetricsSink::default();
        QuickStartMetrics::record_wifi_transfer_result(&sink, false, None);
    }

    #[test]
    fn entry_point_and_abort_reason_values() {
        let sink = MetricsSink::default();
        QuickStartMetrics::record_entry_point(&sink, EntryPoint::GaiaScreen);
        QuickStartMetrics::record_abort_flow_reason(&sink, AbortFlowReason::AddChild);
        assert_eq!(
            sink.histograms().samples(ENTRY_POINT_HISTOGRAM_NAME),
            vec![3]
        );
        assert_eq!(
            sink.histograms().samples(ABORT_FLOW_REASON_HISTOGRAM_NAME),
            vec![5]
        );
        assert_eq!(
            sink.events(),
            vec![
                StructuredEvent::Initiated { entry_point: 3 },
                StructuredEvent::FlowAborted { reason: 5 },
            ]
        );
    }

    #[test]
    fn screen_opened_and_closed() {
        let sink = MetricsSink::default();
        let mut metrics = QuickStartMetrics::new(sink.clone());
        metrics.record_screen_opened(ScreenName::WelcomeScreen);
        metrics.record_screen_closed(
            ScreenName::NetworkScreen,
            ScreenClosedReason::AdvancedInFlow,
        );
        assert_eq!(
            sink.histograms()
                .total("QuickStart.ScreenClosed.NetworkScreen.Reason"),
            0
        );
        metrics.record_screen_closed(
            ScreenName::WelcomeScreen,
            ScreenClosedReason::AdvancedInFlow,
        );
        assert_eq!(
            sink.histograms()
                .samples("QuickStart.ScreenClosed.WelcomeScreen.Reason"),
            vec![0]
        );
        assert_eq!(
            sink.histograms()
                .total("QuickStart.ScreenClosed.WelcomeScreen.ViewDuration"),
            1
        );
        // A second close finds no open timer and is ignored.
        metrics.record_screen_closed(ScreenName::WelcomeScreen, ScreenClosedReason::UserCancelled);
        assert_eq!(
            sink.histograms()
                .total("QuickStart.ScreenClosed.WelcomeScreen.Reason"),
            1
        );
        assert_eq!(
            sink.events(),
            vec![
                StructuredEvent::ScreenOpened { screen_name: 2 },
                StructuredEvent::ScreenClosed { screen_name: 2 },
            ]
        );
    }

    #[test]
    fn screen_name_display_and_values() {
        assert_eq!(ScreenName::None as i32, 1);
        assert_eq!(ScreenName::MAX_VALUE, ScreenName::QSFallbackURL);
        assert_eq!(
            ScreenName::QSConnectingToPhone.to_string(),
            "[QS Connecting to Phone]"
        );
        assert_eq!(ScreenName::Other.to_string(), "[other]");
    }

    #[test]
    fn challenge_bytes_request_round_trip() {
        let sink = MetricsSink::default();
        let mut metrics = QuickStartMetrics::new(sink.clone());
        metrics.record_challenge_bytes_requested();
        metrics.record_challenge_bytes_request_ended(&GoogleServiceAuthError::default());
        assert_eq!(
            sink.histograms()
                .samples(CHALLENGE_BYTES_FETCH_RESULT_HISTOGRAM_NAME),
            vec![1]
        );
        assert_eq!(
            sink.histograms()
                .samples(CHALLENGE_BYTES_FAILURE_REASON_HISTOGRAM_NAME),
            vec![0]
        );
        assert_eq!(
            sink.histograms()
                .total(CHALLENGE_BYTES_FETCH_DURATION_HISTOGRAM_NAME),
            1
        );
    }

    #[test]
    #[should_panic(expected = "Challenge bytes request timer was not active")]
    fn challenge_bytes_end_without_start_panics() {
        let mut metrics = QuickStartMetrics::new(MetricsSink::default());
        metrics.record_challenge_bytes_request_ended(&GoogleServiceAuthError::default());
    }

    #[test]
    fn message_received_records_per_type_names() {
        let sink = MetricsSink::default();
        let mut metrics = QuickStartMetrics::new(sink.clone());
        metrics.record_message_sent(MessageType::Handshake);
        metrics.record_message_received(
            MessageType::Handshake,
            false,
            Some(MessageReceivedErrorCode::TimeOut),
        );
        assert_eq!(
            sink.histograms()
                .samples("QuickStart.MessageReceived.Handshake.ErrorCode"),
            vec![0]
        );
        assert_eq!(
            sink.histograms()
                .samples("QuickStart.MessageReceived.Handshake.Succeeded"),
            vec![0]
        );
        assert_eq!(
            sink.histograms()
                .total("QuickStart.MessageReceived.Handshake.ListenDuration"),
            1
        );
        assert_eq!(
            sink.histograms()
                .samples(MESSAGE_RECEIVED_DESIRED_MESSAGE_TYPE_NAME),
            vec![2]
        );
    }

    #[test]
    fn update_started_and_setup_complete() {
        let sink = MetricsSink::default();
        QuickStartMetrics::record_update_started(&sink, true);
        QuickStartMetrics::record_update_started(&sink, false);
        QuickStartMetrics::record_setup_complete(&sink);
        assert_eq!(
            sink.histograms()
                .samples(FORCED_UPDATE_STARTED_HISTOGRAM_NAME),
            vec![1]
        );
        assert_eq!(
            sink.histograms()
                .samples(CONSUMER_UPDATE_STARTED_HISTOGRAM_NAME),
            vec![1]
        );
        assert_eq!(
            sink.histograms().samples(SETUP_COMPLETE_HISTOGRAM_NAME),
            vec![1]
        );
        assert_eq!(
            sink.events(),
            vec![
                StructuredEvent::InstallForcedUpdate,
                StructuredEvent::InstallConsumerUpdate,
            ]
        );
    }
}
