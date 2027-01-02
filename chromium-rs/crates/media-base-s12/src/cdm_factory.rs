// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_factory.h`: the interface that creates a CDM.

use std::rc::Rc;

use media_base_s1::cdm_config::CdmConfig;
use media_base_s11::content_decryption_module::{
    ContentDecryptionModule, SessionClosedCb, SessionExpirationUpdateCb, SessionKeysChangeCb,
    SessionMessageCb,
};

/// `CreateCdmStatus`: the result of creating a CDM. The values are reported to
/// UMA, so they do not change. Values that are no longer used are not listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateCdmStatus {
    /// Succeeded.
    Success = 0,
    /// Unknown error.
    UnknownError = 1,
    /// The CDM creation was aborted.
    CdmCreationAborted = 2,
    /// `CreateCdmFunc` is not available.
    CreateCdmFuncNotAvailable = 4,
    /// The CDM helper creation failed.
    CdmHelperCreationFailed = 5,
    /// Failed to get the CDM preference data.
    GetCdmPrefDataFailed = 6,
    /// Failed to get the CDM origin ID.
    GetCdmOriginIdFailed = 7,
    /// Failed to initialize the CDM.
    InitCdmFailed = 8,
    /// The CDM factory creation failed.
    CdmFactoryCreationFailed = 9,
    /// The CDM is not supported.
    CdmNotSupported = 10,
    /// The CdmConfig is not valid, for example a MediaFoundationService needs
    /// both a distinctive identifier and persistent state.
    InvalidCdmConfig = 11,
    /// Unsupported key system.
    UnsupportedKeySystem = 12,
    /// Disconnection error: the remote process dropped the callback, for
    /// example after a crash.
    DisconnectionError = 13,
    /// EME is not allowed on unique origins.
    NotAllowedOnUniqueOrigin = 14,
    /// Android: MediaCrypto is not available.
    MediaCryptoNotAvailable = 16,
    /// ChromeOS: only one instance is allowed.
    NoMoreInstances = 17,
    /// ChromeOS: there is not enough GPU memory.
    InsufficientGpuResources = 18,
    /// ChromeOS: Verified Access is disabled.
    CrOsVerifiedAccessDisabled = 19,
    /// ChromeOS: the creation of the remote factory failed.
    CrOsRemoteFactoryCreationFailed = 20,
    /// Android: an illegal argument was passed to MediaDrm.
    AndroidMediaDrmIllegalArgument = 21,
    /// Android: MediaDrm is not initialized properly.
    AndroidMediaDrmIllegalState = 22,
    /// Android: the L1 security level could not be set.
    AndroidFailedL1SecurityLevel = 23,
    /// Android: the L3 security level could not be set.
    AndroidFailedL3SecurityLevel = 24,
    /// Android: the origin could not be set.
    AndroidFailedSecurityOrigin = 25,
    /// Android: the MediaCrypto session could not be created.
    AndroidFailedMediaCryptoSession = 26,
    /// Android: provisioning could not be started.
    AndroidFailedToStartProvisioning = 27,
    /// Android: the MediaCrypto object could not be created.
    AndroidFailedMediaCryptoCreate = 28,
    /// Android: the crypto scheme is not supported.
    AndroidUnsupportedMediaCryptoScheme = 29,
}

/// `CreateCdmStatus::kMaxValue`.
pub const CREATE_CDM_STATUS_MAX_VALUE: CreateCdmStatus =
    CreateCdmStatus::AndroidUnsupportedMediaCryptoScheme;

/// `CdmCreatedCB`: the CDM, which is empty on failure, and the status.
pub type CdmCreatedCb = Box<dyn FnOnce(Option<Rc<dyn ContentDecryptionModule>>, CreateCdmStatus)>;

/// `media::CdmFactory`: creates a CDM for a config.
pub trait CdmFactory {
    /// Creates a CDM for `cdm_config`, and passes it to `cdm_created_cb`.
    /// The callback may run after this returns.
    fn create(
        &mut self,
        cdm_config: &CdmConfig,
        session_message_cb: SessionMessageCb,
        session_closed_cb: SessionClosedCb,
        session_keys_change_cb: SessionKeysChangeCb,
        session_expiration_update_cb: SessionExpirationUpdateCb,
        cdm_created_cb: CdmCreatedCb,
    );
}
