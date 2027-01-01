// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/draw_utils/coordinates.{h,cc}`: the rectangles of pages and
//! of the gaps around them, in document or screen coordinates.
//!
//! Integer arithmetic saturates where the C++ would overflow.

use ui_gfx_s1::geometry::{Insets, Point, Size, SizeF};
use ui_gfx_s2::geometry::rect::intersect_rects;
use ui_gfx_s2::geometry::Rect;

/// A page's rectangle along with its index in the PDF document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexedPage {
    pub index: i32,
    pub rect: Rect,
}

impl IndexedPage {
    /// Creates a page with `index` and `rect`.
    pub fn new(index: i32, rect: Rect) -> Self {
        Self { index, rect }
    }
}

/// Given a right page's `bottom_gap`, reduces it to the part that is directly
/// below the right page: moves it to `page_x` and halves its width. This
/// avoids over-drawing empty space on the already drawn left page and the
/// empty space to the right of the page.
pub fn adjust_bottom_gap_for_right_side_page(page_x: i32, bottom_gap: &mut Rect) {
    bottom_gap.set_x(page_x);
    bottom_gap.set_width(bottom_gap.width() / 2);
}

/// Horizontally centers `rect` within a document that is `doc_width` wide.
/// `doc_width` must be at least the width of `rect`.
pub fn center_rect_horizontally(doc_width: i32, rect: &mut Rect) {
    debug_assert!(doc_width >= rect.width());
    rect.set_x(doc_width.saturating_sub(rect.width()) / 2);
}

/// Widens `doc_size` to the width of `rect_size` if that is wider, and adds
/// the height of `rect_size` to its height.
pub fn expand_document_size(rect_size: Size, doc_size: &mut Size) {
    let width_diff = rect_size.width().saturating_sub(doc_size.width()).max(0);
    doc_size.enlarge(width_diff, rect_size.height());
}

/// The part of `bottom_rect` that is below `page_rect_bottom`. Returns an
/// empty rectangle if `page_rect_bottom` is at or below the bottom of
/// `bottom_rect`.
pub fn get_bottom_gap_between_rects(page_rect_bottom: i32, bottom_rect: &Rect) -> Rect {
    if page_rect_bottom >= bottom_rect.bottom() {
        return Rect::default();
    }
    Rect::from_xywh(
        bottom_rect.x(),
        page_rect_bottom,
        bottom_rect.width(),
        bottom_rect.bottom().saturating_sub(page_rect_bottom),
    )
}

/// The index of the page in `visible_pages` that has the largest share of its
/// area inside `visible_screen`. A tie goes to the page that comes first.
/// Returns -1 if `visible_pages` is empty, and the first page if no page
/// intersects `visible_screen`.
pub fn get_most_visible_page(visible_pages: &[IndexedPage], visible_screen: &Rect) -> i32 {
    let Some(first) = visible_pages.first() else {
        return -1;
    };
    let mut most_visible_page_index = first.index;
    let mut most_visible_page_area: f32 = 0.0;
    for visible_page in visible_pages {
        let page_area = area_of(&visible_page.rect);
        // A page with no area is skipped.
        if page_area <= 0.0 {
            continue;
        }
        let screen_intersect = intersect_rects(visible_screen, &visible_page.rect);
        let intersect_area = area_of(&screen_intersect) / page_area;
        if intersect_area > most_visible_page_area {
            most_visible_page_index = visible_page.index;
            most_visible_page_area = intersect_area;
        }
    }
    most_visible_page_index
}

/// The area of the size of `rect`, as `gfx::SizeF(rect.size()).GetArea()`.
fn area_of(rect: &Rect) -> f32 {
    SizeF::new(rect.width() as f32, rect.height() as f32).get_area()
}

/// The insets of page `page_index` of `num_of_pages` in two-up view. The
/// pages on the right get the separator on their left, and the pages on the
/// left get it on their right, except the last page.
pub fn get_page_insets_for_two_up_view(
    page_index: usize,
    num_of_pages: usize,
    single_view_insets: &Insets,
    horizontal_separator: i32,
) -> Insets {
    debug_assert!(page_index < num_of_pages);
    // The last page on the left side keeps the insets of a single view, so
    // that the shadows on both sides are the same size.
    let mut two_up_insets = *single_view_insets;
    if page_index % 2 == 1 {
        two_up_insets.set_left(horizontal_separator);
    } else if page_index != num_of_pages.wrapping_sub(1) {
        two_up_insets.set_right(horizontal_separator);
    }
    two_up_insets
}

