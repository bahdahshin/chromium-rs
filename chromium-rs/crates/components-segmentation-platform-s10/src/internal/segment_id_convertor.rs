// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/segment_id_convertor.h`
//! and `segment_id_convertor.cc`.

use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use chromium_proto::components::segmentation_platform::public::proto::segmentation_platform::SegmentId;

/// The largest value of the `OptimizationTarget` enum, the `_MAX` of the C++
/// protobuf class. It is the largest value in `optimization_guide`'s
/// `models.proto`.
const OPTIMIZATION_TARGET_MAX: i32 = 78;

// The C++ DCHECK: every optimization target is below the segment id limit.
const _: () = assert!(OPTIMIZATION_TARGET_MAX < SegmentId::MAX_OPTIMIZATION_TARGET.0);

/// `SegmentIdToOptimizationTarget`: `None` when the segment id is at or above
/// `MAX_OPTIMIZATION_TARGET`. Negative ids are passed through, as the C++
/// `static_cast` does.
pub fn segment_id_to_optimization_target(segment_id: SegmentId) -> Option<OptimizationTarget> {
    if segment_id.0 >= SegmentId::MAX_OPTIMIZATION_TARGET.0 {
        return None;
    }
    Some(OptimizationTarget(segment_id.0))
}

/// `OptimizationTargetToSegmentId`.
pub fn optimization_target_to_segment_id(segment_id: OptimizationTarget) -> SegmentId {
    SegmentId(segment_id.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_target_converts() {
        assert_eq!(
            segment_id_to_optimization_target(SegmentId::OPTIMIZATION_TARGET_UNKNOWN),
            Some(OptimizationTarget::OPTIMIZATION_TARGET_UNKNOWN)
        );
    }

    #[test]
    fn limit_is_excluded() {
        assert_eq!(
            segment_id_to_optimization_target(SegmentId(SegmentId::MAX_OPTIMIZATION_TARGET.0 - 1)),
            Some(OptimizationTarget(SegmentId::MAX_OPTIMIZATION_TARGET.0 - 1))
        );
        assert_eq!(
            segment_id_to_optimization_target(SegmentId::MAX_OPTIMIZATION_TARGET),
            None
        );
        assert_eq!(segment_id_to_optimization_target(SegmentId(1000)), None);
    }

    #[test]
    fn negative_ids_pass_through() {
        assert_eq!(
            segment_id_to_optimization_target(SegmentId(-1)),
            Some(OptimizationTarget(-1))
        );
    }

    #[test]
    fn round_trip() {
        for value in [0, 1, 58, 998] {
            let segment = SegmentId(value);
            let target = optimization_target_to_segment_id(OptimizationTarget(value));
            assert_eq!(target, segment);
            assert_eq!(
                segment_id_to_optimization_target(segment).map(optimization_target_to_segment_id),
                if value < SegmentId::MAX_OPTIMIZATION_TARGET.0 {
                    Some(segment)
                } else {
                    None
                }
            );
        }
    }
}
