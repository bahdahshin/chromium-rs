// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/gcm_driver/gcm_internals_constants.h` and
//! `gcm_internals_constants.cc`: the names of the messages and fields that the
//! GCM internals page uses.

/// `kGetGcmInternalsInfo`.
pub const GET_GCM_INTERNALS_INFO: &str = "getGcmInternalsInfo";
/// `kSetGcmInternalsInfo`.
pub const SET_GCM_INTERNALS_INFO: &str = "set-gcm-internals-info";
/// `kSetGcmInternalsRecording`.
pub const SET_GCM_INTERNALS_RECORDING: &str = "setGcmInternalsRecording";
/// `kAndroidId`.
pub const ANDROID_ID: &str = "androidId";
/// `kAndroidSecret`.
pub const ANDROID_SECRET: &str = "androidSecret";
/// `kCheckinInfo`.
pub const CHECKIN_INFO: &str = "checkinInfo";
/// `kConnectionClientCreated`.
pub const CONNECTION_CLIENT_CREATED: &str = "connectionClientCreated";
/// `kConnectionInfo`.
pub const CONNECTION_INFO: &str = "connectionInfo";
/// `kConnectionState`.
pub const CONNECTION_STATE: &str = "connectionState";
/// `kDeviceInfo`.
pub const DEVICE_INFO: &str = "deviceInfo";
/// `kGcmClientCreated`.
pub const GCM_CLIENT_CREATED: &str = "gcmClientCreated";
/// `kGcmClientState`.
pub const GCM_CLIENT_STATE: &str = "gcmClientState";
/// `kGcmEnabled`.
pub const GCM_ENABLED: &str = "gcmEnabled";
/// `kIsRecording`.
pub const IS_RECORDING: &str = "isRecording";
/// `kLastCheckin`.
pub const LAST_CHECKIN: &str = "lastCheckin";
/// `kNextCheckin`.
pub const NEXT_CHECKIN: &str = "nextCheckin";
/// `kProfileServiceCreated`.
pub const PROFILE_SERVICE_CREATED: &str = "profileServiceCreated";
/// `kReceiveInfo`.
pub const RECEIVE_INFO: &str = "receiveInfo";
/// `kRegisteredAppIds`.
pub const REGISTERED_APP_IDS: &str = "registeredAppIds";
/// `kRegistrationInfo`.
pub const REGISTRATION_INFO: &str = "registrationInfo";
/// `kResendQueueSize`.
pub const RESEND_QUEUE_SIZE: &str = "resendQueueSize";
/// `kSendInfo`.
pub const SEND_INFO: &str = "sendInfo";
/// `kSendQueueSize`.
pub const SEND_QUEUE_SIZE: &str = "sendQueueSize";
/// `kDecryptionFailureInfo`.
pub const DECRYPTION_FAILURE_INFO: &str = "decryptionFailureInfo";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_strings_of_the_page() {
        assert_eq!("getGcmInternalsInfo", GET_GCM_INTERNALS_INFO);
        assert_eq!("set-gcm-internals-info", SET_GCM_INTERNALS_INFO);
        assert_eq!("setGcmInternalsRecording", SET_GCM_INTERNALS_RECORDING);
        assert_eq!("androidId", ANDROID_ID);
        assert_eq!("androidSecret", ANDROID_SECRET);
        assert_eq!("checkinInfo", CHECKIN_INFO);
        assert_eq!("connectionClientCreated", CONNECTION_CLIENT_CREATED);
        assert_eq!("connectionInfo", CONNECTION_INFO);
        assert_eq!("connectionState", CONNECTION_STATE);
        assert_eq!("deviceInfo", DEVICE_INFO);
        assert_eq!("gcmClientCreated", GCM_CLIENT_CREATED);
        assert_eq!("gcmClientState", GCM_CLIENT_STATE);
        assert_eq!("gcmEnabled", GCM_ENABLED);
        assert_eq!("isRecording", IS_RECORDING);
        assert_eq!("lastCheckin", LAST_CHECKIN);
        assert_eq!("nextCheckin", NEXT_CHECKIN);
        assert_eq!("profileServiceCreated", PROFILE_SERVICE_CREATED);
        assert_eq!("receiveInfo", RECEIVE_INFO);
        assert_eq!("registeredAppIds", REGISTERED_APP_IDS);
        assert_eq!("registrationInfo", REGISTRATION_INFO);
        assert_eq!("resendQueueSize", RESEND_QUEUE_SIZE);
        assert_eq!("sendInfo", SEND_INFO);
        assert_eq!("sendQueueSize", SEND_QUEUE_SIZE);
        assert_eq!("decryptionFailureInfo", DECRYPTION_FAILURE_INFO);
    }
}
