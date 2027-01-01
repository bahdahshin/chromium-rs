// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/content_decryption_module.h` and `.cc`.
//!
//! The CDM is the interface of the Encrypted Media Extensions stack. It is
//! shared with `Rc`, and its methods take `&self`: an implementation keeps its
//! own state in cells. The C++ `DeleteOnCorrectThread` releases one reference,
//! and the CDM is freed with the last one, as with the C++ reference count.

use crate::cdm_key_information::{CdmKeyInformation, KeyStatus};
use crate::cdm_promise::{CdmPromiseTemplate, Exception};
use chromium_base::time::Time;
use media_base_s10::cdm_context::CdmContext;
use media_base_s3::eme_constants::EmeInitDataType;
use std::cell::RefCell;
use std::rc::Rc;

/// A promise that resolves with a new session id.
pub type NewSessionCdmPromise = Box<dyn CdmPromiseTemplate<String>>;

/// A promise that resolves with nothing.
pub type SimpleCdmPromise = Box<dyn CdmPromiseTemplate<()>>;

/// A promise that resolves with a key status.
pub type KeyStatusCdmPromise = Box<dyn CdmPromiseTemplate<KeyStatus>>;

/// `CdmKeysInfo`: the keys of a session.
pub type CdmKeysInfo = Vec<Box<CdmKeyInformation>>;

/// `CdmSessionType`: the type of license of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CdmSessionType {
    Temporary,
    PersistentLicense,
}

/// `CdmSessionType::kMaxValue`.
pub const CDM_SESSION_TYPE_MAX: CdmSessionType = CdmSessionType::PersistentLicense;

/// `CdmMessageType`: the type of a message for the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdmMessageType {
    LicenseRequest,
    LicenseRenewal,
    LicenseRelease,
    IndividualizationRequest,
}

/// `CdmMessageType::MESSAGE_TYPE_MAX`.
pub const MESSAGE_TYPE_MAX: CdmMessageType = CdmMessageType::IndividualizationRequest;

/// `HdcpVersion`: the HDCP versions, with the values of the C++ enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HdcpVersion {
    HdcpVersionNone = 0,
    HdcpVersion1Dot0 = 1,
    HdcpVersion1Dot1 = 2,
    HdcpVersion1Dot2 = 3,
    HdcpVersion1Dot3 = 4,
    HdcpVersion1Dot4 = 5,
    HdcpVersion2Dot0 = 6,
    HdcpVersion2Dot1 = 7,
    HdcpVersion2Dot2 = 8,
    HdcpVersion2Dot3 = 9,
}

/// `HdcpVersion::kMaxValue`.
pub const HDCP_VERSION_MAX: HdcpVersion = HdcpVersion::HdcpVersion2Dot3;

/// `CdmSessionClosedReason`: why a session was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdmSessionClosedReason {
    /// An unrecoverable error in the CDM, such as a crash.
    InternalError,
    /// The reaction to the `close()` of the session.
    Close,
    /// The CDM received a record-of-license-destruction acknowledgement.
    ReleaseAcknowledged,
    /// A hardware context reset.
    HardwareContextReset,
    /// The CDM resource was evicted, for example by newer sessions.
    ResourceEvicted,
}

/// `CdmSessionClosedReason::kMaxValue`.
pub const CDM_SESSION_CLOSED_REASON_MAX: CdmSessionClosedReason =
    CdmSessionClosedReason::ResourceEvicted;

/// `ContentDecryptionModule`: the CDM of the EME stack.
pub trait ContentDecryptionModule {
    /// Provides the server certificate that encrypts the messages to the
    /// license server.
    fn set_server_certificate(&self, certificate: &[u8], promise: SimpleCdmPromise);

    /// Gets the status of a hypothetical key that needs `min_hdcp_version`. By
    /// default the CDM does not support this, and the promise is rejected.
    fn get_status_for_policy(
        &self,
        min_hdcp_version: HdcpVersion,
        mut promise: KeyStatusCdmPromise,
    ) {
        let _ = min_hdcp_version;
        promise.reject(
            Exception::NotSupportedError,
            0,
            "GetStatusForPolicy() is not supported.",
        );
    }

    /// Creates a session, and generates a request from the init data. The
    /// session id is given when the promise is resolved. The request must be
    /// sent through a session message callback, after the promise is resolved.
    fn create_session_and_generate_request(
        &self,
        session_type: CdmSessionType,
        init_data_type: EmeInitDataType,
        init_data: &[u8],
        promise: NewSessionCdmPromise,
    );

    /// Loads the session with `session_id`. The promise resolves with the id if
    /// the session is loaded, and with an empty id if it is not found.
    fn load_session(
        &self,
        session_type: CdmSessionType,
        session_id: &str,
        promise: NewSessionCdmPromise,
    );

