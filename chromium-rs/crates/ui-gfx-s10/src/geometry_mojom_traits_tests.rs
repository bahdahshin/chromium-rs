//! Port of `ui/gfx/geometry/mojom/geometry_mojom_traits_unittest.cc`.
//!
//! `mojo::test::SerializeAndDeserialize` writes a value through the
//! `StructTraits` getters into the mojom struct, then reads it back with
//! `Read`. Each test here does the same with the getter functions and the
//! `read_*` functions of [`crate::geometry_mojom_traits`]. A `false` from the C++
//! call is a `None` here.

use crate::geometry_mojom_traits as traits;
use chromium_mojom::ui::gfx::geometry::mojom::geometry as mojom;
use ui_gfx_s1::geometry::{Insets, InsetsF, Point, PointF, Size, SizeF, Vector2d, Vector2dF};
use ui_gfx_s2::geometry::{Rect, RectF};
use ui_gfx_s3::geometry::axis_transform2d::AxisTransform2d;
use ui_gfx_s3::geometry::quaternion::Quaternion;
use ui_gfx_s3::geometry::vector3d_f::Vector3dF;
use ui_gfx_s4::geometry::point3_f::Point3F;
use ui_gfx_s4::geometry::quad_f::QuadF;

fn point_to_mojom(p: &Point) -> mojom::Point {
    mojom::Point {
        x: traits::point_x(p),
        y: traits::point_y(p),
    }
}

fn point_f_to_mojom(p: &PointF) -> mojom::PointF {
    mojom::PointF {
        x: traits::point_f_x(p),
        y: traits::point_f_y(p),
    }
}

fn point3_f_to_mojom(p: &Point3F) -> mojom::Point3F {
    mojom::Point3F {
        x: traits::point3_f_x(p),
        y: traits::point3_f_y(p),
        z: traits::point3_f_z(p),
    }
}

fn size_to_mojom(s: &Size) -> mojom::Size {
    mojom::Size {
        width: traits::size_width(s),
        height: traits::size_height(s),
    }
}

fn size_f_to_mojom(s: &SizeF) -> mojom::SizeF {
    mojom::SizeF {
        width: traits::size_f_width(s),
        height: traits::size_f_height(s),
    }
}

fn rect_to_mojom(r: &Rect) -> mojom::Rect {
    mojom::Rect {
        x: traits::rect_x(r),
        y: traits::rect_y(r),
        width: traits::rect_width(r),
        height: traits::rect_height(r),
    }
}

fn rect_f_to_mojom(r: &RectF) -> mojom::RectF {
    mojom::RectF {
        x: traits::rect_f_x(r),
        y: traits::rect_f_y(r),
        width: traits::rect_f_width(r),
        height: traits::rect_f_height(r),
    }
}

fn insets_to_mojom(i: &Insets) -> mojom::Insets {
    mojom::Insets {
        top: traits::insets_top(i),
        left: traits::insets_left(i),
        bottom: traits::insets_bottom(i),
        right: traits::insets_right(i),
    }
}

fn insets_f_to_mojom(i: &InsetsF) -> mojom::InsetsF {
    mojom::InsetsF {
        top: traits::insets_f_top(i),
        left: traits::insets_f_left(i),
        bottom: traits::insets_f_bottom(i),
        right: traits::insets_f_right(i),
    }
}

fn vector2d_to_mojom(v: &Vector2d) -> mojom::Vector2d {
    mojom::Vector2d {
        x: traits::vector2d_x(v),
        y: traits::vector2d_y(v),
    }
}

fn vector2d_f_to_mojom(v: &Vector2dF) -> mojom::Vector2dF {
    mojom::Vector2dF {
        x: traits::vector2d_f_x(v),
        y: traits::vector2d_f_y(v),
    }
}

fn vector3d_f_to_mojom(v: &Vector3dF) -> mojom::Vector3dF {
    mojom::Vector3dF {
        x: traits::vector3d_f_x(v),
        y: traits::vector3d_f_y(v),
        z: traits::vector3d_f_z(v),
    }
}

fn quaternion_to_mojom(q: &Quaternion) -> mojom::Quaternion {
    mojom::Quaternion {
        x: traits::quaternion_x(q),
        y: traits::quaternion_y(q),
        z: traits::quaternion_z(q),
        w: traits::quaternion_w(q),
    }
}

