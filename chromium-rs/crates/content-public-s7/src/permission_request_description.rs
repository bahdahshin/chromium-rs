// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/permission_request_description.h` and `.cc`.

use chromium_mojom::third_party::blink::public::mojom::permissions::permission::{
    EmbeddedPermissionRequestDescriptor, PermissionDescriptor,
};

/// `content::PermissionRequestDescription`: the part of the information needed
/// to request a permission from a renderer, with its context.
#[derive(Clone, Debug)]
pub struct PermissionRequestDescription {
    /// The permissions to request.
    pub permissions: Vec<PermissionDescriptor>,
    /// Whether the request is initiated by a user gesture.
    pub user_gesture: bool,
    /// Set when the request comes from an embedded permission element.
    pub embedded_permission_request_descriptor: Option<EmbeddedPermissionRequestDescriptor>,
    /// The audio capture devices requested, by ID.
    pub requested_audio_capture_device_ids: Vec<String>,
    /// The video capture devices requested, by ID.
    pub requested_video_capture_device_ids: Vec<String>,
}

impl PermissionRequestDescription {
    /// `PermissionRequestDescription::PermissionRequestDescription(permissions,
    /// user_gesture)`.
    pub fn new(permissions: Vec<PermissionDescriptor>, user_gesture: bool) -> Self {
        PermissionRequestDescription {
            permissions,
            user_gesture,
            embedded_permission_request_descriptor: None,
            requested_audio_capture_device_ids: Vec::new(),
            requested_video_capture_device_ids: Vec::new(),
        }
    }

    /// `PermissionRequestDescription::PermissionRequestDescription(permission,
    /// user_gesture)`: a request for one permission.
    pub fn from_permission(permission: PermissionDescriptor, user_gesture: bool) -> Self {
        Self::new(vec![permission], user_gesture)
    }

    /// `PermissionRequestDescription::PermissionRequestDescription(permissions,
    /// descriptor, user_gesture)`. The C++ CHECKs that the descriptor is set;
    /// here the type requires it.
    pub fn with_embedded_descriptor(
        permissions: Vec<PermissionDescriptor>,
        descriptor: EmbeddedPermissionRequestDescriptor,
        user_gesture: bool,
    ) -> Self {
        PermissionRequestDescription {
            permissions,
            user_gesture,
            embedded_permission_request_descriptor: Some(descriptor),
            requested_audio_capture_device_ids: Vec::new(),
            requested_video_capture_device_ids: Vec::new(),
        }
    }
}

/// `PermissionRequestDescription::operator==`: compares the user gesture, the
/// permissions and the embedded descriptor. The device ID lists are not
/// compared, as in the C++.
impl PartialEq for PermissionRequestDescription {
    fn eq(&self, other: &Self) -> bool {
        self.user_gesture == other.user_gesture
            && self.permissions == other.permissions
            && self.embedded_permission_request_descriptor
                == other.embedded_permission_request_descriptor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_permission_requests_one_permission() {
        let description =
            PermissionRequestDescription::from_permission(PermissionDescriptor::default(), true);
        assert_eq!(description.permissions.len(), 1);
        assert!(description.user_gesture);
        assert!(description.embedded_permission_request_descriptor.is_none());
    }

    #[test]
    fn equality_ignores_the_device_ids() {
        let first = PermissionRequestDescription::new(Vec::new(), false);
        let mut second = first.clone();
        second
            .requested_audio_capture_device_ids
            .push("mic".to_string());
        assert_eq!(first, second);
        second.user_gesture = true;
        assert_ne!(first, second);
    }
}
