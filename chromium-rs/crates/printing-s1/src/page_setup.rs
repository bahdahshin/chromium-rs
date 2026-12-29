// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/page_setup.h` and `printing/page_setup.cc`.
//!
//! Arithmetic on margins and page sizes wraps on overflow. The validity check of the printable area compares in
//! 64 bits, so that it does not overflow.

use std::cmp::max;
use std::fmt;

use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::Rect;

/// `PageMargins`: the margins of a page, in device units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageMargins {
    /// Vertical space for the overlay from the top of the sheet.
    pub header: i32,
    /// Vertical space for the overlay from the bottom of the sheet.
    pub footer: i32,
    /// Margin on each side of the sheet.
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

impl PageMargins {
    /// `PageMargins(header, footer, left, right, top, bottom)`.
    pub fn new(header: i32, footer: i32, left: i32, right: i32, top: i32, bottom: i32) -> Self {
        Self {
            header,
            footer,
            left,
            right,
            top,
            bottom,
        }
    }

    /// `Clear`: sets all margins to zero.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// `IsEmpty`: whether all margins are zero.
    pub fn is_empty(&self) -> bool {
        self.header == 0
            && self.footer == 0
            && self.left == 0
            && self.right == 0
            && self.top == 0
            && self.bottom == 0
    }
}

/// `PageMargins::ToString`. The closing parenthesis is in the C++ text too.
impl fmt::Display for PageMargins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "header={}, footer={}, left={}, right={}, top={}, bottom={})",
            self.header, self.footer, self.left, self.right, self.top, self.bottom
        )
    }
}

/// `IsValidPrintableArea`: the printable area is not empty, lies within the
/// page, and is not centred on the page's far side.
fn is_valid_printable_area(page_size: Size, printable_area: Rect) -> bool {
    let (width, height) = (i64::from(page_size.width()), i64::from(page_size.height()));
    let (x, y) = (i64::from(printable_area.x()), i64::from(printable_area.y()));
    let right = i64::from(printable_area.right());
    let bottom = i64::from(printable_area.bottom());
    !printable_area.is_empty()
        && x >= 0
        && y >= 0
        && right <= width
        && bottom <= height
        && x * 2 < width
        && y * 2 < height
        && right * 2 > width
        && bottom * 2 > height
}

/// `PageSetup`: the sizes and margins of a page, and the areas that can be used
/// for the content and the overlays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageSetup {
    /// Physical size of the page, including non-printable margins.
    physical_size: Size,
    /// The printable area as specified by the printer driver. We can't get
    /// larger than this.
    printable_area: Rect,
    /// The printable area for headers and footers.
    overlay_area: Rect,
    /// The printable area as selected by the user's margins.
    content_area: Rect,
    /// Effective margins.
    effective_margins: PageMargins,
    /// Requested margins.
    requested_margins: PageMargins,
    /// True when `effective_margins` respects `printable_area` else false.
    forced_margins: bool,
    /// Space that must be kept free for the overlays.
    text_height: i32,
}

impl PageSetup {
    /// `PageSetup(physical_size, printable_area, requested_margins,
    /// forced_margins, text_height)`.
    pub fn new(
        physical_size: Size,
        printable_area: Rect,
        requested_margins: PageMargins,
        forced_margins: bool,
        text_height: i32,
    ) -> Self {
        let mut setup = Self {
            requested_margins,
            forced_margins,
            ..Self::default()
        };
        setup.init(physical_size, printable_area, text_height);
        setup
    }

