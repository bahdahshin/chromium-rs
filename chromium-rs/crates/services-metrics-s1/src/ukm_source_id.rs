// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/metrics/public/cpp/ukm_source_id.{h,cc}`.
//!
//! A source ID is an `i64` whose lowest bits hold the [`Type`] of the source,
//! and whose higher bits hold the ID itself.

use chromium_base::token::{Random, SystemRandom};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

/// `ukm::SourceId`: the raw `int64_t` that identifies a source.
pub type SourceId = i64;

/// `ukm::kInvalidSourceId`.
pub const INVALID_SOURCE_ID: SourceId = 0;

/// The type of a source ID. Stored in the lowest bits of the ID.
#[repr(i64)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    /// Created via `assign_new_source_id`, for a custom source.
    Default = 0,
    /// Sources created by navigation.
    NavigationId = 1,
    /// Used by app launch and app platform metrics.
    AppId = 2,
    /// Background events whose URL is in the browsing history.
    HistoryId = 3,
    /// Used by `WebApkUkmRecorder`.
    WebapkId = 4,
    /// Service worker based payment handlers.
    PaymentAppId = 5,
    /// Deprecated. Use `AppId` instead.
    DeprecatedDesktopWebAppId = 6,
    /// Shared and service workers, and dedicated workers.
    WorkerId = 7,
    /// Metrics that do not need a URL. See `no_url_source_id`.
    NoUrlId = 8,
    /// Server (HTTP) redirects.
    RedirectId = 9,
    /// Identity providers used by the FedCM API.
    WebIdentityId = 10,
    /// ChromeOS website stats.
    ChromeosWebsiteId = 11,
    /// Extensions.
    ExtensionId = 12,
    /// Service worker triggered persisted notification events.
    NotificationId = 13,
    /// Content Decryption Module triggered events.
    CdmId = 14,
    /// Isolated Web Apps.
    IwaBundleId = 15,
}

impl Type {
    /// `SourceIdObj::Type::kMaxValue`.
    pub const MAX_VALUE: Type = Type::IwaBundleId;

    /// The type with the given value, for the values that the type bits can
    /// hold. Every value in `0..=15` is a `Type`, so this is `None` only for
    /// other values.
    fn from_bits(bits: i64) -> Option<Type> {
        Some(match bits {
            0 => Type::Default,
            1 => Type::NavigationId,
            2 => Type::AppId,
            3 => Type::HistoryId,
            4 => Type::WebapkId,
            5 => Type::PaymentAppId,
            6 => Type::DeprecatedDesktopWebAppId,
            7 => Type::WorkerId,
            8 => Type::NoUrlId,
            9 => Type::RedirectId,
            10 => Type::WebIdentityId,
            11 => Type::ChromeosWebsiteId,
            12 => Type::ExtensionId,
            13 => Type::NotificationId,
            14 => Type::CdmId,
            15 => Type::IwaBundleId,
            _ => return None,
        })
    }
}

/// `ukm::SourceIdType`.
pub type SourceIdType = Type;

/// `ukm::SourceIdObj`: a source ID with its type. Copyable, and 64 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SourceIdObj {
    value: i64,
}

/// `ukm::kInvalidSourceIdObj`.
pub const INVALID_SOURCE_ID_OBJ: SourceIdObj = SourceIdObj {
    value: INVALID_SOURCE_ID,
};

/// The lowest 32 bits of an ID, which hold the counter in `SourceIdObj::new`.
const LOW_BITS_MASK: i64 = (1i64 << 32) - 1;

/// `GetNumTypeBits()`: the number of bits that the type needs.
fn get_num_type_bits() -> i64 {
    ((Type::MAX_VALUE as i64 + 1) as f64).log2().ceil() as i64
}

/// The mask that selects the type bits.
fn type_mask() -> i64 {
    // Only the value of `get_num_type_bits`, which is 4, so the shift is valid.
    (1i64 << (get_num_type_bits() as u32)) - 1
}

impl SourceIdObj {
    /// `SourceIdObj(int64_t)`, the private constructor.
    const fn from_value(value: i64) -> SourceIdObj {
        SourceIdObj { value }
    }

    /// `SourceIdObj::GetType`.
    pub fn get_type(self) -> Type {
        // The mask selects the type bits, and every value they can hold is a
        // `Type`, so the fallback is never used.
        Type::from_bits(self.value & type_mask()).unwrap_or(Type::Default)
    }

    /// `SourceIdObj::ToInt64`.
    pub const fn to_int64(self) -> i64 {
        self.value
    }

