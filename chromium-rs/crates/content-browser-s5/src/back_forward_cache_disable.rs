// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/back_forward_cache/back_forward_cache_disable`: the reasons
//! that disable the back-forward cache for a frame, for content features.

use content_public_s1::back_forward_cache::{DisabledReason, DisabledReasonType, DisabledSource};

/// `BackForwardCacheDisable::DisabledReasonId`. The values are logged, so they
/// are never renumbered, and a removed value is not reused.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisabledReasonId {
    Unknown = 0,
    // 1 was kMediaSessionImplOnServiceCreated, removed after the back-forward
    // cache supported MediaSessionImplOnServiceCreated.
    SecurityHandler = 2,
    WebAuthenticationAPI = 3,
    FileChooser = 4,
    Serial = 5,
    // 6 was kFileSystemAccess, removed (crbug.com/1259861).
    MediaDevicesDispatcherHost = 7,
    WebBluetooth = 8,
    WebUSB = 9,
    // 10 was kMediaSession, removed after the playback state was supported.
    MediaSessionService = 11,
    // 12 was kMediaPlay, removed after media play was allowed.
    ExtendedProperties = 13,
    /// Documents that are cleared for discard are not cached.
    Discarded = 14,
}

/// `BackForwardCacheDisable`: the static functions of the class.
pub struct BackForwardCacheDisable;

impl BackForwardCacheDisable {
    /// `BackForwardCacheDisable::DisabledReason(reason_id)`: the reason for the
    /// back-forward cache, from the content source.
    pub fn disabled_reason(reason_id: DisabledReasonId) -> DisabledReason {
        let text = reason_id_to_string(reason_id).to_string();
        DisabledReason::new(
            DisabledSource::Content,
            reason_id as DisabledReasonType,
            text.clone(),
            String::new(),
            text,
        )
    }
}

/// `ReasonIdToString`: the name of the reason, which is the report string.
pub fn reason_id_to_string(reason_id: DisabledReasonId) -> &'static str {
    match reason_id {
        DisabledReasonId::Unknown => "Unknown",
        DisabledReasonId::SecurityHandler => "content::protocol::SecurityHandler",
        DisabledReasonId::WebAuthenticationAPI => "WebAuthenticationAPI",
        DisabledReasonId::FileChooser => "FileChooser",
        DisabledReasonId::Serial => "Serial",
        DisabledReasonId::MediaDevicesDispatcherHost => "MediaDevicesDispatcherHost",
        DisabledReasonId::WebBluetooth => "WebBluetooth",
        DisabledReasonId::WebUSB => "WebUSB",
        DisabledReasonId::MediaSessionService => "MediaSessionService",
        DisabledReasonId::ExtendedProperties => "ScreenReader",
        DisabledReasonId::Discarded => "Discarded",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_ids_keep_their_logged_values() {
        assert_eq!(0, DisabledReasonId::Unknown as u16);
        assert_eq!(2, DisabledReasonId::SecurityHandler as u16);
        assert_eq!(9, DisabledReasonId::WebUSB as u16);
        assert_eq!(11, DisabledReasonId::MediaSessionService as u16);
        assert_eq!(13, DisabledReasonId::ExtendedProperties as u16);
        assert_eq!(14, DisabledReasonId::Discarded as u16);
    }

    #[test]
    fn reason_names() {
        assert_eq!("Unknown", reason_id_to_string(DisabledReasonId::Unknown));
        assert_eq!(
            "content::protocol::SecurityHandler",
            reason_id_to_string(DisabledReasonId::SecurityHandler)
        );
        assert_eq!(
            "ScreenReader",
            reason_id_to_string(DisabledReasonId::ExtendedProperties)
        );
    }

    #[test]
    fn disabled_reason_is_from_content() {
        let reason = BackForwardCacheDisable::disabled_reason(DisabledReasonId::Serial);
        assert_eq!(DisabledSource::Content, reason.source);
        assert_eq!(5, reason.id);
        assert_eq!("Serial", reason.description);
        assert_eq!("", reason.context);
        assert_eq!("Serial", reason.report_string);
    }
}