    /// `GetSymmetricalPrintableArea`: the largest area centred on the page
    /// that has the same margins on every side. An empty rectangle when the
    /// printable area is not valid.
    pub fn get_symmetrical_printable_area(page_size: Size, printable_area: Rect) -> Rect {
        if !is_valid_printable_area(page_size, printable_area) {
            return Rect::default();
        }
        let left_right_margin = max(
            printable_area.x(),
            page_size.width().wrapping_sub(printable_area.right()),
        );
        let top_bottom_margin = max(
            printable_area.y(),
            page_size.height().wrapping_sub(printable_area.bottom()),
        );
        let width = page_size
            .width()
            .wrapping_sub(left_right_margin.wrapping_mul(2));
        let height = page_size
            .height()
            .wrapping_sub(top_bottom_margin.wrapping_mul(2));
        let mut symmetrical_printable_area = Rect::from_size(page_size);
        symmetrical_printable_area.clamp_to_centered_size(Size::new(width, height));
        symmetrical_printable_area
    }

    /// `Clear`: empties the sizes and areas, and clears the effective margins
    /// and the forced flag. The requested margins are not changed.
    pub fn clear(&mut self) {
        self.physical_size = Size::new(0, 0);
        self.printable_area = Rect::from_xywh(0, 0, 0, 0);
        self.overlay_area = Rect::from_xywh(0, 0, 0, 0);
        self.content_area = Rect::from_xywh(0, 0, 0, 0);
        self.effective_margins.clear();
        self.text_height = 0;
        self.forced_margins = false;
    }

    /// `Init`: sets the physical size, printable area and text height, and
    /// recalculates the areas with the requested margins.
    pub fn init(&mut self, physical_size: Size, printable_area: Rect, text_height: i32) {
        debug_assert!(printable_area.right() <= physical_size.width());
        // The bottom is not checked: some printer drivers report a printable
        // area that is taller than the page.
        debug_assert!(printable_area.x() >= 0);
        debug_assert!(printable_area.y() >= 0);
        debug_assert!(text_height >= 0);
        self.physical_size = physical_size;
        self.printable_area = printable_area;
        self.text_height = text_height;
        let requested_margins = self.requested_margins;
        self.set_requested_margins_and_calculate_sizes(requested_margins);
    }

    /// Uses `requested_margins` as long as they fall inside the printable area.
    pub fn set_requested_margins(&mut self, requested_margins: PageMargins) {
        self.forced_margins = false;
        self.set_requested_margins_and_calculate_sizes(requested_margins);
    }

    /// Ignores the printable area, and sets the margins to `requested_margins`.
    pub fn force_requested_margins(&mut self, requested_margins: PageMargins) {
        self.forced_margins = true;
        self.set_requested_margins_and_calculate_sizes(requested_margins);
    }

    /// Flips the orientation of the page and recalculates all page areas.
    pub fn flip_orientation(&mut self) {
        let width = self.physical_size.width();
        let height = self.physical_size.height();
        if width != 0 && height != 0 {
            let new_size = Size::new(height, width);
            let printable = self.printable_area;
            let new_y = width.wrapping_sub(printable.width().wrapping_add(printable.x()));
            let new_printable_area =
                Rect::from_xywh(printable.y(), new_y, printable.height(), printable.width());
            self.init(new_size, new_printable_area, self.text_height);
        }
    }

    pub fn physical_size(&self) -> Size {
        self.physical_size
    }

    pub fn overlay_area(&self) -> Rect {
        self.overlay_area
    }

    pub fn content_area(&self) -> Rect {
        self.content_area
    }

    pub fn printable_area(&self) -> Rect {
        self.printable_area
    }

    pub fn effective_margins(&self) -> PageMargins {
        self.effective_margins
    }

    pub fn requested_margins(&self) -> PageMargins {
        self.requested_margins
    }

    pub fn forced_margins(&self) -> bool {
        self.forced_margins
    }

    pub fn text_height(&self) -> i32 {
        self.text_height
    }

    /// Stores `requested_margins` and updates the page setup values.
    fn set_requested_margins_and_calculate_sizes(&mut self, requested_margins: PageMargins) {
        self.requested_margins = requested_margins;
        if self.physical_size.width() != 0 && self.physical_size.height() != 0 {
            if self.forced_margins {
                self.calculate_sizes_within_rect(Rect::from_size(self.physical_size), 0);
            } else {
                self.calculate_sizes_within_rect(self.printable_area, self.text_height);
            }
        }
    }

