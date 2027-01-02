// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the interface `components/consent_auditor/consent_auditor.h`.
//!
//! The header has no `.cc` in this slice: the implementation is in other
//! code. The interface is the trait [`ConsentAuditor`]. The methods take the
//! protocol types of `chromium-proto`, and the sync delegate is an associated
//! type that the implementation names.
//!
//! ## Differences from the C++
//!
//! - `GenerateSessionId` takes the random source as a parameter, like
//!   [`crate::token_id::TokenId::generate_new`]. The C++ calls
//!   `base::Uuid::GenerateRandomV4()`.
//! - `SessionId` is `components_enterprise_s3::filter_annotation::Uuid`, the
//!   part of `base::Uuid` that that crate has.

use std::rc::Weak;

use chromium_base::token::Random;
use chromium_proto::components::sync::protocol::user_consent_types::{
    UserConsentTypes_ArcBackupAndRestoreConsent, UserConsentTypes_ArcGoogleLocationServiceConsent,
    UserConsentTypes_ArcPlayTermsOfServiceConsent, UserConsentTypes_RecorderSpeakerLabelConsent,
    UserConsentTypes_SyncConsent, UserConsentTypes_WalletPrivatePassConsent,
};
use components_enterprise_s3::filter_annotation::Uuid;
use components_feature_engagement_s1::keyed_service::KeyedService;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `consent_auditor::SessionId`: the `base::Uuid` that links consents.
pub type SessionId = Uuid;

/// `consent_auditor::Feature`. The numbers are the C++ values, and 4 is not
/// used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Feature {
    ChromeSync = 0,
    PlayStore = 1,
    BackupAndRestore = 2,
    GoogleLocationService = 3,
    AssistantActivityControl = 5,
    RecorderSpeakerLabel = 6,
}

impl Feature {
    /// `FEATURE_LAST`: the last entry.
    pub const FEATURE_LAST: Feature = Feature::RecorderSpeakerLabel;
}

/// `consent_auditor::ConsentStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConsentStatus {
    NotGiven,
    Given,
}

/// `consent_auditor::GenerateSessionId`: a random version 4 UUID, from 16
/// random bytes of `random`.
pub fn generate_session_id(random: &dyn Random) -> SessionId {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    // Version 4, and the RFC 4122 variant.
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let text = format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    );
    // The text is always in the form that `parse_lowercase` accepts.
    Uuid::parse_lowercase(&text).unwrap_or_else(|| unreachable!("a formatted UUID parses"))
}

/// `consent_auditor::ConsentAuditor`: records the consents of the signed-in
/// accounts.
pub trait ConsentAuditor: KeyedService {
    /// The sync delegate of the consent, from `GetControllerDelegate`. The C++
    /// returns a `base::WeakPtr` to it.
    type ControllerDelegate: ?Sized;

    /// Records the ARC Play consent of the account `gaia_id`.
    fn record_arc_play_consent(
        &mut self,
        gaia_id: &GaiaId,
        consent: &UserConsentTypes_ArcPlayTermsOfServiceConsent,
    );

    /// Records the ARC Google Location Service consent of the account `gaia_id`.
    fn record_arc_google_location_service_consent(
        &mut self,
        gaia_id: &GaiaId,
        consent: &UserConsentTypes_ArcGoogleLocationServiceConsent,
    );

    /// Records the ARC Backup and Restore consent of the account `gaia_id`.
    fn record_arc_backup_and_restore_consent(
        &mut self,
        gaia_id: &GaiaId,
        consent: &UserConsentTypes_ArcBackupAndRestoreConsent,
    );

    /// Records the Sync consent of the account `gaia_id`.
    fn record_sync_consent(&mut self, gaia_id: &GaiaId, consent: &UserConsentTypes_SyncConsent);

    /// Records the Recorder app speaker label consent of the account `gaia_id`.
    fn record_recorder_speaker_label_consent(
        &mut self,
        gaia_id: &GaiaId,
        consent: &UserConsentTypes_RecorderSpeakerLabelConsent,
    );

    /// Records the Wallet Private Pass consent of the account `gaia_id`, linked
    /// to `session_id`.
    fn record_wallet_private_pass_consent(
        &mut self,
        gaia_id: &GaiaId,
        session_id: &SessionId,
        consent: &UserConsentTypes_WalletPrivatePassConsent,
    );

    /// The underlying Sync integration point.
    fn get_controller_delegate(&self) -> Weak<Self::ControllerDelegate>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A random source with fixed values.
    struct FixedRandom;

    impl Random for FixedRandom {
        fn next_u64(&self) -> u64 {
            u64::MAX
        }
    }

    #[test]
    fn feature_values() {
        assert_eq!(Feature::ChromeSync as i32, 0);
        assert_eq!(Feature::AssistantActivityControl as i32, 5);
        assert_eq!(Feature::FEATURE_LAST, Feature::RecorderSpeakerLabel);
        assert_eq!(Feature::FEATURE_LAST as i32, 6);
    }

    #[test]
    fn session_id_is_a_version_4_uuid() {
        let id = generate_session_id(&FixedRandom).as_lowercase_string();
        assert_eq!(id, "ffffffff-ffff-4fff-bfff-ffffffffffff");
    }
}
