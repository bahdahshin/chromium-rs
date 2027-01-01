// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `pdf/document_layout.{h,cc}`: the layout of pages within a PDF
//! document. Pages are placed as rectangles, possibly rotated, in a sequence
//! that does not overlap, either one page per row or two pages per row.
//!
//! All layout units are pixels.

use chromium_base::value::{Dict, Value};
use chromium_mojom::mojo::public::mojom::base::text_direction::TextDirection;
use ui_gfx_s1::geometry::{Insets, Point, Size};
use ui_gfx_s2::geometry::Rect;
use ui_webui_s1::page_orientation::{
    page_orientation_from_clockwise_rotation_steps, rotate_clockwise, rotate_counterclockwise,
    PageOrientation,
};
use ui_webui_s1::DeserializationError;

use crate::draw_utils::coordinates::{
    expand_document_size, get_left_rect_for_two_up_view, get_page_insets_for_two_up_view,
    get_rect_for_single_view, get_right_rect_for_two_up_view,
};

const DIRECTION: &str = "direction";
const DEFAULT_PAGE_ORIENTATION: &str = "defaultPageOrientation";
const TWO_UP_VIEW_ENABLED: &str = "twoUpViewEnabled";

/// The space below each page, in pixels.
pub const BOTTOM_SEPARATOR: i32 = 4;

/// The space between the two pages of a row, in pixels.
pub const HORIZONTAL_SEPARATOR: i32 = 1;

/// The insets of a page in single view.
pub fn single_view_insets() -> Insets {
    Insets::tlbr(
        /*top=*/ 3, /*left=*/ 5, /*bottom=*/ 7, /*right=*/ 5,
    )
}

/// How the pages are placed in a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageSpread {
    /// One page per spread.
    #[default]
    OneUp = 0,
    /// Two pages per spread, with odd pages first.
    TwoUpOdd = 1,
}

/// Options that control the layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    direction: TextDirection,
    default_page_orientation: PageOrientation,
    page_spread: PageSpread,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            direction: TextDirection::UNKNOWN_DIRECTION,
            default_page_orientation: PageOrientation::Original,
            page_spread: PageSpread::OneUp,
        }
    }
}

impl Options {
    /// Serializes the options to a dictionary.
    pub fn to_value(&self) -> Dict {
        let mut dictionary = Dict::new();
        dictionary.insert(DIRECTION.to_string(), Value::Int(self.direction as i32));
        dictionary.insert(
            DEFAULT_PAGE_ORIENTATION.to_string(),
            Value::Int(self.default_page_orientation as i32),
        );
        dictionary.insert(
            TWO_UP_VIEW_ENABLED.to_string(),
            Value::Bool(self.page_spread == PageSpread::TwoUpOdd),
        );
        dictionary
    }

    /// Reads the options from a dictionary. Returns an error, and changes
    /// nothing, if a field is missing, has the wrong type, or is out of range.
    pub fn from_value(&mut self, value: &Dict) -> Result<(), DeserializationError> {
        let direction = value
            .get(DIRECTION)
            .and_then(Value::as_int)
            .and_then(TextDirection::from_i32)
            .ok_or(DeserializationError)?;
        let default_page_orientation = value
            .get(DEFAULT_PAGE_ORIENTATION)
            .and_then(Value::as_int)
            .filter(|steps| {
                (PageOrientation::Original as i32..=PageOrientation::LAST as i32).contains(steps)
            })
            .map(page_orientation_from_clockwise_rotation_steps)
            .ok_or(DeserializationError)?;
        let two_up = value
            .get(TWO_UP_VIEW_ENABLED)
            .and_then(Value::as_bool)
            .ok_or(DeserializationError)?;
        self.direction = direction;
        self.default_page_orientation = default_page_orientation;
        self.page_spread = if two_up {
            PageSpread::TwoUpOdd
        } else {
            PageSpread::OneUp
        };
        Ok(())
    }

    /// The direction of the user's UI. This is not the direction of each page.
    pub fn direction(&self) -> TextDirection {
        self.direction
    }

