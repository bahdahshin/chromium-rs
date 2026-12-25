// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/box_unittest.cc`.

use ui_gfx_s3::geometry::vector3d_f::Vector3dF;
use ui_gfx_s4::geometry::box_f::{box_plus_vector, scale_box, union_boxes, BoxF};
use ui_gfx_s4::geometry::point3_f::Point3F;

fn b(x: f32, y: f32, z: f32, width: f32, height: f32, depth: f32) -> BoxF {
    BoxF::new(x, y, z, width, height, depth)
}

#[test]
fn constructors() {
    assert_eq!(
        b(0.0, 0.0, 0.0, 0.0, 0.0, 0.0).to_string_cc(),
        BoxF::default().to_string_cc()
    );
    assert_eq!(
        b(0.0, 0.0, 0.0, -3.0, -5.0, -7.0).to_string_cc(),
        BoxF::default().to_string_cc()
    );
    assert_eq!(
        b(0.0, 0.0, 0.0, 3.0, 5.0, 7.0).to_string_cc(),
        BoxF::from_size(3.0, 5.0, 7.0).to_string_cc()
    );
    assert_eq!(
        b(0.0, 0.0, 0.0, 0.0, 0.0, 0.0).to_string_cc(),
        BoxF::from_size(-3.0, -5.0, -7.0).to_string_cc()
    );
    assert_eq!(
        b(2.0, 4.0, 6.0, 3.0, 5.0, 7.0).to_string_cc(),
        BoxF::from_origin(Point3F::new(2.0, 4.0, 6.0), 3.0, 5.0, 7.0).to_string_cc()
    );
    assert_eq!(
        b(2.0, 4.0, 6.0, 0.0, 0.0, 0.0).to_string_cc(),
        BoxF::from_origin(Point3F::new(2.0, 4.0, 6.0), -3.0, -5.0, -7.0).to_string_cc()
    );
}

#[test]
fn is_empty() {
    assert!(b(0.0, 0.0, 0.0, 0.0, 0.0, 0.0).is_empty());
    assert!(b(1.0, 2.0, 3.0, 0.0, 0.0, 0.0).is_empty());
    assert!(b(0.0, 0.0, 0.0, 2.0, 0.0, 0.0).is_empty());
    assert!(b(1.0, 2.0, 3.0, 2.0, 0.0, 0.0).is_empty());
    assert!(b(0.0, 0.0, 0.0, 0.0, 2.0, 0.0).is_empty());
    assert!(b(1.0, 2.0, 3.0, 0.0, 2.0, 0.0).is_empty());
    assert!(b(0.0, 0.0, 0.0, 0.0, 0.0, 2.0).is_empty());
    assert!(b(1.0, 2.0, 3.0, 0.0, 0.0, 2.0).is_empty());
    assert!(!b(0.0, 0.0, 0.0, 0.0, 2.0, 2.0).is_empty());
    assert!(!b(1.0, 2.0, 3.0, 0.0, 2.0, 2.0).is_empty());
    assert!(!b(0.0, 0.0, 0.0, 2.0, 0.0, 2.0).is_empty());
    assert!(!b(1.0, 2.0, 3.0, 2.0, 0.0, 2.0).is_empty());
    assert!(!b(0.0, 0.0, 0.0, 2.0, 2.0, 0.0).is_empty());
    assert!(!b(1.0, 2.0, 3.0, 2.0, 2.0, 0.0).is_empty());
    assert!(!b(0.0, 0.0, 0.0, 2.0, 2.0, 2.0).is_empty());
    assert!(!b(1.0, 2.0, 3.0, 2.0, 2.0, 2.0).is_empty());
}

