// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `content/browser/background_fetch/background_fetch_registration_id.{h,cc}`.

use third_party_blink_s3::storage_key::StorageKey;

/// `blink::mojom::kInvalidServiceWorkerRegistrationId`, from
/// `third_party/blink/public/mojom/service_worker/service_worker_database.mojom`.
pub const INVALID_SERVICE_WORKER_REGISTRATION_ID: i64 = -1;

/// `content::BackgroundFetchRegistrationId`: identifies a Background Fetch
/// registration within a profile.
///
/// The ordering and equality only look at `unique_id`, as in the C++.
#[derive(Clone, Debug)]
pub struct BackgroundFetchRegistrationId {
    service_worker_registration_id: i64,
    storage_key: StorageKey,
    developer_id: String,
    unique_id: String,
}

impl Default for BackgroundFetchRegistrationId {
    /// The default constructor of the C++ gives the null ID.
    fn default() -> Self {
        Self::new_null()
    }
}

impl BackgroundFetchRegistrationId {
    /// The null ID: `BackgroundFetchRegistrationId()`.
    pub fn new_null() -> Self {
        Self {
            service_worker_registration_id: INVALID_SERVICE_WORKER_REGISTRATION_ID,
            storage_key: StorageKey::default(),
            developer_id: String::new(),
            unique_id: String::new(),
        }
    }

    /// `BackgroundFetchRegistrationId(id, storage_key, developer_id, unique_id)`.
    ///
    /// # Panics
    ///
    /// Panics if `service_worker_registration_id` is the invalid registration
    /// id, or if `unique_id` is empty (both are `CHECK`s in the C++).
    pub fn new(
        service_worker_registration_id: i64,
        storage_key: StorageKey,
        developer_id: &str,
        unique_id: &str,
    ) -> Self {
        assert!(
            service_worker_registration_id != INVALID_SERVICE_WORKER_REGISTRATION_ID,
            "CHECK_NE failed: invalid service worker registration id"
        );
        assert!(!unique_id.is_empty(), "CHECK failed: empty unique_id");
        Self {
            service_worker_registration_id,
            storage_key,
            developer_id: developer_id.to_owned(),
            unique_id: unique_id.to_owned(),
        }
    }

    /// `service_worker_registration_id()`.
    pub fn service_worker_registration_id(&self) -> i64 {
        self.service_worker_registration_id
    }

    /// `storage_key()`.
    pub fn storage_key(&self) -> &StorageKey {
        &self.storage_key
    }

    /// `developer_id()`: the IDL `id` attribute. Not a primary key.
    pub fn developer_id(&self) -> &str {
        &self.developer_id
    }

    /// `unique_id()`: the opaque, never re-used ID of the registration.
    pub fn unique_id(&self) -> &str {
        &self.unique_id
    }

    /// `is_null()`: true when `unique_id` is empty.
    pub fn is_null(&self) -> bool {
        self.unique_id.is_empty()
    }
}

impl PartialEq for BackgroundFetchRegistrationId {
    fn eq(&self, other: &Self) -> bool {
        self.unique_id == other.unique_id
    }
}

impl Eq for BackgroundFetchRegistrationId {}

impl PartialOrd for BackgroundFetchRegistrationId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BackgroundFetchRegistrationId {
    /// `operator<=>`: compares `unique_id` only.
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.unique_id.cmp(&other.unique_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_id_is_null_and_valid_id_is_not() {
        assert!(BackgroundFetchRegistrationId::new_null().is_null());
        let default = BackgroundFetchRegistrationId::default();
        assert!(default.is_null());
        assert_eq!(
            default.service_worker_registration_id(),
            INVALID_SERVICE_WORKER_REGISTRATION_ID
        );
        let id = BackgroundFetchRegistrationId::new(1, StorageKey::default(), "dev", "uid");
        assert!(!id.is_null());
        assert_eq!(id.service_worker_registration_id(), 1);
        assert_eq!(id.developer_id(), "dev");
        assert_eq!(id.unique_id(), "uid");
    }

    #[test]
    fn equality_and_order_use_the_unique_id_only() {
        let a = BackgroundFetchRegistrationId::new(1, StorageKey::default(), "x", "a");
        let b = BackgroundFetchRegistrationId::new(2, StorageKey::default(), "x", "a");
        let c = BackgroundFetchRegistrationId::new(1, StorageKey::default(), "x", "b");
        assert_eq!(a, b);
        assert!(a < c);
    }

    #[test]
    #[should_panic(expected = "unique_id")]
    fn empty_unique_id_is_a_check_failure() {
        let _ = BackgroundFetchRegistrationId::new(1, StorageKey::default(), "x", "");
    }
}