    /// Sets the direction of the user's UI.
    pub fn set_direction(&mut self, direction: TextDirection) {
        self.direction = direction;
    }

    /// The orientation that pages get by default.
    pub fn default_page_orientation(&self) -> PageOrientation {
        self.default_page_orientation
    }

    /// Rotates the default page orientation 90 degrees clockwise.
    pub fn rotate_pages_clockwise(&mut self) {
        self.default_page_orientation = rotate_clockwise(self.default_page_orientation);
    }

    /// Rotates the default page orientation 90 degrees counterclockwise.
    pub fn rotate_pages_counterclockwise(&mut self) {
        self.default_page_orientation = rotate_counterclockwise(self.default_page_orientation);
    }

    /// How the pages are placed in a row.
    pub fn page_spread(&self) -> PageSpread {
        self.page_spread
    }

    /// Changes between one-up and two-up view.
    pub fn set_page_spread(&mut self, spread: PageSpread) {
        self.page_spread = spread;
    }
}

/// The layout of one page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PageLayout {
    /// The bounding rectangle of the page with its decorations.
    outer_rect: Rect,
    /// The bounding rectangle of the page without decorations.
    inner_rect: Rect,
}

/// Returns the width of the widest page, or zero if there are no pages.
fn get_widest_page_width(page_sizes: &[Size]) -> i32 {
    page_sizes
        .iter()
        .fold(0, |widest, page_size| widest.max(page_size.width()))
}

/// Copies `source_rect` to `destination_rect`, and sets `dirty` if the
/// destination changes.
fn copy_rect_if_modified(source_rect: Rect, destination_rect: &mut Rect, dirty: &mut bool) {
    if *destination_rect != source_rect {
        *destination_rect = source_rect;
        *dirty = true;
    }
}

/// The layout of the pages of a document.
///
/// The layout is dirty when it has changed since the last call to
/// [`DocumentLayout::clear_dirty`]. A new layout is not dirty.
#[derive(Debug, Default)]
pub struct DocumentLayout {
    options: Options,
    // Set when the layout has changed in a way that can be seen from outside,
    // usually by `compute_layout` with different inputs. Such changes come
    // from changes of page sizes, of the number of pages, or of orientations.
    dirty: bool,
    // The total size of the layout.
    size: Size,
    page_layouts: Vec<PageLayout>,
}

impl DocumentLayout {
    /// An empty layout with default options.
    pub fn new() -> Self {
        Self::default()
    }

    /// The layout options.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Sets the layout options. The layout is marked dirty if they change,
    /// but it is not recomputed until the next [`DocumentLayout::compute_layout`].
    pub fn set_options(&mut self, options: Options) {
        if self.options != options {
            self.dirty = true;
        }
        self.options = options;
    }

    /// True if the layout has changed since the last `clear_dirty`.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Clears the dirty state. Call this after the layout changes have been
    /// applied.
    pub fn clear_dirty(&mut self) {
        self.dirty = false;
    }

    /// The total size of the layout.
    pub fn size(&self) -> Size {
        self.size
    }

    /// The number of pages in the layout.
    pub fn page_count(&self) -> usize {
        self.page_layouts.len()
    }

    /// The layout rectangle of a page, including decorations. `None` if
    /// `page_index` is not a page. Only valid after [`DocumentLayout::compute_layout`].
    pub fn page_rect(&self, page_index: usize) -> Option<Rect> {
        self.page_layouts
            .get(page_index)
            .map(|page_layout| page_layout.outer_rect)
    }

    /// The layout rectangle of a page's bounds, which excludes decorations such
    /// as shadows. `None` if `page_index` is not a page. Only valid after
    /// [`DocumentLayout::compute_layout`].
    pub fn page_bounds_rect(&self, page_index: usize) -> Option<Rect> {
        self.page_layouts
            .get(page_index)
            .map(|page_layout| page_layout.inner_rect)
    }

