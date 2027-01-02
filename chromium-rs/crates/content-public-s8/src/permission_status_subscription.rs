// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/permission_status_subscription.h` and
//! `.cc`.

use std::rc::Rc;

use chromium_mojom::third_party::blink::public::mojom::permissions::permission::PermissionDescriptor;
use content_public_s7::permission_result::PermissionResult;
use url_s2::gurl::GURL;

/// `content::PermissionResultSubscription`: a permission status change that a
/// frame has subscribed to.
pub struct PermissionResultSubscription {
    /// The permission that is observed. `None` only where the mojom pointer is
    /// null.
    pub permission_descriptor: Option<PermissionDescriptor>,
    /// The origin that requests the permission.
    pub requesting_origin: GURL,
    /// The origin of the top-level document that embeds the requester.
    pub embedding_origin: GURL,
    /// The render frame of the subscriber. -1 when unset.
    pub render_frame_id: i32,
    /// The render process of the subscriber. -1 when unset.
    pub render_process_id: i32,
    /// Whether device status is included in the results.
    ///
    /// The C++ member has no initializer. The Rust port starts it as `false`.
    pub should_include_device_status: bool,
    /// Called with the new result and the device status flag. `None` when
    /// unset, as a default-constructed `RepeatingCallback` is.
    pub callback: Option<Rc<dyn Fn(PermissionResult, bool)>>,
    /// The last result that was reported, if any.
    pub permission_result: Option<PermissionResult>,
}

impl PermissionResultSubscription {
    /// `PermissionResultSubscription::PermissionResultSubscription`: takes
    /// ownership of the descriptor. All other fields start at their defaults.
    pub fn new(descriptor: Option<PermissionDescriptor>) -> Self {
        PermissionResultSubscription {
            permission_descriptor: descriptor,
            requesting_origin: GURL::default(),
            embedding_origin: GURL::default(),
            render_frame_id: -1,
            render_process_id: -1,
            should_include_device_status: false,
            callback: None,
            permission_result: None,
        }
    }
}

// `~PermissionResultSubscription` is `Drop` by itself in Rust.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_sets_defaults() {
        let subscription = PermissionResultSubscription::new(None);
        assert!(subscription.permission_descriptor.is_none());
        assert_eq!(subscription.render_frame_id, -1);
        assert_eq!(subscription.render_process_id, -1);
        assert!(!subscription.should_include_device_status);
        assert!(subscription.callback.is_none());
        assert!(subscription.permission_result.is_none());
        assert!(subscription.requesting_origin.spec().is_empty());
        assert!(subscription.embedding_origin.spec().is_empty());
    }

    #[test]
    fn new_keeps_descriptor() {
        let descriptor = PermissionDescriptor::default();
        let subscription = PermissionResultSubscription::new(Some(descriptor.clone()));
        assert_eq!(subscription.permission_descriptor, Some(descriptor));
    }
}