    /// `SourceIdObj::FromInt64`.
    pub const fn from_int64(internal_value: i64) -> SourceIdObj {
        SourceIdObj::from_value(internal_value)
    }

    /// `SourceIdObj::New`: a new Default-type ID, unique within the browser
    /// session. Uses the system random source for the process bits.
    pub fn new() -> SourceIdObj {
        // Generate some bits which are unique to this process, so IDs can be
        // generated independently in different processes. IDs generated here
        // may collide, but rarely.
        static PROCESS_ID_BITS: OnceLock<i64> = OnceLock::new();
        let process_id_bits =
            *PROCESS_ID_BITS.get_or_init(|| (SystemRandom.next_u64() as i64) & !LOW_BITS_MASK);
        // Generate some bits which are unique within the process, using a
        // counter. `GetNext()` returns the value before the increment.
        static SEQ: AtomicI32 = AtomicI32::new(0);
        let seq_value = SEQ.fetch_add(1, Ordering::SeqCst);
        let local_id =
            SourceIdObj::from_other_id(i64::from(seq_value.wrapping_add(1)), Type::Default);
        // Combine the local and process bits to generate a unique ID.
        SourceIdObj::from_value((local_id.value & LOW_BITS_MASK) | process_id_bits)
    }

    /// `SourceIdObj::FromOtherId`: converts another unique ID to a source ID.
    pub fn from_other_id(other_id: i64, type_: Type) -> SourceIdObj {
        // The type goes in the lowest bits, and the rest of the ID is shifted
        // to make room. The shift can drop the high bits of the original ID,
        // as in C++, which is rare enough not to matter for UKM.
        let num_type_bits = get_num_type_bits() as u32;
        let type_bits = type_ as i64;
        SourceIdObj::from_value((other_id << num_type_bits) | type_bits)
    }
}

/// `AssignNewSourceId`: a new source ID, unique for the browser session.
pub fn assign_new_source_id() -> SourceId {
    SourceIdObj::new().to_int64()
}

/// `ConvertToSourceId`: converts another unique ID to a source ID of `id_type`.
///
/// The C++ DCHECKs that `WEBAPK_ID`, `PAYMENT_APP_ID`, `WEB_IDENTITY_ID` and
/// `IWA_BUNDLE_ID` are not passed here; that check is not ported.
pub fn convert_to_source_id(other_id: i64, id_type: SourceIdType) -> SourceId {
    SourceIdObj::from_other_id(other_id, id_type).to_int64()
}

/// `GetSourceIdType`.
pub fn get_source_id_type(source_id: SourceId) -> SourceIdType {
    SourceIdObj::from_int64(source_id).get_type()
}

/// `GetSourceIdTypeDebugString`: the name of the type of `source_id`.
pub fn get_source_id_type_debug_string(source_id: SourceId) -> &'static str {
    match get_source_id_type(source_id) {
        Type::Default => "DEFAULT",
        Type::NavigationId => "NAVIGATION_ID",
        Type::AppId => "APP_ID",
        Type::HistoryId => "HISTORY_ID",
        Type::WebapkId => "WEBAPK_ID",
        Type::PaymentAppId => "PAYMENT_APP_ID",
        Type::DeprecatedDesktopWebAppId => "DESKTOP_WEB_APP_ID",
        Type::WorkerId => "WORKER_ID",
        Type::NoUrlId => "NO_URL_ID",
        Type::RedirectId => "REDIRECT_ID",
        Type::WebIdentityId => "WEB_IDENTITY_ID",
        Type::ChromeosWebsiteId => "CHROMEOS_WEBSITE_ID",
        Type::ExtensionId => "EXTENSION_ID",
        Type::NotificationId => "NOTIFICATION_ID",
        Type::CdmId => "CDM_ID",
        Type::IwaBundleId => "IWA_BUNDLE_ID",
    }
}

