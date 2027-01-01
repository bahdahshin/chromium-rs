// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/pointer_details.h` and `.cc`: the fields that touch and mouse
//! events share, for the PointerEvents API.

use std::fmt;

use ui_events_s1::event_constants::EventPointerType;
use ui_gfx_s1::geometry::vector2d::Vector2d;

/// `ui::PointerId`.
pub type PointerId = i32;

/// Pointer id which means that it needs to be initialized for all pointer
/// types.
pub const POINTER_ID_UNKNOWN: PointerId = -1;

/// Pointer id to be used by mouse events.
pub const POINTER_ID_MOUSE: PointerId = i32::MAX;

/// `ui::PointerDetails`.
#[derive(Clone, Debug)]
pub struct PointerDetails {
    /// The type of pointer device.
    pub pointer_type: EventPointerType,
    /// Radius of the X (major) axis of the touch ellipse. 0.0 if unknown.
    pub radius_x: f32,
    /// Radius of the Y (minor) axis of the touch ellipse. 0.0 if unknown.
    pub radius_y: f32,
    /// Force (pressure) of the touch. Normalized to [0, 1], except that NaN
    /// means the input device does not support pressure.
    pub force: f32,
    /// Tilt of a pen from the surface normal, in degrees, in [-90, 90]. A
    /// positive tilt_x is to the right, and a positive tilt_y is towards the
    /// user. 0.0 if unknown.
    pub tilt_x: f64,
    pub tilt_y: f64,
    /// The normalized tangential pressure, in [-1, 1]. Always 0 if the device
    /// does not support it.
    pub tangential_pressure: f32,
    /// The clockwise rotation of a pen around its own major axis, in degrees
    /// in [0, 359]. Always 0 if the device does not support it.
    pub twist: f32,
    /// An identifier that uniquely identifies a pointer during its lifetime.
    pub id: PointerId,
    /// Only used by mouse wheel events: the amount to scroll, in multiples of
    /// the wheel delta. `offset.x() > 0` and `offset.y() > 0` mean scroll left
    /// and up.
    pub offset: Vector2d,
}

impl Default for PointerDetails {
    /// `PointerDetails()`.
    fn default() -> Self {
        Self {
            pointer_type: EventPointerType::Unknown,
            radius_x: 0.0,
            radius_y: 0.0,
            force: 0.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
            tangential_pressure: 0.0,
            twist: 0.0,
            id: 0,
            offset: Vector2d::new(0, 0),
        }
    }
}

impl PointerDetails {
    /// `PointerDetails(EventPointerType, PointerId = kPointerIdUnknown)`.
    pub fn new(pointer_type: EventPointerType, pointer_id: PointerId) -> Self {
        Self::with_details(
            pointer_type,
            pointer_id,
            0.0,
            0.0,
            f32::NAN,
            0.0,
            0.0,
            0.0,
            0.0,
        )
    }

    /// `PointerDetails(EventPointerType, PointerId, float radius_x,
    /// float radius_y, float force, float twist = 0, double tilt_x = 0,
    /// double tilt_y = 0, float tangential_pressure = 0)`.
    ///
    /// A missing radius on one axis is taken from the other axis. An unknown
    /// id becomes the mouse id for a mouse, and 0 for the other types.
    #[allow(clippy::too_many_arguments)]
    pub fn with_details(
        pointer_type: EventPointerType,
        pointer_id: PointerId,
        radius_x: f32,
        radius_y: f32,
        force: f32,
        twist: f32,
        tilt_x: f64,
        tilt_y: f64,
        tangential_pressure: f32,
    ) -> Self {
        let id = if pointer_id == POINTER_ID_UNKNOWN {
            if pointer_type == EventPointerType::Mouse {
                POINTER_ID_MOUSE
            } else {
                0
            }
        } else {
            pointer_id
        };
        Self {
            pointer_type,
            // If no radius is given on one axis, the other axis is used.
            radius_x: if radius_x > 0.0 { radius_x } else { radius_y },
            radius_y: if radius_y > 0.0 { radius_y } else { radius_x },
            force,
            tilt_x,
            tilt_y,
            tangential_pressure,
            twist,
            id,
            offset: Vector2d::new(0, 0),
        }
    }
}