    /// Computes the layout of pages of the given sizes with `options`.
    pub fn compute_layout(&mut self, page_sizes: &[Size]) {
        match self.options.page_spread {
            PageSpread::OneUp => self.compute_one_up_layout(page_sizes),
            PageSpread::TwoUpOdd => self.compute_two_up_odd_layout(page_sizes),
        }
    }

    fn compute_one_up_layout(&mut self, page_sizes: &[Size]) {
        let mut document_size = Size::new(get_widest_page_width(page_sizes), 0);
        if self.page_layouts.len() != page_sizes.len() {
            self.page_layouts
                .resize(page_sizes.len(), PageLayout::default());
            self.dirty = true;
        }
        for (i, (page_size, page_layout)) in page_sizes
            .iter()
            .zip(self.page_layouts.iter_mut())
            .enumerate()
        {
            if i != 0 {
                // Add space for the bottom separator.
                document_size.enlarge(0, BOTTOM_SEPARATOR);
            }
            let mut page_rect = get_rect_for_single_view(*page_size, document_size);
            copy_rect_if_modified(page_rect, &mut page_layout.outer_rect, &mut self.dirty);
            page_rect.inset(single_view_insets());
            copy_rect_if_modified(page_rect, &mut page_layout.inner_rect, &mut self.dirty);
            expand_document_size(*page_size, &mut document_size);
        }
        if self.size != document_size {
            self.size = document_size;
            self.dirty = true;
        }
    }

    fn compute_two_up_odd_layout(&mut self, page_sizes: &[Size]) {
        let mut document_size = Size::new(get_widest_page_width(page_sizes), 0);
        if self.page_layouts.len() != page_sizes.len() {
            self.page_layouts
                .resize(page_sizes.len(), PageLayout::default());
            self.dirty = true;
        }
        for (i, (page_size, page_layout)) in page_sizes
            .iter()
            .zip(self.page_layouts.iter_mut())
            .enumerate()
        {
            let page_insets = get_page_insets_for_two_up_view(
                i,
                page_sizes.len(),
                &single_view_insets(),
                HORIZONTAL_SEPARATOR,
            );
            let position = Point::new(document_size.width(), document_size.height());
            let mut page_rect = if i % 2 == 0 {
                get_left_rect_for_two_up_view(*page_size, position)
            } else {
                let rect = get_right_rect_for_two_up_view(*page_size, position);
                // The previous page is on the left, and it is always present
                // when this page is on the right.
                let previous_height = i
                    .checked_sub(1)
                    .and_then(|previous| page_sizes.get(previous))
                    .map_or(0, |previous| previous.height());
                document_size.enlarge(0, page_size.height().max(previous_height));
                rect
            };
            copy_rect_if_modified(page_rect, &mut page_layout.outer_rect, &mut self.dirty);
            page_rect.inset(page_insets);
            copy_rect_if_modified(page_rect, &mut page_layout.inner_rect, &mut self.dirty);
        }
        if page_sizes.len() % 2 == 1 {
            if let Some(last) = page_sizes.last() {
                document_size.enlarge(0, last.height());
            }
        }
        document_size.set_width(document_size.width().saturating_mul(2));
        if self.size != document_size {
            self.size = document_size;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_page_spread_of(layout: &mut DocumentLayout, page_spread: PageSpread) {
        let mut options = Options::default();
        options.set_page_spread(page_spread);
        layout.set_options(options);
    }

    fn rect(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect::from_xywh(x, y, w, h)
    }

    fn parse_dict(json: &str) -> Dict {
        Value::from_json(json)
            .and_then(|value| value.as_dict().cloned())
            .expect("test JSON is a dictionary")
    }

    #[test]
    fn options_default_constructor() {
        let options = Options::default();
        assert_eq!(options.direction(), TextDirection::UNKNOWN_DIRECTION);
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Original
        );
        assert_eq!(options.page_spread(), PageSpread::OneUp);
    }

    #[test]
    fn options_copy() {
        let mut options = Options::default();
        options.set_direction(TextDirection::RIGHT_TO_LEFT);
        options.rotate_pages_clockwise();
        options.set_page_spread(PageSpread::TwoUpOdd);
        let copy = options;
        assert_eq!(copy.direction(), TextDirection::RIGHT_TO_LEFT);
        assert_eq!(
            copy.default_page_orientation(),
            PageOrientation::Clockwise90
        );
        assert_eq!(copy.page_spread(), PageSpread::TwoUpOdd);
        options.set_direction(TextDirection::LEFT_TO_RIGHT);
        options.rotate_pages_clockwise();
        options.set_page_spread(PageSpread::OneUp);
        assert_eq!(copy.direction(), TextDirection::RIGHT_TO_LEFT);
        assert_eq!(
            copy.default_page_orientation(),
            PageOrientation::Clockwise90
        );
        assert_eq!(copy.page_spread(), PageSpread::TwoUpOdd);
    }

    #[test]
    fn options_equals() {
        let mut options = Options::default();
        assert!(options == options);
        let mut copy = Options::default();
        assert!(copy == options);
        options.set_direction(TextDirection::RIGHT_TO_LEFT);
        assert!(copy != options);
        copy.set_direction(TextDirection::RIGHT_TO_LEFT);
        assert!(copy == options);
        options.rotate_pages_clockwise();
        assert!(copy != options);
        copy.rotate_pages_clockwise();
        assert!(copy == options);
        options.rotate_pages_counterclockwise();
        assert!(copy != options);
        copy.rotate_pages_counterclockwise();
        assert!(copy == options);
        options.set_page_spread(PageSpread::TwoUpOdd);
        assert!(copy != options);
        copy.set_page_spread(PageSpread::TwoUpOdd);
        assert!(copy == options);
    }

    #[test]
    fn options_to_value_default() {
        let options = Options::default();
        assert_eq!(
            options.to_value(),
            parse_dict(
                r#"{
                "direction": 0,
                "defaultPageOrientation": 0,
                "twoUpViewEnabled": false
            }"#
            )
        );
    }

