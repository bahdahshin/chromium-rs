// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/capability_access.{h,cc}`.

/// `apps::CapabilityAccess`: whether an app is using the camera or microphone.
#[derive(Debug, PartialEq)]
pub struct CapabilityAccess {
    pub app_id: String,

    /// Whether the app is using the camera. Unset if not known.
    pub camera: Option<bool>,

    /// Whether the app is using the microphone. Unset if not known.
    pub microphone: Option<bool>,
}

/// `apps::CapabilityAccessPtr`.
pub type CapabilityAccessPtr = Box<CapabilityAccess>;

impl CapabilityAccess {
    /// `CapabilityAccess::CapabilityAccess(const std::string& app_id)`.
    pub fn new(app_id: &str) -> Self {
        Self {
            app_id: app_id.to_string(),
            camera: None,
            microphone: None,
        }
    }

    /// `CapabilityAccess::Clone`: a copy with the same fields.
    pub fn clone_capability_access(&self) -> CapabilityAccessPtr {
        let mut capability_access = Box::new(CapabilityAccess::new(&self.app_id));
        capability_access.camera = self.camera;
        capability_access.microphone = self.microphone;
        capability_access
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clone_copies_every_field() {
        let mut access = CapabilityAccess::new("app");
        access.camera = Some(true);
        access.microphone = Some(false);
        let copy = access.clone_capability_access();
        assert_eq!(copy.app_id, "app");
        assert_eq!(copy.camera, Some(true));
        assert_eq!(copy.microphone, Some(false));
        assert_eq!(*copy, access);
    }

    #[test]
    fn new_leaves_both_flags_unset() {
        let access = CapabilityAccess::new("id");
        assert_eq!(access.app_id, "id");
        assert_eq!(access.camera, None);
        assert_eq!(access.microphone, None);
    }
}
