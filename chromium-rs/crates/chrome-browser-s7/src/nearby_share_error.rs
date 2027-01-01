// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/nearby_share_error.h`.

//! Error codes of Nearby Share, persisted to logs. The values are the ones of
//! the `NearbyShareError` enum of `tools/metrics/histograms/metadata/nearby/enums.xml`.

/// `NearbyShareError`. The leading `k` of the C++ names is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NearbyShareError {
    PublicCertificateHasNoBluetoothMacAddress = 0,
    PublicCertificateHasInvalidBluetoothMacAddress = 1,
    RegisterSendSurfaceAlreadyRegistered = 2,
    RegisterSendSurfaceNoAvailableConnectionMedium = 3,
    UnregisterSendSurfaceUnknownTransferUpdateCallback = 4,
    RegisterReceiveSurfaceNoAvailableConnectionMedium = 5,
    RegisterReceiveSurfaceTransferCallbackAlreadyRegisteredDifferentState = 6,
    SendAttachmentsNotScanning = 7,
    SendAttachmentsUnknownShareTarget = 8,
    SendAttachmentsNoAttachments = 9,
    SendAttachmentsCouldNotCreateLocalEndpointInfo = 10,
    AcceptUnknownShareTarget = 11,
    AcceptNotAwaitingLocalConfirmation = 12,
    RejectUnknownShareTarget = 13,
    CancelUnknownShareTarget = 14,
    MaxNearbyProcessRestart = 15,
    BindToNearbyProcessReferenceExistsOrDisabled = 16,
    BindToNearbyProcessFailedToGetReference = 17,
    OnIncomingConnectionAcceptedFailedToGetDecoder = 18,
    GetBluetoothAdapterUnsupported = 19,
    StartFastInitiationAdvertisingFailed = 20,
    HandleEndpointDiscoveredFailedToGetDecoder = 21,
    OutgoingAdvertisementDecodedFailedToParse = 22,
    OutgoingDecryptedCertificateFailedToCreateShareTarget = 23,
    SendPayloadsMissingConnection = 24,
    SendPayloadsMissingTransferUpdateCallback = 25,
    SendPayloadsMissingEndpointId = 26,
    PayloadPathsRegisteredFailed = 27,
    PayloadPathsRegisteredUnknownShareTarget = 28,
    PayloadPathsRegisteredMissingTransferUpdateCallback = 29,
    PayloadPathsRegisteredMissingEndpointId = 30,
    OutgoingConnectionFailedtoInitiateConnection = 31,
    SendIntroductionFailedToGetShareTarget = 32,
    SendIntroductionMissingTransferUpdateCallback = 33,
    SendIntroductionNoSendTransferCallbacks = 34,
    SendIntroductionNoPayloads = 35,
    CreatePayloadsNoAttachments = 36,
    CreatePayloadsNoFileOrTextPayloads = 37,
    CreatePayloadsFilePayloadWithoutPath = 38,
    OnCreatePayloadsFailed = 39,
    OnOpenFilesFailed = 40,
    FailUnknownShareTarget = 41,
    IncomingAdvertisementDecodedInvalidConnection = 42,
    IncomingAdvertisementDecodedFailedToParse = 43,
    CloseConnectionInvalidConnection = 44,
    IncomingDecryptedCertificateInvalidConnection = 45,
    IncomingDecryptedCertificateFailedToCreateShareTarget = 46,
    RunPairedKeyVerificationFailedToReadAuthenticationToken = 47,
    IncomingConnectionKeyVerificationInvalidConnectionOrEndpointId = 48,
    IncomingConnectionKeyVerificationFailed = 49,
    IncomingConnectionKeyVerificationUnknownResult = 50,
    OutgoingConnectionKeyVerificationMissingConnection = 51,
    OutgoingConnectionKeyVerificationMissingTransferUpdateCallback = 52,
    OutgoingConnectionKeyVerificationFailed = 53,
    OutgoingConnectionKeyVerificationUnknownResult = 54,
    ReceivedIntroductionMissingConnection = 55,
    ReceivedIntroductionInvalidFrame = 56,
    ReceivedIntroductionInvalidAttachmentSize = 57,
    ReceivedIntroductionTotalFileSizeOverflow = 58,
    ReceivedIntroductionInvalidTextAttachmentSize = 59,
    ReceivedIntroductionInvalidWifiSSID = 60,
    ReceivedIntroductionShareTargetNoAttachment = 61,
    ReceiveConnectionResponseMissingConnection = 62,
    ReceiveConnectionResponseMissingTransferUpdateCallback = 63,
    ReceiveConnectionResponseInvalidFrame = 64,
    ReceiveConnectionResponseNotEnoughSpace = 65,
    ReceiveConnectionResponseUnsupportedAttachmentType = 66,
    ReceiveConnectionResponseTimedOut = 67,
    ReceiveConnectionResponseConnectionFailed = 68,
    StorageCheckCompletedNotEnoughSpace = 69,
    StorageCheckCompletedMissingConnection = 70,
    StorageCheckCompletedMissingTransferUpdateCallback = 71,
    StorageCheckCompletedNoIncomingShareTarget = 72,
    StorageCheckCompletedNoFramesReader = 73,
    FrameReadNoFrameReader = 74,
    IncomingMutualAcceptanceTimeout = 75,
    OutgoingMutualAcceptanceTimeout = 76,
    CreateShareTargetFailedToRetreivePublicCertificate = 77,
    CreateShareTargetFailedToRetreiveDeviceName = 78,
    IncomingPayloadsCompleteMissingConnection = 79,
    IncomingPayloadsCompleteMissingPayloadId = 80,
    IncomingPayloadsCompleteMissingPayload = 81,
    IncomingPayloadsCompleteMissingTextPayloadId = 82,
    IncomingPayloadsCompleteMissingTextPayload = 83,
    IncomingPayloadsCompleteTextPayloadEmptyBytes = 84,
    IncomingPayloadsCompleteMissingWifiPayloadId = 85,
    IncomingPayloadsCompleteMissingWifiPayload = 86,
    IncomingPayloadsCompleteWifiPayloadEmptyBytes = 87,
    IncomingPayloadsCompleteWifiFailedToParse = 88,
    IncomingPayloadsCompleteWifiNoPassword = 89,
    IncomingPayloadsCompleteWifiHiddenNetwork = 90,
    DisconnectFailedToGetShareTargetInfo = 91,
    DisconnectMissingEndpointId = 92,
    GetBluetoothMacAddressForShareTargetNoShareTargetInfo = 93,
    GetBluetoothMacAddressForShareTargetNoDecryptedPublicCertificate = 94,
    StartAdvertisingFailed = 95,
    StopAdvertisingFailed = 96,
    StartDiscoveryFailed = 97,
}

impl NearbyShareError {
    /// `kMaxValue`.
    pub const MAX_VALUE: NearbyShareError = NearbyShareError::StartDiscoveryFailed;

    /// The numeric value that is logged.
    pub const fn value(self) -> i32 {
        self as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_enum_in_order() {
        assert_eq!(
            NearbyShareError::PublicCertificateHasNoBluetoothMacAddress.value(),
            0
        );
        assert_eq!(
            NearbyShareError::PublicCertificateHasInvalidBluetoothMacAddress.value(),
            1
        );
        assert_eq!(NearbyShareError::MAX_VALUE.value(), 97);
        assert_eq!(NearbyShareError::StartDiscoveryFailed.value(), 97);
    }
}
