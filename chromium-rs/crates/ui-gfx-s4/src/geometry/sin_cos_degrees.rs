// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/sin_cos_degrees.h`. The header has no `.cc`, and
//! no slice ports it, so it is ported here for `Transform`.

use std::f64::consts::SQRT_2;

/// `gfx::SinCos`: the sine and cosine of an angle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SinCos {
    pub sin: f64,
    pub cos: f64,
}

impl SinCos {
    /// True for an angle of zero, where the sine is 0 and the cosine is 1.
    pub fn is_zero_angle(&self) -> bool {
        self.sin == 0.0 && self.cos == 1.0
    }
}

/// `SinCosDegrees`: the sine and cosine of `degrees`, with exact results at
/// multiples of 90 degrees.
pub fn sin_cos_degrees(degrees: f64) -> SinCos {
    // Range-reduce, so that large arguments do not lose accuracy. The octant
    // is [0..45] after the reduction, with the odd octants flipped.
    if degrees > -90_000_000.0 && degrees < 90_000_000.0 {
        let n45degrees = degrees / 45.0;
        let mut octant = n45degrees as i32;
        if f64::from(octant) == n45degrees {
            let h = SQRT_2 / 2.0;
            let table = [
                SinCos { sin: 0.0, cos: 1.0 },
                SinCos { sin: h, cos: h },
                SinCos { sin: 1.0, cos: 0.0 },
                SinCos { sin: h, cos: -h },
                SinCos {
                    sin: 0.0,
                    cos: -1.0,
                },
                SinCos { sin: -h, cos: -h },
                SinCos {
                    sin: -1.0,
                    cos: 0.0,
                },
                SinCos { sin: -h, cos: h },
            ];
            // `octant & 7` for a negative octant is the same in two's complement.
            return table[(octant & 7) as usize];
        }
        if degrees < 0.0 {
            // This moves the range reduction below into [0..45], not [-45..0].
            octant -= 1;
        }
        let mut reduced = degrees - f64::from(octant) * 45.0;
        // 45..90 is handled as 45..0, using sin(90 - a) = cos(a). This also
        // covers the odd octants.
        if octant & 1 != 0 {
            reduced = 45.0 - reduced;
        }
        let rad = reduced * (std::f64::consts::PI / 180.0);
        let mut s = rad.sin();
        let mut c = rad.cos();
        // 45..135 and -135..-45 are the same as the others, with x and y
        // swapped.
        if ((octant + 1) & 2) != 0 {
            std::mem::swap(&mut s, &mut c);
        }
        // Sine is negative on the lower half.
        if (octant & 4) != 0 {
            s = -s;
        }
        // Cosine is negative on the right half.
        if ((octant + 2) & 4) != 0 {
            c = -c;
        }
        return SinCos { sin: s, cos: c };
    }
    // Slow path for extreme values.
    let reduced = degrees % 360.0;
    let rad = reduced * (std::f64::consts::PI / 180.0);
    SinCos {
        sin: rad.sin(),
        cos: rad.cos(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_at_quarter_turns() {
        assert_eq!(sin_cos_degrees(0.0), SinCos { sin: 0.0, cos: 1.0 });
        assert_eq!(sin_cos_degrees(90.0), SinCos { sin: 1.0, cos: 0.0 });
        assert_eq!(
            sin_cos_degrees(180.0),
            SinCos {
                sin: 0.0,
                cos: -1.0
            }
        );
        assert_eq!(
            sin_cos_degrees(270.0),
            SinCos {
                sin: -1.0,
                cos: 0.0
            }
        );
        assert!(sin_cos_degrees(0.0).is_zero_angle());
    }
}