/// `NoURLSourceId`: a process-wide source ID of `NO_URL_ID` type, which is
/// the same on every call.
pub fn no_url_source_id() -> SourceId {
    static NO_URL_SOURCE_ID: OnceLock<SourceId> = OnceLock::new();
    *NO_URL_SOURCE_ID.get_or_init(|| {
        SourceIdObj::from_other_id(assign_new_source_id(), Type::NoUrlId).to_int64()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// Every `Type`, in order.
    const ALL_TYPES: [Type; 16] = [
        Type::Default,
        Type::NavigationId,
        Type::AppId,
        Type::HistoryId,
        Type::WebapkId,
        Type::PaymentAppId,
        Type::DeprecatedDesktopWebAppId,
        Type::WorkerId,
        Type::NoUrlId,
        Type::RedirectId,
        Type::WebIdentityId,
        Type::ChromeosWebsiteId,
        Type::ExtensionId,
        Type::NotificationId,
        Type::CdmId,
        Type::IwaBundleId,
    ];

    #[test]
    fn assign_source_ids() {
        let mut ids = Vec::new();
        for _ in 0..5 {
            let id = assign_new_source_id();
            assert_ne!(INVALID_SOURCE_ID, id);
            assert_eq!(Type::Default, get_source_id_type(id));
            assert!(!ids.contains(&id));
            ids.push(id);
        }
    }

    #[test]
    fn convert_to_navigation_type() {
        let mut ids = Vec::new();
        for i in 0..5 {
            let id = convert_to_source_id(i, Type::NavigationId);
            assert_ne!(INVALID_SOURCE_ID, id);
            assert_eq!(Type::NavigationId, get_source_id_type(id));
            assert!(!ids.contains(&id));
            ids.push(id);
        }
    }

    #[test]
    fn get_source_id_type_round_trips() {
        // The newly assigned ID has the default type.
        let new_id = assign_new_source_id();
        assert_eq!(Type::Default, get_source_id_type(new_id));

        for expected_type in ALL_TYPES {
            if matches!(
                expected_type,
                Type::WebapkId | Type::PaymentAppId | Type::WebIdentityId | Type::IwaBundleId
            ) {
                // See the comment in `convert_to_source_id`.
                continue;
            }
            // Convert the new ID to each type, and check the type is set.
            let converted_id = convert_to_source_id(new_id, expected_type);
            assert_eq!(expected_type, get_source_id_type(converted_id));
        }
    }

    #[test]
    fn type_bits_and_max_value() {
        assert_eq!(4, get_num_type_bits());
        assert_eq!(0b1111, type_mask());
        assert_eq!(Type::IwaBundleId, Type::MAX_VALUE);
        for (index, expected) in ALL_TYPES.iter().enumerate() {
            assert_eq!(Some(*expected), Type::from_bits(index as i64));
        }
        assert_eq!(None, Type::from_bits(16));
    }

    #[test]
    fn default_is_invalid() {
        let id = SourceIdObj::default();
        assert_eq!(INVALID_SOURCE_ID, id.to_int64());
        assert_eq!(INVALID_SOURCE_ID_OBJ, id);
        assert_eq!(Type::Default, id.get_type());
    }

    #[test]
    fn int64_round_trip() {
        let id = SourceIdObj::from_int64(0x1234_5678_9abc_def2);
        assert_eq!(0x1234_5678_9abc_def2, id.to_int64());
        assert_eq!(Type::AppId, id.get_type());
    }

    #[test]
    fn from_other_id_stores_type_in_low_bits() {
        let id = SourceIdObj::from_other_id(5, Type::WorkerId);
        assert_eq!((5 << 4) | 7, id.to_int64());
        assert_eq!(Type::WorkerId, id.get_type());
    }

    #[test]
    fn debug_strings() {
        let names = [
            "DEFAULT",
            "NAVIGATION_ID",
            "APP_ID",
            "HISTORY_ID",
            "WEBAPK_ID",
            "PAYMENT_APP_ID",
            "DESKTOP_WEB_APP_ID",
            "WORKER_ID",
            "NO_URL_ID",
            "REDIRECT_ID",
            "WEB_IDENTITY_ID",
            "CHROMEOS_WEBSITE_ID",
            "EXTENSION_ID",
            "NOTIFICATION_ID",
            "CDM_ID",
            "IWA_BUNDLE_ID",
        ];
        for (ty, name) in ALL_TYPES.iter().zip(names) {
            let id = convert_to_source_id(3, *ty);
            assert_eq!(name, get_source_id_type_debug_string(id));
        }
    }

    #[test]
    fn new_ids_are_unique_and_default_type() {
        let mut seen = HashSet::new();
        for _ in 0..1000 {
            let id = SourceIdObj::new();
            assert_eq!(Type::Default, id.get_type());
            assert!(seen.insert(id.to_int64()));
        }
    }

    #[test]
    fn no_url_source_id_is_stable() {
        let first = no_url_source_id();
        assert_eq!(Type::NoUrlId, get_source_id_type(first));
        assert_eq!(first, no_url_source_id());
    }
}