    #[test]
    fn options_to_value_modified() {
        let mut options = Options::default();
        options.set_direction(TextDirection::LEFT_TO_RIGHT);
        options.rotate_pages_clockwise();
        options.set_page_spread(PageSpread::TwoUpOdd);
        assert_eq!(
            options.to_value(),
            parse_dict(
                r#"{
                "direction": 2,
                "defaultPageOrientation": 1,
                "twoUpViewEnabled": true
            }"#
            )
        );
    }

    #[test]
    fn options_from_value_default() {
        let mut options = Options::default();
        options.set_direction(TextDirection::LEFT_TO_RIGHT);
        let value = parse_dict(
            r#"{
            "direction": 0,
            "defaultPageOrientation": 0,
            "twoUpViewEnabled": false
        }"#,
        );
        assert!(options.from_value(&value).is_ok());
        assert_eq!(options, Options::default());
    }

    #[test]
    fn options_from_value_modified() {
        let mut options = Options::default();
        let value = parse_dict(
            r#"{
            "direction": 2,
            "defaultPageOrientation": 1,
            "twoUpViewEnabled": true
        }"#,
        );
        assert!(options.from_value(&value).is_ok());
        assert_eq!(options.direction(), TextDirection::LEFT_TO_RIGHT);
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise90
        );
        assert_eq!(options.page_spread(), PageSpread::TwoUpOdd);
    }

    #[test]
    fn options_from_value_rejects_bad_fields_and_changes_nothing() {
        let mut options = Options::default();
        options.set_direction(TextDirection::RIGHT_TO_LEFT);
        // A missing field.
        assert!(options
            .from_value(&parse_dict(
                r#"{"direction": 2, "defaultPageOrientation": 1}"#
            ))
            .is_err());
        // An orientation that is out of range.
        assert!(options
            .from_value(&parse_dict(
                r#"{"direction": 2, "defaultPageOrientation": 4, "twoUpViewEnabled": true}"#
            ))
            .is_err());
        // A direction that is out of range.
        assert!(options
            .from_value(&parse_dict(
                r#"{"direction": 7, "defaultPageOrientation": 0, "twoUpViewEnabled": false}"#
            ))
            .is_err());
        assert_eq!(options.direction(), TextDirection::RIGHT_TO_LEFT);
        assert_eq!(options.page_spread(), PageSpread::OneUp);
    }

    #[test]
    fn options_rotate_pages_clockwise() {
        let mut options = Options::default();
        options.rotate_pages_clockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise90
        );
        options.rotate_pages_clockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise180
        );
        options.rotate_pages_clockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise270
        );
        options.rotate_pages_clockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Original
        );
    }

    #[test]
    fn options_rotate_pages_counterclockwise() {
        let mut options = Options::default();
        options.rotate_pages_counterclockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise270
        );
        options.rotate_pages_counterclockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise180
        );
        options.rotate_pages_counterclockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Clockwise90
        );
        options.rotate_pages_counterclockwise();
        assert_eq!(
            options.default_page_orientation(),
            PageOrientation::Original
        );
    }

    #[test]
    fn layout_default_constructor() {
        let layout = DocumentLayout::new();
        assert_eq!(
            layout.options().default_page_orientation(),
            PageOrientation::Original
        );
        assert_eq!(layout.options().page_spread(), PageSpread::OneUp);
        assert!(!layout.dirty());
        assert_eq!(layout.size(), Size::new(0, 0));
        assert_eq!(layout.page_count(), 0);
    }

    #[test]
    fn layout_set_options_does_not_recompute_layout() {
        let mut layout = DocumentLayout::new();
        layout.compute_layout(&[Size::new(100, 200)]);
        assert_eq!(layout.size(), Size::new(100, 200));
        let mut options = Options::default();
        options.rotate_pages_clockwise();
        layout.set_options(options);
        assert_eq!(
            layout.options().default_page_orientation(),
            PageOrientation::Clockwise90
        );
        assert_eq!(layout.size(), Size::new(100, 200));
    }

    #[test]
    fn layout_dirty_set_on_options_change() {
        let mut layout = DocumentLayout::new();
        let mut options = Options::default();
        layout.set_options(options);
        assert!(!layout.dirty());
        options.rotate_pages_clockwise();
        layout.set_options(options);
        assert!(layout.dirty());
        layout.clear_dirty();
        options.set_page_spread(PageSpread::TwoUpOdd);
        layout.set_options(options);
        assert!(layout.dirty());
    }

    #[test]
    fn layout_dirty_not_set_on_same_options() {
        let mut layout = DocumentLayout::new();
        let mut options = Options::default();
        options.set_page_spread(PageSpread::TwoUpOdd);
        layout.set_options(options);
        assert!(layout.dirty());
        layout.clear_dirty();
        options.set_page_spread(PageSpread::TwoUpOdd);
        layout.set_options(options);
        assert!(!layout.dirty());
    }

    #[test]
    fn layout_compute_layout_one_up() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::OneUp);
        let page_sizes = [
            Size::new(300, 400),
            Size::new(400, 500),
            Size::new(300, 400),
            Size::new(200, 300),
        ];
        layout.compute_layout(&page_sizes);
        assert_eq!(4, layout.page_count());
        assert_eq!(Some(rect(50, 0, 300, 400)), layout.page_rect(0));
        assert_eq!(Some(rect(0, 404, 400, 500)), layout.page_rect(1));
        assert_eq!(Some(rect(50, 908, 300, 400)), layout.page_rect(2));
        assert_eq!(Some(rect(100, 1312, 200, 300)), layout.page_rect(3));
        assert_eq!(Some(rect(55, 3, 290, 390)), layout.page_bounds_rect(0));
        assert_eq!(Some(rect(5, 407, 390, 490)), layout.page_bounds_rect(1));
        assert_eq!(Some(rect(55, 911, 290, 390)), layout.page_bounds_rect(2));
        assert_eq!(Some(rect(105, 1315, 190, 290)), layout.page_bounds_rect(3));
        assert_eq!(Size::new(400, 1612), layout.size());

        let page_sizes = [
            Size::new(240, 300),
            Size::new(320, 400),
            Size::new(250, 360),
            Size::new(300, 600),
            Size::new(270, 555),
        ];
        layout.compute_layout(&page_sizes);
        assert_eq!(5, layout.page_count());
        assert_eq!(Some(rect(40, 0, 240, 300)), layout.page_rect(0));
        assert_eq!(Some(rect(0, 304, 320, 400)), layout.page_rect(1));
        assert_eq!(Some(rect(35, 708, 250, 360)), layout.page_rect(2));
        assert_eq!(Some(rect(10, 1072, 300, 600)), layout.page_rect(3));
        assert_eq!(Some(rect(25, 1676, 270, 555)), layout.page_rect(4));
        assert_eq!(Some(rect(45, 3, 230, 290)), layout.page_bounds_rect(0));
        assert_eq!(Some(rect(5, 307, 310, 390)), layout.page_bounds_rect(1));
        assert_eq!(Some(rect(40, 711, 240, 350)), layout.page_bounds_rect(2));
        assert_eq!(Some(rect(15, 1075, 290, 590)), layout.page_bounds_rect(3));
        assert_eq!(Some(rect(30, 1679, 260, 545)), layout.page_bounds_rect(4));
        assert_eq!(Size::new(320, 2231), layout.size());
    }

    #[test]
    fn layout_page_index_out_of_range_is_none() {
        let mut layout = DocumentLayout::new();
        layout.compute_layout(&[Size::new(10, 10)]);
        assert_eq!(None, layout.page_rect(1));
        assert_eq!(None, layout.page_bounds_rect(1));
    }

    #[test]
    fn layout_compute_layout_one_up_with_no_pages() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::OneUp);
        layout.compute_layout(&[]);
        assert_eq!(0, layout.page_count());
    }

    #[test]
    fn layout_dirty_set_on_layout_input_change_one_up() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::OneUp);
        layout.compute_layout(&[Size::new(100, 200)]);
        assert!(layout.dirty());
        layout.clear_dirty();
        assert!(!layout.dirty());
        layout.compute_layout(&[Size::new(100, 200)]);
        assert!(!layout.dirty());
        layout.compute_layout(&[Size::new(200, 100)]);
        assert!(layout.dirty());
        layout.clear_dirty();
        layout.compute_layout(&[Size::new(200, 100), Size::new(300, 300)]);
        assert!(layout.dirty());
        layout.clear_dirty();
        layout.compute_layout(&[Size::new(200, 100)]);
        assert!(layout.dirty());
    }

    #[test]
    fn layout_compute_layout_two_up_odd() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::TwoUpOdd);

        // Test case where the widest page is on the right.
        let page_sizes = [
            Size::new(826, 1066),
            Size::new(1066, 826),
            Size::new(826, 1066),
            Size::new(826, 900),
        ];
        layout.compute_layout(&page_sizes);
        assert_eq!(4, layout.page_count());
        assert_eq!(Some(rect(240, 0, 826, 1066)), layout.page_rect(0));
        assert_eq!(Some(rect(1066, 0, 1066, 826)), layout.page_rect(1));
        assert_eq!(Some(rect(240, 1066, 826, 1066)), layout.page_rect(2));
        assert_eq!(Some(rect(1066, 1066, 826, 900)), layout.page_rect(3));
        assert_eq!(Some(rect(245, 3, 820, 1056)), layout.page_bounds_rect(0));
        assert_eq!(Some(rect(1067, 3, 1060, 816)), layout.page_bounds_rect(1));
        assert_eq!(Some(rect(245, 1069, 820, 1056)), layout.page_bounds_rect(2));
        assert_eq!(Some(rect(1067, 1069, 820, 890)), layout.page_bounds_rect(3));
        assert_eq!(Size::new(2132, 2132), layout.size());

        // Test case where the widest page is on the left.
        let page_sizes = [
            Size::new(1066, 826),
            Size::new(820, 1056),
            Size::new(820, 890),
            Size::new(826, 1066),
        ];
        layout.compute_layout(&page_sizes);
        assert_eq!(4, layout.page_count());
        assert_eq!(Some(rect(0, 0, 1066, 826)), layout.page_rect(0));
        assert_eq!(Some(rect(1066, 0, 820, 1056)), layout.page_rect(1));
        assert_eq!(Some(rect(246, 1056, 820, 890)), layout.page_rect(2));
        assert_eq!(Some(rect(1066, 1056, 826, 1066)), layout.page_rect(3));
        assert_eq!(Some(rect(5, 3, 1060, 816)), layout.page_bounds_rect(0));
        assert_eq!(Some(rect(1067, 3, 814, 1046)), layout.page_bounds_rect(1));
        assert_eq!(Some(rect(251, 1059, 814, 880)), layout.page_bounds_rect(2));
        assert_eq!(
            Some(rect(1067, 1059, 820, 1056)),
            layout.page_bounds_rect(3)
        );
        assert_eq!(Size::new(2132, 2122), layout.size());

        // Test case where there's an odd number of pages.
        let page_sizes = [
            Size::new(200, 300),
            Size::new(400, 200),
            Size::new(300, 600),
            Size::new(250, 500),
            Size::new(300, 400),
        ];
        layout.compute_layout(&page_sizes);
        assert_eq!(5, layout.page_count());
        assert_eq!(Some(rect(200, 0, 200, 300)), layout.page_rect(0));
        assert_eq!(Some(rect(400, 0, 400, 200)), layout.page_rect(1));
        assert_eq!(Some(rect(100, 300, 300, 600)), layout.page_rect(2));
        assert_eq!(Some(rect(400, 300, 250, 500)), layout.page_rect(3));
        assert_eq!(Some(rect(100, 900, 300, 400)), layout.page_rect(4));
        assert_eq!(Some(rect(205, 3, 194, 290)), layout.page_bounds_rect(0));
        assert_eq!(Some(rect(401, 3, 394, 190)), layout.page_bounds_rect(1));
        assert_eq!(Some(rect(105, 303, 294, 590)), layout.page_bounds_rect(2));
        assert_eq!(Some(rect(401, 303, 244, 490)), layout.page_bounds_rect(3));
        assert_eq!(Some(rect(105, 903, 290, 390)), layout.page_bounds_rect(4));
        assert_eq!(Size::new(800, 1300), layout.size());
    }

    #[test]
    fn layout_compute_layout_two_up_odd_with_no_pages() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::TwoUpOdd);
        layout.compute_layout(&[]);
        assert_eq!(0, layout.page_count());
    }

    #[test]
    fn layout_dirty_set_on_layout_input_change_two_up_odd() {
        let mut layout = DocumentLayout::new();
        set_page_spread_of(&mut layout, PageSpread::TwoUpOdd);
        layout.compute_layout(&[Size::new(100, 200), Size::new(200, 100)]);
        assert!(layout.dirty());
        layout.clear_dirty();
        assert!(!layout.dirty());
        layout.compute_layout(&[Size::new(100, 200), Size::new(200, 100)]);
        assert!(!layout.dirty());
        layout.compute_layout(&[Size::new(200, 100), Size::new(100, 200)]);
        assert!(layout.dirty());
        layout.clear_dirty();
        layout.compute_layout(&[
            Size::new(200, 100),
            Size::new(100, 200),
            Size::new(300, 300),
        ]);
        assert!(layout.dirty());
        layout.clear_dirty();
        layout.compute_layout(&[Size::new(200, 100), Size::new(100, 200)]);
        assert!(layout.dirty());
    }

    #[test]
    fn single_view_insets_are_the_page_insets() {
        assert_eq!(Insets::tlbr(3, 5, 7, 5), single_view_insets());
    }
}