    /// Calculates `overlay_area`, `effective_margins` and `content_area`, based
    /// on a constraint of `bounds` and `text_height`.
    fn calculate_sizes_within_rect(&mut self, bounds: Rect, text_height: i32) {
        let physical = self.physical_size;
        let requested = self.requested_margins;

        // Calculate the effective margins. The tricky part.
        let mut effective = PageMargins::default();
        effective.header = max(requested.header, bounds.y());
        effective.footer = max(
            requested.footer,
            physical.height().wrapping_sub(bounds.bottom()),
        );
        effective.left = max(requested.left, bounds.x());
        effective.top = max(
            max(requested.top, bounds.y()),
            effective.header.wrapping_add(text_height),
        );
        effective.right = max(
            requested.right,
            physical.width().wrapping_sub(bounds.right()),
        );
        effective.bottom = max(
            max(
                requested.bottom,
                physical.height().wrapping_sub(bounds.bottom()),
            ),
            effective.footer.wrapping_add(text_height),
        );
        self.effective_margins = effective;

        // Calculate the overlay area. If the margins are excessive, the
        // overlay_area size will be (0, 0).
        let mut overlay = Rect::default();
        overlay.set_x(effective.left);
        overlay.set_y(effective.header);
        overlay.set_width(max(
            0,
            physical
                .width()
                .wrapping_sub(effective.right)
                .wrapping_sub(overlay.x()),
        ));
        overlay.set_height(max(
            0,
            physical
                .height()
                .wrapping_sub(effective.footer)
                .wrapping_sub(overlay.y()),
        ));
        self.overlay_area = overlay;

        // Calculate the content area. If the margins are excessive, the
        // content_area size will be (0, 0).
        let mut content = Rect::default();
        content.set_x(effective.left);
        content.set_y(effective.top);
        content.set_width(max(
            0,
            physical
                .width()
                .wrapping_sub(effective.right)
                .wrapping_sub(content.x()),
        ));
        content.set_height(max(
            0,
            physical
                .height()
                .wrapping_sub(effective.bottom)
                .wrapping_sub(content.y()),
        ));
        self.content_area = content;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A xorshift generator, in place of `base::test::InsecureRandomGenerator`.
    /// The expected values are computed from the inputs, so any generator will do.
    struct XorShift(u64);

    impl XorShift {
        fn next_u32(&mut self) -> u32 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            (x >> 32) as u32
        }
    }