/// A rectangle of `rect_size` at the bottom of the document, centered
/// horizontally.
pub fn get_rect_for_single_view(rect_size: Size, document_size: Size) -> Rect {
    let mut page_rect = Rect::from_origin_size(Point::new(0, document_size.height()), rect_size);
    center_rect_horizontally(document_size.width(), &mut page_rect);
    page_rect
}

/// Converts `rect`, in document coordinates, to screen coordinates, given the
/// scroll `position` and the `zoom` factor (1 is 100%). An empty `rect` gives
/// an empty result. `zoom` must be greater than zero.
pub fn get_screen_rect(rect: &Rect, position: Point, zoom: f64) -> Rect {
    debug_assert!(zoom > 0.0);
    let x = (f64::from(rect.x()) * zoom - f64::from(position.x())) as i32;
    let y = (f64::from(rect.y()) * zoom - f64::from(position.y())) as i32;
    let right = (f64::from(rect.right()) * zoom - f64::from(position.x())).ceil() as i32;
    let bottom = (f64::from(rect.bottom()) * zoom - f64::from(position.y())).ceil() as i32;
    Rect::from_xywh(x, y, right.saturating_sub(x), bottom.saturating_sub(y))
}

/// The page and the border around it: the insets, and the separator below.
/// This includes the sides when the page is narrower than the document.
pub fn get_surrounding_rect(
    page_y: i32,
    page_height: i32,
    insets: &Insets,
    doc_width: i32,
    bottom_separator: i32,
) -> Rect {
    Rect::from_xywh(
        0,
        page_y.saturating_sub(insets.top()),
        doc_width,
        page_height
            .saturating_add(insets.top())
            .saturating_add(insets.bottom())
            .saturating_add(bottom_separator),
    )
}

/// The gap on the left of `page_rect` that the insets create: from the left
/// edge of the document to the left edge of `page_rect` inset by `insets`.
/// The x coordinate of `page_rect` must be at least `insets.left()`.
pub fn get_left_fill_rect(page_rect: &Rect, insets: &Insets, bottom_separator: i32) -> Rect {
    debug_assert!(page_rect.x() >= insets.left());
    Rect::from_xywh(
        0,
        page_rect.y().saturating_sub(insets.top()),
        page_rect.x().saturating_sub(insets.left()),
        page_rect
            .height()
            .saturating_add(insets.top())
            .saturating_add(insets.bottom())
            .saturating_add(bottom_separator),
    )
}

/// The gap on the right of `page_rect` that the insets create, up to
/// `doc_width`. `doc_width` must be at least the right edge of `page_rect`
/// plus `insets.right()`.
pub fn get_right_fill_rect(
    page_rect: &Rect,
    insets: &Insets,
    doc_width: i32,
    bottom_separator: i32,
) -> Rect {
    let right_gap_x = page_rect.right().saturating_add(insets.right());
    debug_assert!(doc_width >= right_gap_x);
    Rect::from_xywh(
        right_gap_x,
        page_rect.y().saturating_sub(insets.top()),
        doc_width.saturating_sub(right_gap_x),
        page_rect
            .height()
            .saturating_add(insets.top())
            .saturating_add(insets.bottom())
            .saturating_add(bottom_separator),
    )
}

/// The gap below `page_rect` that the insets create.
pub fn get_bottom_fill_rect(page_rect: &Rect, insets: &Insets, bottom_separator: i32) -> Rect {
    Rect::from_xywh(
        page_rect.x().saturating_sub(insets.left()),
        page_rect.bottom().saturating_add(insets.bottom()),
        page_rect
            .width()
            .saturating_add(insets.left())
            .saturating_add(insets.right()),
        bottom_separator,
    )
}