#[test]
fn union() {
    let empty_box = BoxF::default();
    let box1 = b(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    let box2 = b(0.0, 0.0, 0.0, 4.0, 6.0, 8.0);
    let box3 = b(3.0, 4.0, 5.0, 6.0, 4.0, 0.0);
    assert_eq!(
        empty_box.to_string_cc(),
        union_boxes(&empty_box, &empty_box).to_string_cc()
    );
    assert_eq!(
        box1.to_string_cc(),
        union_boxes(&empty_box, &box1).to_string_cc()
    );
    assert_eq!(
        box1.to_string_cc(),
        union_boxes(&box1, &empty_box).to_string_cc()
    );
    assert_eq!(
        box2.to_string_cc(),
        union_boxes(&empty_box, &box2).to_string_cc()
    );
    assert_eq!(
        box2.to_string_cc(),
        union_boxes(&box2, &empty_box).to_string_cc()
    );
    assert_eq!(
        box3.to_string_cc(),
        union_boxes(&empty_box, &box3).to_string_cc()
    );
    assert_eq!(
        box3.to_string_cc(),
        union_boxes(&box3, &empty_box).to_string_cc()
    );
    // box_1 is contained in box_2
    assert_eq!(
        box2.to_string_cc(),
        union_boxes(&box1, &box2).to_string_cc()
    );
    assert_eq!(
        box2.to_string_cc(),
        union_boxes(&box2, &box1).to_string_cc()
    );
    // box_1 and box_3 are disjoint
    assert_eq!(
        b(0.0, 0.0, 0.0, 9.0, 8.0, 5.0).to_string_cc(),
        union_boxes(&box1, &box3).to_string_cc()
    );
    assert_eq!(
        b(0.0, 0.0, 0.0, 9.0, 8.0, 5.0).to_string_cc(),
        union_boxes(&box3, &box1).to_string_cc()
    );
    // box_2 and box_3 intersect, but neither contains the other
    assert_eq!(
        b(0.0, 0.0, 0.0, 9.0, 8.0, 8.0).to_string_cc(),
        union_boxes(&box2, &box3).to_string_cc()
    );
    assert_eq!(
        b(0.0, 0.0, 0.0, 9.0, 8.0, 8.0).to_string_cc(),
        union_boxes(&box3, &box2).to_string_cc()
    );
}

#[test]
fn expand_to() {
    let mut box1 = BoxF::default();
    let mut box2 = b(0.0, 0.0, 0.0, 1.0, 1.0, 1.0);
    let mut box3 = b(1.0, 1.0, 1.0, 0.0, 0.0, 0.0);
    let point1 = Point3F::new(0.5, 0.5, 0.5);
    let point2 = Point3F::new(-0.5, -0.5, -0.5);
    let expected1_1 = b(0.0, 0.0, 0.0, 0.5, 0.5, 0.5);
    let expected1_2 = b(-0.5, -0.5, -0.5, 1.0, 1.0, 1.0);
    let expected2_1 = box2;
    let expected2_2 = b(-0.5, -0.5, -0.5, 1.5, 1.5, 1.5);
    let expected3_1 = b(0.5, 0.5, 0.5, 0.5, 0.5, 0.5);
    let expected3_2 = b(-0.5, -0.5, -0.5, 1.5, 1.5, 1.5);
    box1.expand_to(&point1);
    assert_eq!(expected1_1.to_string_cc(), box1.to_string_cc());
    box1.expand_to(&point2);
    assert_eq!(expected1_2.to_string_cc(), box1.to_string_cc());
    box2.expand_to(&point1);
    assert_eq!(expected2_1.to_string_cc(), box2.to_string_cc());
    box2.expand_to(&point2);
    assert_eq!(expected2_2.to_string_cc(), box2.to_string_cc());
    box3.expand_to(&point1);
    assert_eq!(expected3_1.to_string_cc(), box3.to_string_cc());
    box3.expand_to(&point2);
    assert_eq!(expected3_2.to_string_cc(), box3.to_string_cc());
}

#[test]
fn scale() {
    let box1 = b(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
    assert_eq!(
        BoxF::default().to_string_cc(),
        scale_box(&box1, 0.0, 0.0, 0.0).to_string_cc()
    );
    assert_eq!(
        box1.to_string_cc(),
        scale_box(&box1, 1.0, 1.0, 1.0).to_string_cc()
    );
    assert_eq!(
        b(4.0, 12.0, 24.0, 10.0, 24.0, 42.0).to_string_cc(),
        scale_box(&box1, 2.0, 4.0, 6.0).to_string_cc()
    );
    let mut box2 = box1;
    box2.scale(0.0);
    assert_eq!(BoxF::default().to_string_cc(), box2.to_string_cc());
    box2 = box1;
    box2.scale(1.0);
    assert_eq!(box1.to_string_cc(), box2.to_string_cc());
    box2.scale_xyz(2.0, 4.0, 6.0);
    assert_eq!(
        b(4.0, 12.0, 24.0, 10.0, 24.0, 42.0).to_string_cc(),
        box2.to_string_cc()
    );
}

#[test]
fn equals() {
    assert!(BoxF::default() == BoxF::default());
    assert!(b(2.0, 3.0, 4.0, 6.0, 8.0, 10.0) == b(2.0, 3.0, 4.0, 6.0, 8.0, 10.0));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 0.0, 0.0, 1.0));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 0.0, 1.0, 0.0));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    assert!(BoxF::default() != b(0.0, 0.0, 1.0, 0.0, 0.0, 0.0));
    assert!(BoxF::default() != b(0.0, 1.0, 0.0, 0.0, 0.0, 0.0));
    assert!(BoxF::default() != b(1.0, 0.0, 0.0, 0.0, 0.0, 0.0));
}

#[test]
fn not_equals() {
    assert!(!(BoxF::default() != BoxF::default()));
    assert!(!(b(2.0, 3.0, 4.0, 6.0, 8.0, 10.0) != b(2.0, 3.0, 4.0, 6.0, 8.0, 10.0)));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 0.0, 0.0, 1.0));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 0.0, 1.0, 0.0));
    assert!(BoxF::default() != b(0.0, 0.0, 0.0, 1.0, 0.0, 0.0));
    assert!(BoxF::default() != b(0.0, 0.0, 1.0, 0.0, 0.0, 0.0));
    assert!(BoxF::default() != b(0.0, 1.0, 0.0, 0.0, 0.0, 0.0));
    assert!(BoxF::default() != b(1.0, 0.0, 0.0, 0.0, 0.0, 0.0));
}

#[test]
fn offset() {
    let box1 = b(2.0, 3.0, 4.0, 5.0, 6.0, 7.0);
    assert_eq!(
        box1.to_string_cc(),
        box_plus_vector(&box1, &Vector3dF::new(0.0, 0.0, 0.0)).to_string_cc()
    );
    assert_eq!(
        b(3.0, 1.0, 0.0, 5.0, 6.0, 7.0).to_string_cc(),
        box_plus_vector(&box1, &Vector3dF::new(1.0, -2.0, -4.0)).to_string_cc()
    );
    let mut box2 = box1;
    box2 += Vector3dF::new(0.0, 0.0, 0.0);
    assert_eq!(box1.to_string_cc(), box2.to_string_cc());
    box2 += Vector3dF::new(1.0, -2.0, -4.0);
    assert_eq!(
        b(3.0, 1.0, 0.0, 5.0, 6.0, 7.0).to_string_cc(),
        box2.to_string_cc()
    );
}
