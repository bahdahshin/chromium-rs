// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_transformation_unittest.cc`.

use crate::video_transformation::{
    is_orthogonal, VideoRotation, VideoTransformation, NO_TRANSFORMATION,
};

use VideoRotation::{Rotate0, Rotate180, Rotate270, Rotate90};

fn t(rotation: VideoRotation, mirrored: bool) -> VideoTransformation {
    VideoTransformation::new(rotation, mirrored)
}

// List of matrices possible when limited to {0, 90, 180, 270} & hflip
// (mirrored). Verified via ffplay.
#[test]
fn matrix_to_video_transformation() {
    let mut mat = [65536, 0, 0, 65536];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate0, false));

    mat = [-65536, 0, 0, 65536];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate0, true));

    mat = [0, 65536, -65536, 0];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate90, false));

    mat = [0, 65536, 65536, 0];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate90, true));

    mat = [-65536, 0, 0, -65536];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate180, false));

    mat = [65536, 0, 0, -65536];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate180, true));

    mat = [0, -65536, 65536, 0];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate270, false));

    mat = [0, -65536, -65536, 0];
    assert_eq!(VideoTransformation::from_matrix(mat), t(Rotate270, true));
}

#[test]
fn compute_matrix() {
    // Standard 90 degree increments with no rotation all end up rotated normally.
    let transformation = VideoTransformation::from(Rotate0);
    assert_eq!(
        VideoTransformation::from_matrix(transformation.get_matrix()),
        t(Rotate0, false)
    );
    let transformation = t(Rotate90, false);
    assert_eq!(
        VideoTransformation::from_matrix(transformation.get_matrix()),
        t(Rotate90, false)
    );
    let transformation = VideoTransformation::from(Rotate180);
    assert_eq!(
        VideoTransformation::from_matrix(transformation.get_matrix()),
        t(Rotate180, false)
    );
    let transformation = VideoTransformation::from(Rotate270);
    assert_eq!(
        VideoTransformation::from_matrix(transformation.get_matrix()),
        t(Rotate270, false)
    );

    // Test the mirrored cases.
    for rotation in [Rotate0, Rotate90, Rotate180, Rotate270] {
        let transformation = t(rotation, true);
        assert_eq!(
            VideoTransformation::from_matrix(transformation.get_matrix()),
            t(rotation, true)
        );
    }
}

#[test]
fn construct_from_angle() {
    assert_eq!(
        VideoTransformation::from_angle(0.0, false),
        t(Rotate0, false)
    );
    assert_eq!(VideoTransformation::from_angle(0.0, true), t(Rotate0, true));

    // 45 degrees rounds up. Try offset by multiples of 360, including negative.
    for base_turns in -2..=2 {
        let base = f64::from(360 * base_turns);
        assert_eq!(
            VideoTransformation::from_angle(base + 44.9, false),
            t(Rotate0, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 45.0, false),
            t(Rotate90, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 90.0 + 44.9, false),
            t(Rotate90, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 90.0 + 45.0, false),
            t(Rotate180, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 180.0 + 44.9, false),
            t(Rotate180, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 180.0 + 45.0, false),
            t(Rotate270, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 270.0 + 44.9, false),
            t(Rotate270, false)
        );
        assert_eq!(
            VideoTransformation::from_angle(base + 270.0 + 45.0, false),
            t(Rotate0, false)
        );
    }

    // Exactly 232 degrees.
    assert_eq!(
        VideoTransformation::from_angle(f64::MIN, false),
        t(Rotate270, false)
    );
    // Exactly 128 degrees.
    assert_eq!(
        VideoTransformation::from_angle(f64::MAX, false),
        t(Rotate90, false)
    );
}

#[test]
fn add() {
    // kNoTransformation is the identity transformation.
    for degrees in [0, 90, 180, 270] {
        let rotation = VideoRotation::from_degrees(degrees).unwrap_or(Rotate0);
        let mut transformation = t(rotation, false);
        assert_eq!(transformation.add(NO_TRANSFORMATION), transformation);
        assert_eq!(NO_TRANSFORMATION.add(transformation), transformation);

        transformation = t(rotation, true);
        assert_eq!(transformation.add(NO_TRANSFORMATION), transformation);
        assert_eq!(NO_TRANSFORMATION.add(transformation), transformation);
    }

    // When the base transformation is not mirrored, delta rotation adds.
    assert_eq!(
        t(Rotate90, false).add(t(Rotate90, false)),
        t(Rotate180, false)
    );
    assert_eq!(
        t(Rotate90, false).add(t(Rotate90, true)),
        t(Rotate180, true)
    );
    assert_eq!(
        t(Rotate90, false).add(t(Rotate270, false)),
        t(Rotate0, false)
    );
    assert_eq!(t(Rotate90, false).add(t(Rotate270, true)), t(Rotate0, true));

    // When the base transformation is mirrored, delta rotation is subtracted.
    assert_eq!(t(Rotate90, true).add(t(Rotate90, false)), t(Rotate0, true));
    assert_eq!(t(Rotate90, true).add(t(Rotate90, true)), t(Rotate0, false));
    assert_eq!(
        t(Rotate90, true).add(t(Rotate270, false)),
        t(Rotate180, true)
    );
    assert_eq!(
        t(Rotate90, true).add(t(Rotate270, true)),
        t(Rotate180, false)
    );
}

#[test]
fn is_orthogonal_tests() {
    // Standalone is_orthogonal(VideoRotation).
    assert!(!is_orthogonal(Rotate0));
    assert!(is_orthogonal(Rotate90));
    assert!(!is_orthogonal(Rotate180));
    assert!(is_orthogonal(Rotate270));

    // The method on VideoTransformation.
    assert!(!t(Rotate0, false).is_orthogonal());
    assert!(t(Rotate90, false).is_orthogonal());
    assert!(!t(Rotate180, false).is_orthogonal());
    assert!(t(Rotate270, false).is_orthogonal());
    assert!(!t(Rotate0, true).is_orthogonal());
    assert!(t(Rotate90, true).is_orthogonal());
    assert!(!t(Rotate180, true).is_orthogonal());
    assert!(t(Rotate270, true).is_orthogonal());
}
