// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/xr/service/xr_permission_results.{h,cc}`.

use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;
use third_party_blink_s1::permission_utils::PermissionType;

/// `device::mojom::XRSessionMode` of `device/vr/public/mojom/xr_session.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrSessionMode {
    Inline = 1,
    ImmersiveVr = 2,
    ImmersiveAr = 3,
}

/// `device::mojom::XRSessionFeature` of `device/vr/public/mojom/xr_session.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XrSessionFeature {
    RefSpaceViewer = 1,
    RefSpaceLocal = 2,
    RefSpaceLocalFloor = 3,
    RefSpaceBoundedFloor = 4,
    RefSpaceUnbounded = 5,
    DomOverlay = 6,
    HitTest = 7,
    LightEstimation = 8,
    Anchors = 9,
    CameraAccess = 10,
    PlaneDetection = 11,
    Depth = 12,
    ImageTracking = 13,
    HandInput = 14,
    SecondaryViews = 15,
    Layers = 16,
    FrontFacing = 17,
    Webgpu = 18,
    MeshDetection = 19,
}

/// Checks whether the granted permissions allow an XR session with a given mode
/// and features.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XrPermissionResults {
    /// The status of each permission type. A type that is listed twice has the
    /// status of its last entry.
    permission_type_to_status: Vec<(PermissionType, PermissionStatus)>,
}

impl XrPermissionResults {
    /// The statuses are paired with the types by position.
    ///
    /// # Panics
    ///
    /// Panics if the two slices have different lengths (`CHECK_EQ` of the C++).
    pub fn new(
        permission_types: &[PermissionType],
        permission_statuses: &[PermissionStatus],
    ) -> Self {
        assert_eq!(
            permission_types.len(),
            permission_statuses.len(),
            "each permission type needs one status"
        );
        let mut permission_type_to_status: Vec<(PermissionType, PermissionStatus)> = Vec::new();
        for (permission_type, status) in permission_types.iter().zip(permission_statuses) {
            match permission_type_to_status
                .iter_mut()
                .find(|(existing, _)| existing == permission_type)
            {
                Some(entry) => entry.1 = *status,
                None => permission_type_to_status.push((*permission_type, *status)),
            }
        }
        Self {
            permission_type_to_status,
        }
    }

    /// Whether the permissions for `mode` are granted.
    pub fn has_permissions_for_mode(&self, mode: XrSessionMode) -> bool {
        match Self::permission_for_mode(mode) {
            Some(permission_type) => self.has_permission_for_type(permission_type),
            None => true,
        }
    }

    /// Whether the permissions for `feature` are granted.
    pub fn has_permissions_for_feature(&self, feature: XrSessionFeature) -> bool {
        match Self::permission_for_feature(feature) {
            Some(permission_type) => self.has_permission_for_type(permission_type),
            None => true,
        }
    }

    fn has_permission_for_type(&self, permission_type: PermissionType) -> bool {
        self.permission_type_to_status
            .iter()
            .find(|(existing, _)| *existing == permission_type)
            .is_some_and(|(_, status)| *status == PermissionStatus::GRANTED)
    }

    /// The permission that a session mode needs.
    pub fn permission_for_mode(mode: XrSessionMode) -> Option<PermissionType> {
        match mode {
            XrSessionMode::Inline => Some(PermissionType::Sensors),
            XrSessionMode::ImmersiveVr => Some(PermissionType::Vr),
            XrSessionMode::ImmersiveAr => Some(PermissionType::Ar),
        }
    }

    /// The permission that a session feature needs.
    pub fn permission_for_feature(feature: XrSessionFeature) -> Option<PermissionType> {
        match feature {
            XrSessionFeature::CameraAccess => Some(PermissionType::VideoCapture),
            XrSessionFeature::HandInput => Some(PermissionType::HandTracking),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_needs_its_permission() {
        let granted = XrPermissionResults::new(&[PermissionType::Vr], &[PermissionStatus::GRANTED]);
        assert!(granted.has_permissions_for_mode(XrSessionMode::ImmersiveVr));
        assert!(!granted.has_permissions_for_mode(XrSessionMode::ImmersiveAr));
        // The inline mode needs sensors, which are not in the list.
        assert!(!granted.has_permissions_for_mode(XrSessionMode::Inline));
    }

    #[test]
    fn denied_or_asked_permission_is_not_granted() {
        let results = XrPermissionResults::new(
            &[PermissionType::Ar, PermissionType::Sensors],
            &[PermissionStatus::DENIED, PermissionStatus::ASK],
        );
        assert!(!results.has_permissions_for_mode(XrSessionMode::ImmersiveAr));
        assert!(!results.has_permissions_for_mode(XrSessionMode::Inline));
    }

    #[test]
    fn last_status_of_a_repeated_type_wins() {
        let results = XrPermissionResults::new(
            &[PermissionType::HandTracking, PermissionType::HandTracking],
            &[PermissionStatus::DENIED, PermissionStatus::GRANTED],
        );
        assert!(results.has_permissions_for_feature(XrSessionFeature::HandInput));
    }

    #[test]
    #[should_panic]
    fn types_and_statuses_must_have_the_same_length() {
        let types = [PermissionType::Vr, PermissionType::Ar];
        let statuses = [PermissionStatus::GRANTED];
        let _ = XrPermissionResults::new(&types, &statuses);
    }

    #[test]
    fn features_without_a_permission_are_allowed() {
        let results = XrPermissionResults::new(&[], &[]);
        assert!(results.has_permissions_for_feature(XrSessionFeature::Depth));
        assert!(!results.has_permissions_for_feature(XrSessionFeature::CameraAccess));
        assert_eq!(
            XrPermissionResults::permission_for_feature(XrSessionFeature::CameraAccess),
            Some(PermissionType::VideoCapture)
        );
    }
}
