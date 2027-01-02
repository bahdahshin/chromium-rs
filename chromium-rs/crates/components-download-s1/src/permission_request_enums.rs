// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/permissions/permission_request_enums.h`. The header
//! declares enums only. The C++ `kMaxValue` and `NUM` entries are the associated
//! `MAX_VALUE` constants here, or are left out when they only count.

/// `permissions::PermissionRequestGestureType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionRequestGestureType {
    Unknown,
    Gesture,
    NoGesture,
}

/// `permissions::PermissionRequestRelevance`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionRequestRelevance {
    Unspecified = 0,
    VeryLow = 1,
    Low = 2,
    Medium = 3,
    High = 4,
    VeryHigh = 5,
}

impl PermissionRequestRelevance {
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionRequestRelevance = PermissionRequestRelevance::VeryHigh;
}

/// `permissions::PermissionRequestLikelihood`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionRequestLikelihood {
    Unspecified = 0,
    VeryUnlikely = 1,
    Unlikely = 2,
    Neutral = 3,
    Likely = 4,
    VeryLikely = 5,
}

impl PermissionRequestLikelihood {
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionRequestLikelihood = PermissionRequestLikelihood::VeryLikely;
}

/// `permissions::PermissionAiRelevanceModel`. The value 1 is deprecated.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionAiRelevanceModel {
    Unknown = 0,
    AiV4 = 2,
}

impl PermissionAiRelevanceModel {
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionAiRelevanceModel = PermissionAiRelevanceModel::AiV4;
}

/// `permissions::PermissionPredictionSource`. The values 3 and 4 are
/// deprecated.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionPredictionSource {
    NoCpssModel = 0,
    OnDeviceCpssV1Model = 1,
    ServerSideCpssV3Model = 2,
    OnDeviceAiv4AndServerSideModel = 5,
}

impl PermissionPredictionSource {
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionPredictionSource =
        PermissionPredictionSource::OnDeviceAiv4AndServerSideModel;
}

/// `permissions::LanguageDetectionStatus`. The C++ enum is unscoped.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LanguageDetectionStatus {
    NoResultDueToTimeout = 0,
    ImmediatelyAvailableEnglish = 1,
    ImmediatelyAvailableNotEnglish = 2,
    DelayedDetectedEnglish = 3,
    DelayedDetectedNotEnglish = 4,
}

impl LanguageDetectionStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: LanguageDetectionStatus =
        LanguageDetectionStatus::DelayedDetectedNotEnglish;
}

/// `permissions::PredictionModelType`. The values 3 and 4 are deprecated.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PredictionModelType {
    Unknown = 0,
    ServerSideCpssV3Model = 1,
    OnDeviceCpssV1Model = 2,
    OnDeviceAiV4Model = 5,
}

impl PredictionModelType {
    /// `kMaxValue`.
    pub const MAX_VALUE: PredictionModelType = PredictionModelType::OnDeviceAiV4Model;
}

/// `permissions::PermissionPredictionSupportedType`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionPredictionSupportedType {
    Notifications = 0,
    Geolocation = 1,
}

impl PermissionPredictionSupportedType {
    /// `kMaxValue`.
    pub const MAX_VALUE: PermissionPredictionSupportedType =
        PermissionPredictionSupportedType::Geolocation;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximum_values_are_the_last_listed() {
        assert_eq!(PermissionRequestRelevance::MAX_VALUE as i32, 5);
        assert_eq!(PermissionRequestLikelihood::MAX_VALUE as i32, 5);
        assert_eq!(PermissionAiRelevanceModel::MAX_VALUE as i32, 2);
        assert_eq!(PermissionPredictionSource::MAX_VALUE as i32, 5);
        assert_eq!(LanguageDetectionStatus::MAX_VALUE as i32, 4);
        assert_eq!(PredictionModelType::MAX_VALUE as i32, 5);
        assert_eq!(PermissionPredictionSupportedType::MAX_VALUE as i32, 1);
    }
}