fn quad_f_to_mojom(q: &QuadF) -> mojom::QuadF {
    mojom::QuadF {
        p1: point_f_to_mojom(&traits::quad_f_p1(q)),
        p2: point_f_to_mojom(&traits::quad_f_p2(q)),
        p3: point_f_to_mojom(&traits::quad_f_p3(q)),
        p4: point_f_to_mojom(&traits::quad_f_p4(q)),
    }
}

fn axis_transform2d_to_mojom(a: &AxisTransform2d) -> mojom::AxisTransform2d {
    mojom::AxisTransform2d {
        scale: vector2d_f_to_mojom(traits::axis_transform2d_scale(a)),
        translation: vector2d_f_to_mojom(traits::axis_transform2d_translation(a)),
    }
}

#[test]
fn point() {
    let (x, y) = (1234, -5678);
    let input = Point::new(x, y);
    let output = traits::read_point(&point_to_mojom(&input)).expect("valid point");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
}

#[test]
fn point_f() {
    let (x, y) = (1234.5f32, 6789.6f32);
    let input = PointF::new(x, y);
    let output = traits::read_point_f(&point_f_to_mojom(&input)).expect("valid point");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
}

#[test]
fn point3_f() {
    let (x, y, z) = (1234.5f32, 6789.6f32, 5432.1f32);
    let input = Point3F::new(x, y, z);
    let output = traits::read_point3_f(&point3_f_to_mojom(&input)).expect("valid point");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
    assert_eq!(z, output.z());
}

#[test]
fn size() {
    let (width, height) = (1234, 5678);
    let input = Size::new(width, height);
    let output = traits::read_size(&size_to_mojom(&input)).expect("valid size");
    assert_eq!(width, output.width());
    assert_eq!(height, output.height());
}

#[test]
fn size_f() {
    let (width, height) = (1234.5f32, 6789.6f32);
    let input = SizeF::new(width, height);
    let output = traits::read_size_f(&size_f_to_mojom(&input)).expect("valid size");
    assert_eq!(width, output.width());
    assert_eq!(height, output.height());
}

#[test]
fn rect() {
    let (x, y, width, height) = (1234, 5678, 4321, 8765);
    let input = Rect::from_xywh(x, y, width, height);
    let output = traits::read_rect(&rect_to_mojom(&input)).expect("valid rect");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
    assert_eq!(width, output.width());
    assert_eq!(height, output.height());
}

#[test]
fn rect_f() {
    let (x, y, width, height) = (1234.1f32, 5678.2f32, 4321.3f32, 8765.4f32);
    let input = RectF::from_xywh(x, y, width, height);
    let output = traits::read_rect_f(&rect_f_to_mojom(&input)).expect("valid rect");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
    assert_eq!(width, output.width());
    assert_eq!(height, output.height());
}

#[test]
fn insets() {
    let (top, left, bottom, right) = (1234, 5678, 4321, 8765);
    let input = Insets::tlbr(top, left, bottom, right);
    let output = traits::read_insets(&insets_to_mojom(&input)).expect("valid insets");
    assert_eq!(top, output.top());
    assert_eq!(left, output.left());
    assert_eq!(bottom, output.bottom());
    assert_eq!(right, output.right());
}

#[test]
fn insets_f() {
    let (top, left, bottom, right) = (1234.1f32, 5678.2f32, 4321.3f32, 8765.4f32);
    let input = InsetsF::tlbr(top, left, bottom, right);
    let output = traits::read_insets_f(&insets_f_to_mojom(&input)).expect("valid insets");
    assert_eq!(top, output.top());
    assert_eq!(left, output.left());
    assert_eq!(bottom, output.bottom());
    assert_eq!(right, output.right());
}

#[test]
fn vector2d() {
    let (x, y) = (1234, -5678);
    let input = Vector2d::new(x, y);
    let output = traits::read_vector2d(&vector2d_to_mojom(&input)).expect("valid vector");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
}

#[test]
fn vector2d_f() {
    let (x, y) = (1234.5f32, 6789.6f32);
    let input = Vector2dF::new(x, y);
    let output = traits::read_vector2d_f(&vector2d_f_to_mojom(&input)).expect("valid vector");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
}

#[test]
fn vector3d_f() {
    let (x, y, z) = (1234.5f32, 6789.6f32, 5432.1f32);
    let input = Vector3dF::new(x, y, z);
    let output = traits::read_vector3d_f(&vector3d_f_to_mojom(&input)).expect("valid vector");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
    assert_eq!(z, output.z());
}