impl PartialEq for PointerDetails {
    /// `operator==`. Two NaN forces are equal.
    fn eq(&self, other: &Self) -> bool {
        self.pointer_type == other.pointer_type
            && self.radius_x == other.radius_x
            && self.radius_y == other.radius_y
            && (self.force == other.force || (self.force.is_nan() && other.force.is_nan()))
            && self.tilt_x == other.tilt_x
            && self.tilt_y == other.tilt_y
            && self.tangential_pressure == other.tangential_pressure
            && self.twist == other.twist
            && self.id == other.id
            && self.offset == other.offset
    }
}

/// `PointerDetails::ToString()`: the radius, force and tilt lines, with the
/// default C++ stream format of floating point numbers.
impl fmt::Display for PointerDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "radius x/y: {}/{}",
            format_cpp_general(f64::from(self.radius_x)),
            format_cpp_general(f64::from(self.radius_y))
        )?;
        writeln!(
            f,
            "force/twist: {}/{}",
            format_cpp_general(f64::from(self.force)),
            format_cpp_general(f64::from(self.twist))
        )?;
        writeln!(
            f,
            "tilt x/y: {}/{}",
            format_cpp_general(self.tilt_x),
            format_cpp_general(self.tilt_y)
        )
    }
}

/// Formats a number as `std::ostream` does by default: `%g` with six
/// significant digits.
fn format_cpp_general(value: f64) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    if value == 0.0 {
        return if value.is_sign_negative() { "-0" } else { "0" }.to_owned();
    }
    // The exponent is the one that the rounding to six digits gives.
    let scientific = format!("{:.5e}", value);
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        let mantissa = strip_fraction_zeros(mantissa.to_owned());
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{}e{}{:02}", mantissa, sign, exponent.abs())
    } else {
        let decimals = usize::try_from(5 - exponent).unwrap_or(0);
        strip_fraction_zeros(format!("{:.*}", decimals, value))
    }
}

/// Removes the zeros after the decimal point, and the point if nothing is left.
fn strip_fraction_zeros(text: String) -> String {
    if !text.contains('.') {
        return text;
    }
    let trimmed = text.trim_end_matches('0');
    trimmed.trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_id_depends_on_the_type() {
        assert_eq!(
            PointerDetails::new(EventPointerType::Mouse, POINTER_ID_UNKNOWN).id,
            POINTER_ID_MOUSE
        );
        assert_eq!(
            PointerDetails::new(EventPointerType::Touch, POINTER_ID_UNKNOWN).id,
            0
        );
        assert_eq!(PointerDetails::new(EventPointerType::Pen, 7).id, 7);
    }

    #[test]
    fn missing_radius_uses_the_other_axis() {
        let details = PointerDetails::with_details(
            EventPointerType::Touch,
            1,
            0.0,
            4.0,
            0.5,
            0.0,
            0.0,
            0.0,
            0.0,
        );
        assert_eq!(details.radius_x, 4.0);
        assert_eq!(details.radius_y, 4.0);
    }

    #[test]
    fn new_has_no_force() {
        let details = PointerDetails::new(EventPointerType::Touch, 1);
        assert!(details.force.is_nan());
        assert_eq!(details, details.clone());
    }

    #[test]
    fn text_uses_the_default_stream_format() {
        let details = PointerDetails::with_details(
            EventPointerType::Pen,
            1,
            2.5,
            2.5,
            0.25,
            90.0,
            -1.5,
            0.0,
            0.0,
        );
        assert_eq!(
            details.to_string(),
            "radius x/y: 2.5/2.5\nforce/twist: 0.25/90\ntilt x/y: -1.5/0\n"
        );
        assert_eq!(format_cpp_general(1234567.0), "1.23457e+06");
        assert_eq!(format_cpp_general(0.0001), "0.0001");
        assert_eq!(format_cpp_general(0.00001), "1e-05");
    }

    #[test]
    fn equal_nan_forces_compare_equal() {
        let a = PointerDetails::new(EventPointerType::Touch, 1);
        let b = PointerDetails::new(EventPointerType::Touch, 1);
        assert!(a == b);
        let mut c = b.clone();
        c.force = 0.5;
        assert!(a != c);
    }
}
