// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/service_worker_version_base_info.h` and
//! `.cc`.
//!
//! `blink::mojom::AncestorFrameType` and the invalid ids are from
//! `third_party/blink/public/mojom/service_worker/`, which no crate has. They
//! are written here with the values of those mojom files.

use content_public_s1::child_process_id::ChildProcessId;
use third_party_blink_s3::storage_key::StorageKey;
use url_s2::gurl::GURL;

/// `blink::mojom::kInvalidServiceWorkerRegistrationId`, from
/// `service_worker_database.mojom`.
pub const INVALID_SERVICE_WORKER_REGISTRATION_ID: i64 = -1;

/// `blink::mojom::kInvalidServiceWorkerVersionId`, from
/// `service_worker_database.mojom`.
pub const INVALID_SERVICE_WORKER_VERSION_ID: i64 = -1;

/// `blink::mojom::AncestorFrameType`, from
/// `service_worker_ancestor_frame_type.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AncestorFrameType {
    /// `kNormalFrame`.
    NormalFrame,
    /// `kFencedFrame`.
    FencedFrame,
}

/// `content::ServiceWorkerVersionBaseInfo`.
#[derive(Clone, Debug)]
pub struct ServiceWorkerVersionBaseInfo {
    pub script_url: GURL,
    pub scope: GURL,
    pub storage_key: StorageKey,
    pub registration_id: i64,
    pub version_id: i64,
    pub process_id: ChildProcessId,
    /// The frame type of the ancestor when the service worker was registered.
    /// It tells whether the frame is a fenced frame. The C++ default
    /// constructor leaves this field unset, so it is `None` here.
    pub ancestor_frame_type: Option<AncestorFrameType>,
}

impl Default for ServiceWorkerVersionBaseInfo {
    /// The C++ default constructor. The registration and version ids are invalid.
    fn default() -> Self {
        ServiceWorkerVersionBaseInfo {
            script_url: GURL::default(),
            scope: GURL::default(),
            storage_key: StorageKey::default(),
            registration_id: INVALID_SERVICE_WORKER_REGISTRATION_ID,
            version_id: INVALID_SERVICE_WORKER_VERSION_ID,
            process_id: ChildProcessId::default(),
            ancestor_frame_type: None,
        }
    }
}

impl ServiceWorkerVersionBaseInfo {
    /// The constructor that sets every field.
    pub fn new(
        script_url: GURL,
        scope: GURL,
        storage_key: StorageKey,
        registration_id: i64,
        version_id: i64,
        process_id: ChildProcessId,
        ancestor_frame_type: AncestorFrameType,
    ) -> Self {
        ServiceWorkerVersionBaseInfo {
            script_url,
            scope,
            storage_key,
            registration_id,
            version_id,
            process_id,
            ancestor_frame_type: Some(ancestor_frame_type),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_invalid_ids_and_no_frame_type() {
        let info = ServiceWorkerVersionBaseInfo::default();
        assert_eq!(info.registration_id, -1);
        assert_eq!(info.version_id, -1);
        assert_eq!(info.ancestor_frame_type, None);
        assert!(info.script_url.spec().is_empty());
        assert!(info.scope.spec().is_empty());
    }

    #[test]
    fn constructor_sets_every_field_and_copy_keeps_them() {
        let script = url_parse_s1::gurl("https://example.com/sw.js");
        let scope = url_parse_s1::gurl("https://example.com/");
        let info = ServiceWorkerVersionBaseInfo::new(
            script.clone(),
            scope.clone(),
            StorageKey::default(),
            7,
            8,
            ChildProcessId::from_unsafe_value(3),
            AncestorFrameType::FencedFrame,
        );
        let copy = info.clone();
        for item in [&info, &copy] {
            assert_eq!(item.script_url, script);
            assert_eq!(item.scope, scope);
            assert_eq!(item.registration_id, 7);
            assert_eq!(item.version_id, 8);
            assert_eq!(item.process_id.get_unsafe_value(), 3);
            assert_eq!(
                item.ancestor_frame_type,
                Some(AncestorFrameType::FencedFrame)
            );
        }
    }
}