#[test]
fn quaternion() {
    let (x, y, z, w) = (1234.5f64, 6789.6f64, 31415.9f64, 27182.8f64);
    let input = Quaternion::new(x, y, z, w);
    let output = traits::read_quaternion(&quaternion_to_mojom(&input)).expect("valid quaternion");
    assert_eq!(x, output.x());
    assert_eq!(y, output.y());
    assert_eq!(z, output.z());
    assert_eq!(w, output.w());
}

#[test]
fn quad_f() {
    let p1 = PointF::new(1234.5, 6789.6);
    let p2 = PointF::new(-31415.9, 27182.8);
    let p3 = PointF::new(5432.1, -5678.0);
    let p4 = PointF::new(-2468.0, -3579.1);
    let input = QuadF::new(p1, p2, p3, p4);
    let output = traits::read_quad_f(&quad_f_to_mojom(&input)).expect("valid quad");
    assert_eq!(p1, output.p1());
    assert_eq!(p2, output.p2());
    assert_eq!(p3, output.p3());
    assert_eq!(p4, output.p4());
    assert_eq!(input, output);
}

#[test]
fn axis_transform2d() {
    let scale = Vector2dF::new(2.0, 3.0);
    let translate = Vector2dF::new(10.0, 20.0);
    let input = AxisTransform2d::from_scale_and_translation(scale, translate);
    let output =
        traits::read_axis_transform2d(&axis_transform2d_to_mojom(&input)).expect("valid transform");
    assert_eq!(input, output);
}

#[test]
fn invalid_floats() {
    let nan = f32::NAN;
    let inf = f32::INFINITY;
    let dnan = f64::NAN;
    let dinf = f64::INFINITY;

    // PointF
    assert!(traits::read_point_f(&mojom::PointF { x: nan, y: 1.0 }).is_none());
    assert!(traits::read_point_f(&mojom::PointF { x: 1.0, y: inf }).is_none());

    // Point3F
    let p3 = |x: f32, y: f32, z: f32| mojom::Point3F { x, y, z };
    assert!(traits::read_point3_f(&p3(nan, 1.0, 1.0)).is_none());
    assert!(traits::read_point3_f(&p3(1.0, inf, 1.0)).is_none());
    assert!(traits::read_point3_f(&p3(1.0, 1.0, nan)).is_none());

    // SizeF
    assert!(traits::read_size_f(&mojom::SizeF {
        width: nan,
        height: 1.0
    })
    .is_none());
    assert!(traits::read_size_f(&mojom::SizeF {
        width: 1.0,
        height: inf
    })
    .is_none());

    // RectF
    assert!(traits::read_rect_f(&mojom::RectF {
        x: nan,
        y: 1.0,
        width: 1.0,
        height: 1.0
    })
    .is_none());
    assert!(traits::read_rect_f(&mojom::RectF {
        x: 1.0,
        y: 1.0,
        width: 1.0,
        height: inf
    })
    .is_none());

    // InsetsF
    assert!(traits::read_insets_f(&mojom::InsetsF {
        top: nan,
        left: 1.0,
        bottom: 1.0,
        right: 1.0
    })
    .is_none());
    assert!(traits::read_insets_f(&mojom::InsetsF {
        top: 1.0,
        left: 1.0,
        bottom: inf,
        right: 1.0
    })
    .is_none());

    // Vector2dF
    assert!(traits::read_vector2d_f(&mojom::Vector2dF { x: nan, y: 1.0 }).is_none());
    assert!(traits::read_vector2d_f(&mojom::Vector2dF { x: 1.0, y: inf }).is_none());

    // Vector3dF
    let v3 = |x: f32, y: f32, z: f32| mojom::Vector3dF { x, y, z };
    assert!(traits::read_vector3d_f(&v3(nan, 1.0, 1.0)).is_none());
    assert!(traits::read_vector3d_f(&v3(1.0, 1.0, inf)).is_none());

    // Quaternion
    assert!(traits::read_quaternion(&mojom::Quaternion {
        x: dnan,
        y: 1.0,
        z: 1.0,
        w: 1.0
    })
    .is_none());
    assert!(traits::read_quaternion(&mojom::Quaternion {
        x: 1.0,
        y: 1.0,
        z: 1.0,
        w: dinf
    })
    .is_none());
}