    /// Updates the session with `response`.
    fn update_session(&self, session_id: &str, response: &[u8], promise: SimpleCdmPromise);

    /// Closes the session. The CDM may close it later, and then the session
    /// closed callback is called.
    fn close_session(&self, session_id: &str, promise: SimpleCdmPromise);

    /// Removes the stored data of the session.
    fn remove_session(&self, session_id: &str, promise: SimpleCdmPromise);

    /// Returns the CDM context of this CDM. It is never missing.
    fn get_cdm_context(&self) -> Rc<RefCell<dyn CdmContext>>;

    /// `DeleteOnCorrectThread`: releases this reference. The CDM is freed when
    /// its last reference is released, on the thread that releases it.
    fn delete_on_correct_thread(self: Rc<Self>) {
        drop(self);
    }
}

/// `ContentDecryptionModuleTraits`: how the reference counting destroys a CDM.
pub struct ContentDecryptionModuleTraits;

impl ContentDecryptionModuleTraits {
    /// `Destruct`: destroys the CDM, through its own `delete_on_correct_thread`.
    pub fn destruct(cdm: Rc<dyn ContentDecryptionModule>) {
        cdm.delete_on_correct_thread();
    }
}

/// `MaybeHdcpVersionFromString`: converts an HDCP version string of the
/// explainer. The empty string is `HdcpVersionNone`. Returns `None` for any
/// other text. The input is bytes, which need not be UTF-8.
pub fn maybe_hdcp_version_from_string(hdcp_version_string: &[u8]) -> Option<HdcpVersion> {
    let version = match hdcp_version_string {
        b"" => HdcpVersion::HdcpVersionNone,
        b"1.0" => HdcpVersion::HdcpVersion1Dot0,
        b"1.1" => HdcpVersion::HdcpVersion1Dot1,
        b"1.2" => HdcpVersion::HdcpVersion1Dot2,
        b"1.3" => HdcpVersion::HdcpVersion1Dot3,
        b"1.4" => HdcpVersion::HdcpVersion1Dot4,
        b"2.0" => HdcpVersion::HdcpVersion2Dot0,
        b"2.1" => HdcpVersion::HdcpVersion2Dot1,
        b"2.2" => HdcpVersion::HdcpVersion2Dot2,
        b"2.3" => HdcpVersion::HdcpVersion2Dot3,
        _ => return None,
    };
    Some(version)
}

/// `SessionMessageCB`: a message for the application. Called after the
/// promise that creates the session is resolved.
pub type SessionMessageCb = Rc<dyn Fn(&str, CdmMessageType, &[u8])>;

/// `SessionClosedCB`: the session is closed, for the given reason.
pub type SessionClosedCb = Rc<dyn Fn(&str, CdmSessionClosedReason)>;

/// `SessionKeysChangeCB`: the keys of the session changed. The flag says
/// whether a usable key was added.
pub type SessionKeysChangeCb = Rc<dyn Fn(&str, bool, CdmKeysInfo)>;

/// `SessionExpirationUpdateCB`: the expiration time of the session changed.
pub type SessionExpirationUpdateCb = Rc<dyn Fn(&str, Time)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdcp_strings_map_to_versions() {
        assert_eq!(
            maybe_hdcp_version_from_string(b""),
            Some(HdcpVersion::HdcpVersionNone)
        );
        assert_eq!(
            maybe_hdcp_version_from_string(b"1.0"),
            Some(HdcpVersion::HdcpVersion1Dot0)
        );
        assert_eq!(
            maybe_hdcp_version_from_string(b"1.4"),
            Some(HdcpVersion::HdcpVersion1Dot4)
        );
        assert_eq!(
            maybe_hdcp_version_from_string(b"2.3"),
            Some(HdcpVersion::HdcpVersion2Dot3)
        );
        assert_eq!(HDCP_VERSION_MAX as i32, 9);
    }

    #[test]
    fn other_strings_are_not_versions() {
        assert_eq!(maybe_hdcp_version_from_string(b"2.4"), None);
        assert_eq!(maybe_hdcp_version_from_string(b"1"), None);
        assert_eq!(maybe_hdcp_version_from_string(b" 1.0"), None);
        assert_eq!(maybe_hdcp_version_from_string(&[0xff, 0xfe]), None);
    }

    #[test]
    fn maxima_are_the_last_values() {
        assert_eq!(CDM_SESSION_TYPE_MAX, CdmSessionType::PersistentLicense);
        assert_eq!(MESSAGE_TYPE_MAX, CdmMessageType::IndividualizationRequest);
        assert_eq!(
            CDM_SESSION_CLOSED_REASON_MAX,
            CdmSessionClosedReason::ResourceEvicted
        );
    }
}