    #[test]
    fn random() {
        // The C++ test uses the time as its seed. Here a range of fixed seeds is
        // tried, so that a failure can be reproduced.
        for seed in 1..=500u64 {
            let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let k_max = 10;
            let mut random_int = || (rng.next_u32() % k_max) as i32;

            // Margins.
            let margins = PageMargins {
                header: random_int(),
                footer: random_int(),
                left: random_int(),
                top: random_int(),
                right: random_int(),
                bottom: random_int(),
            };
            let k_text_height = random_int();

            // Page description.
            let page_size = Size::new(100 + random_int(), 200 + random_int());
            let x = random_int();
            let y = random_int();
            let mut printable_area = Rect::from_xywh(x, y, 0, 0);
            let w = page_size.width() - random_int() - printable_area.x();
            printable_area.set_width(w);
            let h = page_size.height() - random_int() - printable_area.y();
            printable_area.set_height(h);

            // Make the calculations.
            let mut setup = PageSetup::default();
            setup.set_requested_margins(margins);
            setup.init(page_size, printable_area, k_text_height);

            // Calculate the effective margins.
            let mut effective = PageMargins::default();
            effective.header = max(margins.header, printable_area.y());
            effective.left = max(margins.left, printable_area.x());
            effective.top = max(margins.top, effective.header + k_text_height);
            effective.footer = max(margins.footer, page_size.height() - printable_area.bottom());
            effective.right = max(margins.right, page_size.width() - printable_area.right());
            effective.bottom = max(margins.bottom, effective.footer + k_text_height);

            // Calculate the overlay area.
            let overlay_area = Rect::from_xywh(
                effective.left,
                effective.header,
                page_size.width() - effective.right - effective.left,
                page_size.height() - effective.footer - effective.header,
            );
            // Calculate the content area.
            let content_area = Rect::from_xywh(
                overlay_area.x(),
                effective.top,
                overlay_area.width(),
                page_size.height() - effective.bottom - effective.top,
            );

            assert_eq!(page_size, setup.physical_size(), "seed {seed}");
            assert_eq!(overlay_area, setup.overlay_area(), "seed {seed}");
            assert_eq!(content_area, setup.content_area(), "seed {seed}");
            assert_eq!(
                effective.header,
                setup.effective_margins().header,
                "seed {seed}"
            );
            assert_eq!(
                effective.footer,
                setup.effective_margins().footer,
                "seed {seed}"
            );
            assert_eq!(
                effective.left,
                setup.effective_margins().left,
                "seed {seed}"
            );
            assert_eq!(effective.top, setup.effective_margins().top, "seed {seed}");
            assert_eq!(
                effective.right,
                setup.effective_margins().right,
                "seed {seed}"
            );
            assert_eq!(
                effective.bottom,
                setup.effective_margins().bottom,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn hard_coded() {
        // Margins.
        let margins = PageMargins::new(2, 2, 4, 4, 4, 4);
        let k_text_height = 3;

        // Page description.
        let page_size = Size::new(100, 100);
        let printable_area = Rect::from_xywh(3, 3, 94, 94);

        // Make the calculations.
        let mut setup = PageSetup::default();
        setup.set_requested_margins(margins);
        setup.init(page_size, printable_area, k_text_height);

        // Calculate the effective margins.
        let effective = PageMargins::new(3, 3, 4, 4, 6, 6);
        // Calculate the overlay area.
        let overlay_area = Rect::from_xywh(4, 3, 92, 94);
        // Calculate the content area.
        let content_area = Rect::from_xywh(4, 6, 92, 88);

        assert_eq!(page_size, setup.physical_size());
        assert_eq!(overlay_area, setup.overlay_area());
        assert_eq!(content_area, setup.content_area());
        assert_eq!(effective, setup.effective_margins());
    }

    #[test]
    fn out_of_range_margins() {
        // header, footer, left, right, top, bottom.
        let margins = PageMargins::new(0, 0, -10, -12, -11, -13);
        let page_size = Size::new(100, 100);
        let printable_area = Rect::from_xywh(1, 2, 96, 94);

        // Make the calculations.
        let mut setup = PageSetup::default();
        setup.set_requested_margins(margins);
        setup.init(page_size, printable_area, 0);

        assert_eq!(setup.effective_margins().left, 1);
        assert_eq!(setup.effective_margins().top, 2);
        assert_eq!(setup.effective_margins().right, 3);
        assert_eq!(setup.effective_margins().bottom, 4);

        setup.force_requested_margins(margins);
        assert_eq!(setup.effective_margins().left, 0);
        assert_eq!(setup.effective_margins().top, 0);
        assert_eq!(setup.effective_margins().right, 0);
        assert_eq!(setup.effective_margins().bottom, 0);
    }

    #[test]
    fn flip_orientation() {
        // Margins.
        let margins = PageMargins::new(2, 3, 4, 6, 14, 7);
        let k_text_height = 5;

        // Page description.
        let page_size = Size::new(100, 70);
        let printable_area = Rect::from_xywh(8, 9, 92, 50);

        // Make the calculations.
        let mut setup = PageSetup::default();
        setup.set_requested_margins(margins);
        setup.init(page_size, printable_area, k_text_height);

        let overlay_area = Rect::from_xywh(8, 9, 86, 50);
        let content_area = Rect::from_xywh(8, 14, 86, 40);

        assert_eq!(page_size, setup.physical_size());
        assert_eq!(overlay_area, setup.overlay_area());
        assert_eq!(content_area, setup.content_area());
        assert_eq!(setup.effective_margins().left, 8);
        assert_eq!(setup.effective_margins().top, 14);
        assert_eq!(setup.effective_margins().right, 6);
        assert_eq!(setup.effective_margins().bottom, 16);

        // Flip the orientation.
        setup.flip_orientation();

        // Expected values.
        let flipped_page_size = Size::new(70, 100);
        let flipped_printable_area = Rect::from_xywh(9, 0, 50, 92);
        let flipped_overlay_area = Rect::from_xywh(9, 2, 50, 90);
        let flipped_content_area = Rect::from_xywh(9, 14, 50, 73);

        assert_eq!(flipped_page_size, setup.physical_size());
        assert_eq!(flipped_overlay_area, setup.overlay_area());
        assert_eq!(flipped_content_area, setup.content_area());
        assert_eq!(flipped_printable_area, setup.printable_area());

        // Margin values are updated as per the flipped values.
        assert_eq!(setup.effective_margins().left, 9);
        assert_eq!(setup.effective_margins().top, 14);
        assert_eq!(setup.effective_margins().right, 11);
        assert_eq!(setup.effective_margins().bottom, 13);

        // Force requested margins and flip the orientation.
        setup.init(page_size, printable_area, k_text_height);
        setup.force_requested_margins(margins);
        assert_eq!(setup.effective_margins().left, 4);
        assert_eq!(setup.effective_margins().top, 14);
        assert_eq!(setup.effective_margins().right, 6);
        assert_eq!(setup.effective_margins().bottom, 7);

        // Flip the orientation.
        setup.flip_orientation();

        // Expected values.
        let new_printable_area = Rect::from_xywh(9, 0, 50, 92);
        let new_overlay_area = Rect::from_xywh(4, 2, 60, 95);
        let new_content_area = Rect::from_xywh(4, 14, 60, 79);

        assert_eq!(flipped_page_size, setup.physical_size());
        assert_eq!(new_overlay_area, setup.overlay_area());
        assert_eq!(new_content_area, setup.content_area());
        assert_eq!(new_printable_area, setup.printable_area());

        // Margins values are changed respectively.
        assert_eq!(setup.effective_margins().left, 4);
        assert_eq!(setup.effective_margins().top, 14);
        assert_eq!(setup.effective_margins().right, 6);
        assert_eq!(setup.effective_margins().bottom, 7);
    }

    #[test]
    fn get_symmetrical_printable_area() {
        let area = PageSetup::get_symmetrical_printable_area(
            Size::new(612, 792),
            Rect::from_xywh(0, 0, 560, 750),
        );
        assert_eq!(Rect::from_xywh(52, 42, 508, 708), area);

        let area = PageSetup::get_symmetrical_printable_area(
            Size::new(612, 792),
            Rect::from_xywh(50, 60, 550, 700),
        );
        assert_eq!(Rect::from_xywh(50, 60, 512, 672), area);

        let invalid = [
            Rect::from_xywh(-1, 60, 520, 700),
            Rect::from_xywh(50, -1, 520, 700),
            Rect::from_xywh(100, 60, 520, 700),
            Rect::from_xywh(50, 100, 520, 700),
            Rect::from_xywh(400, 60, 212, 700),
            Rect::from_xywh(40, 600, 212, 192),
        ];
        for printable_area in invalid {
            let area =
                PageSetup::get_symmetrical_printable_area(Size::new(612, 792), printable_area);
            assert_eq!(Rect::default(), area);
        }
    }

    #[test]
    fn page_margins_to_string() {
        let margins = PageMargins::new(1, 2, 3, 4, 5, 6);
        assert_eq!(
            margins.to_string(),
            "header=1, footer=2, left=3, right=4, top=5, bottom=6)"
        );
        assert!(PageMargins::default().is_empty());
        assert!(!margins.is_empty());
    }
}
