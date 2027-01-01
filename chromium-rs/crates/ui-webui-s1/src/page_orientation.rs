// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/page_orientation.{h,cc}`.

/// Allowed page orientations. The values permit simple modular arithmetic on
/// orientations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PageOrientation {
    /// Original orientation.
    #[default]
    Original = 0,
    /// Rotated clockwise 90 degrees.
    Clockwise90 = 1,
    /// Rotated (clockwise) 180 degrees.
    Clockwise180 = 2,
    /// Rotated clockwise 270 degrees (counterclockwise 90 degrees).
    Clockwise270 = 3,
}

impl PageOrientation {
    /// Last enumeration value (`kLast` in C++, equal to `kClockwise270`).
    pub const LAST: PageOrientation = PageOrientation::Clockwise270;

    /// The number of orientations, `kLast + 1` in C++.
    const COUNT: u8 = PageOrientation::LAST as u8 + 1;

    /// Converts an index in `0..COUNT` back to an orientation.
    fn from_index(index: u8) -> PageOrientation {
        match index {
            0 => PageOrientation::Original,
            1 => PageOrientation::Clockwise90,
            2 => PageOrientation::Clockwise180,
            3 => PageOrientation::Clockwise270,
            // The index is always reduced modulo COUNT by the callers.
            _ => unreachable!(),
        }
    }
}

/// Returns the number of 90 degree clockwise rotation steps for `orientation`.
/// The return value is appropriate for use with PDFium APIs that expect a
/// rotation value.
pub const fn get_clockwise_rotation_steps(orientation: PageOrientation) -> i32 {
    match orientation {
        PageOrientation::Original => 0,
        PageOrientation::Clockwise90 => 1,
        PageOrientation::Clockwise180 => 2,
        PageOrientation::Clockwise270 => 3,
    }
}

/// Converts 90 degree clockwise rotation steps to `PageOrientation`.
/// `steps` must be non-negative. This is the reverse of
/// [`get_clockwise_rotation_steps`].
///
/// # Panics
///
/// Panics if `steps` is negative (`CHECK_GE(steps, 0)` in C++).
pub fn page_orientation_from_clockwise_rotation_steps(steps: i32) -> PageOrientation {
    assert!(steps >= 0, "rotation steps must be non-negative");
    let index = (steps % i32::from(PageOrientation::COUNT)) as u8;
    PageOrientation::from_index(index)
}

/// Whether the page orientation is `kClockwise90` or `kClockwise270`.
pub const fn is_transposed_page_orientation(orientation: PageOrientation) -> bool {
    match orientation {
        PageOrientation::Original | PageOrientation::Clockwise180 => false,
        PageOrientation::Clockwise90 | PageOrientation::Clockwise270 => true,
    }
}

/// Adds two orientations together. This works because the underlying integer
/// values have been chosen to allow modular arithmetic.
fn add_orientations(first: PageOrientation, second: PageOrientation) -> PageOrientation {
    let first_int = first as u8;
    let second_int = second as u8;
    PageOrientation::from_index((first_int + second_int) % PageOrientation::COUNT)
}

/// Rotates a page orientation clockwise by one step (90 degrees).
pub fn rotate_clockwise(orientation: PageOrientation) -> PageOrientation {
    add_orientations(orientation, PageOrientation::Clockwise90)
}

/// Rotates a page orientation counterclockwise by one step (90 degrees).
pub fn rotate_counterclockwise(orientation: PageOrientation) -> PageOrientation {
    // Adding `kLast` is equivalent to rotating one step counterclockwise.
    add_orientations(orientation, PageOrientation::LAST)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_clockwise_rotation_steps_test() {
        assert_eq!(get_clockwise_rotation_steps(PageOrientation::Original), 0);
        assert_eq!(
            get_clockwise_rotation_steps(PageOrientation::Clockwise90),
            1
        );
        assert_eq!(
            get_clockwise_rotation_steps(PageOrientation::Clockwise180),
            2
        );
        assert_eq!(
            get_clockwise_rotation_steps(PageOrientation::Clockwise270),
            3
        );
    }

    #[test]
    fn page_orientation_from_clockwise_rotation_steps_test() {
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(0),
            PageOrientation::Original
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(1),
            PageOrientation::Clockwise90
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(2),
            PageOrientation::Clockwise180
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(3),
            PageOrientation::Clockwise270
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(4),
            PageOrientation::Original
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(5),
            PageOrientation::Clockwise90
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(100),
            PageOrientation::Original
        );
        assert_eq!(
            page_orientation_from_clockwise_rotation_steps(101),
            PageOrientation::Clockwise90
        );
    }

    #[test]
    #[should_panic]
    fn page_orientation_from_clockwise_rotation_steps_negative_panics() {
        let _ = page_orientation_from_clockwise_rotation_steps(-1);
    }

    #[test]
    fn is_transposed_page_orientation_test() {
        assert!(!is_transposed_page_orientation(PageOrientation::Original));
        assert!(is_transposed_page_orientation(PageOrientation::Clockwise90));
        assert!(!is_transposed_page_orientation(
            PageOrientation::Clockwise180
        ));
        assert!(is_transposed_page_orientation(
            PageOrientation::Clockwise270
        ));
    }

    #[test]
    fn rotate_clockwise_test() {
        assert_eq!(
            rotate_clockwise(PageOrientation::Original),
            PageOrientation::Clockwise90
        );
        assert_eq!(
            rotate_clockwise(PageOrientation::Clockwise90),
            PageOrientation::Clockwise180
        );
        assert_eq!(
            rotate_clockwise(PageOrientation::Clockwise180),
            PageOrientation::Clockwise270
        );
        assert_eq!(
            rotate_clockwise(PageOrientation::Clockwise270),
            PageOrientation::Original
        );
        assert_eq!(
            rotate_clockwise(PageOrientation::LAST),
            PageOrientation::Original
        );
    }

    #[test]
    fn rotate_counterclockwise_test() {
        assert_eq!(
            rotate_counterclockwise(PageOrientation::Original),
            PageOrientation::Clockwise270
        );
        assert_eq!(
            rotate_counterclockwise(PageOrientation::Clockwise90),
            PageOrientation::Original
        );
        assert_eq!(
            rotate_counterclockwise(PageOrientation::Clockwise180),
            PageOrientation::Clockwise90
        );
        assert_eq!(
            rotate_counterclockwise(PageOrientation::Clockwise270),
            PageOrientation::Clockwise180
        );
        assert_eq!(
            rotate_counterclockwise(PageOrientation::LAST),
            PageOrientation::Clockwise180
        );
    }
}
