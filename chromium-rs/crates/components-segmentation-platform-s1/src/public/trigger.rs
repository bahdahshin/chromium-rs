// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/public/trigger.h`.

/// `TrainingRequestId`: identifies one training data request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrainingRequestId(i64);

impl TrainingRequestId {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i64) -> Self {
        TrainingRequestId(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> i64 {
        self.0
    }
}

/// `FeatureProcessorStateId`. The C++ uses the same tag as `TrainingRequestId`,
/// so both are the same type.
pub type FeatureProcessorStateId = TrainingRequestId;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_zero_and_values_round_trip() {
        assert_eq!(TrainingRequestId::default().get_unsafe_value(), 0);
        let id = FeatureProcessorStateId::from_unsafe_value(42);
        assert_eq!(id.get_unsafe_value(), 42);
        assert!(TrainingRequestId::from_unsafe_value(1) > TrainingRequestId::default());
    }
}