/// A rectangle of `rect_size` whose top right corner is at `position`. The
/// width of `rect_size` must be at most the x value of `position`.
pub fn get_left_rect_for_two_up_view(rect_size: Size, position: Point) -> Rect {
    debug_assert!(rect_size.width() <= position.x());
    Rect::from_xywh(
        position.x().saturating_sub(rect_size.width()),
        position.y(),
        rect_size.width(),
        rect_size.height(),
    )
}

/// A rectangle of `rect_size` whose top left corner is at `position`.
pub fn get_right_rect_for_two_up_view(rect_size: Size, position: Point) -> Rect {
    Rect::from_origin_size(position, rect_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTTOM_SEPARATOR: i32 = 4;
    const HORIZONTAL_SEPARATOR: i32 = 1;

    fn left_insets() -> Insets {
        Insets::tlbr(3, 5, 7, 1)
    }

    fn right_insets() -> Insets {
        Insets::tlbr(3, 1, 7, 5)
    }

    fn single_view_insets() -> Insets {
        Insets::tlbr(3, 5, 7, 5)
    }

    #[test]
    fn adjust_bottom_gap_for_right_side_page() {
        let mut bottom_gap = Rect::from_xywh(0, 10, 500, 100);
        super::adjust_bottom_gap_for_right_side_page(250, &mut bottom_gap);
        assert_eq!(Rect::from_xywh(250, 10, 250, 100), bottom_gap);

        bottom_gap.set_rect(15, 20, 700, 100);
        super::adjust_bottom_gap_for_right_side_page(365, &mut bottom_gap);
        assert_eq!(Rect::from_xywh(365, 20, 350, 100), bottom_gap);

        bottom_gap.set_rect(100, 40, 951, 200);
        super::adjust_bottom_gap_for_right_side_page(450, &mut bottom_gap);
        assert_eq!(Rect::from_xywh(450, 40, 475, 200), bottom_gap);
    }

    #[test]
    fn center_rect_horizontally() {
        let mut page_rect = Rect::from_xywh(10, 20, 400, 300);
        super::center_rect_horizontally(600, &mut page_rect);
        assert_eq!(Rect::from_xywh(100, 20, 400, 300), page_rect);

        page_rect.set_rect(300, 450, 500, 700);
        super::center_rect_horizontally(800, &mut page_rect);
        assert_eq!(Rect::from_xywh(150, 450, 500, 700), page_rect);

        page_rect.set_rect(800, 100, 200, 250);
        super::center_rect_horizontally(350, &mut page_rect);
        assert_eq!(Rect::from_xywh(75, 100, 200, 250), page_rect);
    }

    #[test]
    fn expand_document_size() {
        let mut doc_size = Size::new(100, 400);

        // Test various expansion sizes.
        let mut rect_size = Size::new(100, 200);
        super::expand_document_size(rect_size, &mut doc_size);
        assert_eq!(Size::new(100, 600), doc_size);

        rect_size.set_size(200, 150);
        super::expand_document_size(rect_size, &mut doc_size);
        assert_eq!(Size::new(200, 750), doc_size);

        rect_size.set_size(100, 300);
        super::expand_document_size(rect_size, &mut doc_size);
        assert_eq!(Size::new(200, 1050), doc_size);

        rect_size.set_size(250, 400);
        super::expand_document_size(rect_size, &mut doc_size);
        assert_eq!(Size::new(250, 1450), doc_size);
    }

    #[test]
    fn get_bottom_gap_between_rects() {
        assert_eq!(
            Rect::from_xywh(95, 600, 350, 50),
            super::get_bottom_gap_between_rects(600, &Rect::from_xywh(95, 200, 350, 450))
        );
        assert_eq!(
            Rect::from_xywh(200, 500, 350, 10),
            super::get_bottom_gap_between_rects(500, &Rect::from_xywh(200, 0, 350, 510))
        );
        // Test rectangle with a negative bottom value.
        assert_eq!(
            Rect::from_xywh(150, -100, 400, 150),
            super::get_bottom_gap_between_rects(-100, &Rect::from_xywh(150, 0, 400, 50))
        );
        // Test case where `page_rect_bottom` >= `dirty_rect.bottom()`.
        assert_eq!(
            Rect::from_xywh(0, 0, 0, 0),
            super::get_bottom_gap_between_rects(1400, &Rect::from_xywh(0, 10, 300, 500))
        );
    }

    #[test]
    fn get_most_visible_page() {
        // Test a single-view layout.
        let mut visible_pages = vec![
            IndexedPage::new(0, Rect::from_xywh(0, 0, 50, 100)),
            IndexedPage::new(1, Rect::from_xywh(0, 100, 100, 100)),
            IndexedPage::new(2, Rect::from_xywh(0, 200, 100, 200)),
        ];
        let screen = |x, y, w, h| Rect::from_xywh(x, y, w, h);
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 0, 100, 100))
        );
        assert_eq!(
            1,
            super::get_most_visible_page(&visible_pages, &screen(0, 100, 100, 100))
        );
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 50, 100, 100))
        );
        assert_eq!(
            1,
            super::get_most_visible_page(&visible_pages, &screen(0, 51, 100, 100))
        );
        assert_eq!(
            2,
            super::get_most_visible_page(&visible_pages, &screen(0, 180, 100, 100))
        );
        assert_eq!(
            1,
            super::get_most_visible_page(&visible_pages, &screen(0, 160, 100, 100))
        );
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 77, 50, 50))
        );
        assert_eq!(
            1,
            super::get_most_visible_page(&visible_pages, &screen(0, 85, 50, 50))
        );
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 0, 400, 400))
        );

        // Test a two-up view layout.
        visible_pages = vec![
            IndexedPage::new(0, Rect::from_xywh(100, 0, 300, 400)),
            IndexedPage::new(1, Rect::from_xywh(400, 0, 400, 300)),
            IndexedPage::new(2, Rect::from_xywh(0, 400, 400, 250)),
            IndexedPage::new(3, Rect::from_xywh(400, 400, 200, 400)),
            IndexedPage::new(4, Rect::from_xywh(50, 800, 350, 200)),
        ];
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 0, 400, 500))
        );
        assert_eq!(
            2,
            super::get_most_visible_page(&visible_pages, &screen(0, 200, 400, 500))
        );
        assert_eq!(
            3,
            super::get_most_visible_page(&visible_pages, &screen(400, 200, 400, 500))
        );
        assert_eq!(
            3,
            super::get_most_visible_page(&visible_pages, &screen(200, 200, 400, 500))
        );
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(0, 0, 1600, 2000))
        );

        // Test case where no pages intersect with the viewport.
        assert_eq!(
            0,
            super::get_most_visible_page(&visible_pages, &screen(1000, 2000, 150, 200))
        );

        // Test empty vector.
        let empty_pages: Vec<IndexedPage> = Vec::new();
        assert_eq!(
            -1,
            super::get_most_visible_page(&empty_pages, &screen(100, 200, 300, 400))
        );
    }

    #[test]
    fn get_page_insets_for_two_up_view() {
        // Page is on the left side and isn't the last page in the document.
        assert_eq!(
            left_insets(),
            super::get_page_insets_for_two_up_view(
                0,
                10,
                &single_view_insets(),
                HORIZONTAL_SEPARATOR
            )
        );
        // Page is on the left side and is the last page in the document.
        assert_eq!(
            single_view_insets(),
            super::get_page_insets_for_two_up_view(
                10,
                11,
                &single_view_insets(),
                HORIZONTAL_SEPARATOR
            )
        );
        // Only one page in the document.
        assert_eq!(
            single_view_insets(),
            super::get_page_insets_for_two_up_view(
                0,
                1,
                &single_view_insets(),
                HORIZONTAL_SEPARATOR
            )
        );
        // Page is on the right side of the document.
        assert_eq!(
            right_insets(),
            super::get_page_insets_for_two_up_view(
                1,
                4,
                &single_view_insets(),
                HORIZONTAL_SEPARATOR
            )
        );
    }

    #[test]
    fn get_rect_for_single_view() {
        // Test portrait pages.
        assert_eq!(
            Rect::from_xywh(50, 500, 200, 400),
            super::get_rect_for_single_view(Size::new(200, 400), Size::new(300, 500))
        );
        assert_eq!(
            Rect::from_xywh(50, 600, 100, 340),
            super::get_rect_for_single_view(Size::new(100, 340), Size::new(200, 600))
        );
        // Test landscape pages.
        assert_eq!(
            Rect::from_xywh(0, 1000, 500, 450),
            super::get_rect_for_single_view(Size::new(500, 450), Size::new(500, 1000))
        );
        assert_eq!(
            Rect::from_xywh(25, 1500, 650, 200),
            super::get_rect_for_single_view(Size::new(650, 200), Size::new(700, 1500))
        );
    }

    #[test]
    fn get_screen_rect() {
        let rect = Rect::from_xywh(10, 20, 200, 300);
        let p = |x, y| Point::new(x, y);

        // Test various zooms with the position at the origin.
        assert_eq!(
            Rect::from_xywh(10, 20, 200, 300),
            super::get_screen_rect(&rect, p(0, 0), 1.0)
        );
        assert_eq!(
            Rect::from_xywh(15, 30, 300, 450),
            super::get_screen_rect(&rect, p(0, 0), 1.5)
        );
        assert_eq!(
            Rect::from_xywh(5, 10, 100, 150),
            super::get_screen_rect(&rect, p(0, 0), 0.5)
        );

        // Test various zooms with the position elsewhere.
        assert_eq!(
            Rect::from_xywh(-390, -10, 200, 300),
            super::get_screen_rect(&rect, p(400, 30), 1.0)
        );
        assert_eq!(
            Rect::from_xywh(-385, 0, 300, 450),
            super::get_screen_rect(&rect, p(400, 30), 1.5)
        );
        assert_eq!(
            Rect::from_xywh(-395, -20, 100, 150),
            super::get_screen_rect(&rect, p(400, 30), 0.5)
        );

        // Test various zooms with a negative position.
        assert_eq!(
            Rect::from_xywh(-90, 70, 200, 300),
            super::get_screen_rect(&rect, p(100, -50), 1.0)
        );
        assert_eq!(
            Rect::from_xywh(-85, 80, 300, 450),
            super::get_screen_rect(&rect, p(100, -50), 1.5)
        );
        assert_eq!(
            Rect::from_xywh(-95, 60, 100, 150),
            super::get_screen_rect(&rect, p(100, -50), 0.5)
        );

        // Test an empty rect always outputs an empty rect.
        let empty_rect = Rect::default();
        assert_eq!(
            Rect::from_xywh(-20, -500, 0, 0),
            super::get_screen_rect(&empty_rect, p(20, 500), 1.0)
        );
        assert_eq!(
            Rect::from_xywh(-20, -500, 0, 0),
            super::get_screen_rect(&empty_rect, p(20, 500), 1.5)
        );
        assert_eq!(
            Rect::from_xywh(-20, -500, 0, 0),
            super::get_screen_rect(&empty_rect, p(20, 500), 0.5)
        );
    }

    #[test]
    fn get_surrounding_rect() {
        let doc_width = 1000;
        // Test various position, sizes, and document width.
        assert_eq!(
            Rect::from_xywh(0, 97, 1000, 314),
            super::get_surrounding_rect(
                100,
                300,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
        assert_eq!(
            Rect::from_xywh(0, 37, 1000, 214),
            super::get_surrounding_rect(
                40,
                200,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
        assert_eq!(
            Rect::from_xywh(0, 197, 1000, 514),
            super::get_surrounding_rect(
                200,
                500,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
        assert_eq!(
            Rect::from_xywh(0, -103, 200, 314),
            super::get_surrounding_rect(-100, 300, &single_view_insets(), 200, BOTTOM_SEPARATOR)
        );
    }

    #[test]
    fn get_left_fill_rect() {
        // Testing various rectangles with different positions and sizes.
        let mut page_rect = Rect::from_xywh(10, 20, 400, 500);
        assert_eq!(
            Rect::from_xywh(0, 17, 5, 514),
            super::get_left_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        page_rect.set_rect(200, 300, 400, 350);
        assert_eq!(
            Rect::from_xywh(0, 297, 195, 364),
            super::get_left_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        page_rect.set_rect(800, 650, 20, 15);
        assert_eq!(
            Rect::from_xywh(0, 647, 795, 29),
            super::get_left_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        // Testing rectangle with a negative y-component.
        page_rect.set_rect(50, -200, 100, 300);
        assert_eq!(
            Rect::from_xywh(0, -203, 45, 314),
            super::get_left_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
    }

    #[test]
    fn get_right_fill_rect() {
        let doc_width = 1000;
        // Testing various rectangles with different positions, sizes, and
        // document widths.
        let mut page_rect = Rect::from_xywh(10, 20, 400, 500);
        assert_eq!(
            Rect::from_xywh(415, 17, 585, 514),
            super::get_right_fill_rect(
                &page_rect,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
        page_rect.set_rect(200, 300, 400, 350);
        assert_eq!(
            Rect::from_xywh(605, 297, 395, 364),
            super::get_right_fill_rect(
                &page_rect,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
        page_rect.set_rect(200, 300, 400, 350);
        assert_eq!(
            Rect::from_xywh(605, 297, 195, 364),
            super::get_right_fill_rect(&page_rect, &single_view_insets(), 800, BOTTOM_SEPARATOR)
        );
        // Testing rectangle with a negative y-component.
        page_rect.set_rect(50, -200, 100, 300);
        assert_eq!(
            Rect::from_xywh(155, -203, 845, 314),
            super::get_right_fill_rect(
                &page_rect,
                &single_view_insets(),
                doc_width,
                BOTTOM_SEPARATOR
            )
        );
    }

    #[test]
    fn get_bottom_fill_rect() {
        // Testing various rectangles with different positions and sizes.
        let mut page_rect = Rect::from_xywh(10, 20, 400, 500);
        assert_eq!(
            Rect::from_xywh(5, 527, 410, 4),
            super::get_bottom_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        page_rect.set_rect(200, 300, 400, 350);
        assert_eq!(
            Rect::from_xywh(195, 657, 410, 4),
            super::get_bottom_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        page_rect.set_rect(800, 650, 20, 15);
        assert_eq!(
            Rect::from_xywh(795, 672, 30, 4),
            super::get_bottom_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
        // Testing rectangle with a negative y-component.
        page_rect.set_rect(50, -200, 100, 300);
        assert_eq!(
            Rect::from_xywh(45, 107, 110, 4),
            super::get_bottom_fill_rect(&page_rect, &single_view_insets(), BOTTOM_SEPARATOR)
        );
    }

    #[test]
    fn get_left_rect_for_two_up_view() {
        assert_eq!(
            Rect::from_xywh(100, 100, 200, 400),
            super::get_left_rect_for_two_up_view(Size::new(200, 400), Point::new(300, 100))
        );
        assert_eq!(
            Rect::from_xywh(0, 0, 300, 400),
            super::get_left_rect_for_two_up_view(Size::new(300, 400), Point::new(300, 0))
        );
        // Test empty rect gets positioned.
        assert_eq!(
            Rect::from_xywh(100, 0, 0, 0),
            super::get_left_rect_for_two_up_view(Size::new(0, 0), Point::new(100, 0))
        );
    }

    #[test]
    fn get_right_rect_for_two_up_view() {
        assert_eq!(
            Rect::from_xywh(300, 100, 200, 400),
            super::get_right_rect_for_two_up_view(Size::new(200, 400), Point::new(300, 100))
        );
        assert_eq!(
            Rect::from_xywh(300, 0, 300, 400),
            super::get_right_rect_for_two_up_view(Size::new(300, 400), Point::new(300, 0))
        );
        // Test empty rect gets positioned.
        assert_eq!(
            Rect::from_xywh(100, 0, 0, 0),
            super::get_right_rect_for_two_up_view(Size::new(0, 0), Point::new(100, 0))
        );
    }

    #[test]
    fn get_most_visible_page_is_first_on_tie() {
        // Two pages with the same visible share: the first one wins.
        let pages = [
            IndexedPage::new(7, Rect::from_xywh(0, 0, 100, 100)),
            IndexedPage::new(8, Rect::from_xywh(0, 100, 100, 100)),
        ];
        assert_eq!(
            7,
            super::get_most_visible_page(&pages, &Rect::from_xywh(0, 50, 100, 100))
        );
    }

    #[test]
    fn horizontal_separator_is_used_in_two_up_view_insets() {
        // The two-up insets change one side only, by the separator width.
        let insets = super::get_page_insets_for_two_up_view(1, 2, &single_view_insets(), 9);
        assert_eq!(9, insets.left());
        assert_eq!(5, insets.right());
    }
}
