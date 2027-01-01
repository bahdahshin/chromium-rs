// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/resize_utils.h` and `.cc`: sizing a rectangle that is being
//! resized by one of its edges, so that it keeps an aspect ratio.

use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// `gfx::ResizeEdge`: the edge or corner that the user drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeEdge {
    Bottom,
    BottomLeft,
    BottomRight,
    Left,
    Right,
    Top,
    TopLeft,
    TopRight,
}

fn is_resizing_horizontally(resize_edge: ResizeEdge) -> bool {
    matches!(
        resize_edge,
        ResizeEdge::Left | ResizeEdge::Right | ResizeEdge::TopLeft | ResizeEdge::BottomLeft
    )
}

/// `base::ClampRound<int>` for `float`: rounds half away from zero, and
/// saturates at the limits of `int`. NaN gives zero.
fn clamp_round(value: f32) -> i32 {
    // `as` saturates, and gives zero for NaN, as `saturated_cast` does.
    value.round() as i32
}

/// `std::clamp(value, low, high)`. It gives `low` when `high < low`, where the
/// standard library would fail.
fn clamp_value(value: i32, low: i32, high: i32) -> i32 {
    if value < low {
        low
    } else if high < value {
        high
    } else {
        value
    }
}

/// `SizeRectToAspectRatio`: resizes `rect` so that its aspect ratio is
/// `aspect_ratio`, moving the edge that `resize_edge` names.
pub fn size_rect_to_aspect_ratio(
    resize_edge: ResizeEdge,
    aspect_ratio: f32,
    min_window_size: Size,
    max_window_size: Option<Size>,
    rect: &mut Rect,
) {
    size_rect_to_aspect_ratio_with_excluded_margin(
        resize_edge,
        aspect_ratio,
        min_window_size,
        max_window_size,
        Size::new(0, 0),
        rect,
    );
}

/// `SizeRectToAspectRatioWithExcludedMargin`: as [`size_rect_to_aspect_ratio`],
/// but the aspect ratio is kept for the size without `excluded_margin`.
pub fn size_rect_to_aspect_ratio_with_excluded_margin(
    resize_edge: ResizeEdge,
    aspect_ratio: f32,
    original_min_window_size: Size,
    max_window_size: Option<Size>,
    excluded_margin: Size,
    rect: &mut Rect,
) {
    debug_assert!(aspect_ratio > 0.0);
    if let Some(max) = max_window_size {
        debug_assert!(max.width() >= original_min_window_size.width());
        debug_assert!(max.height() >= original_min_window_size.height());
        debug_assert!(max.width() >= excluded_margin.width());
        debug_assert!(max.height() >= excluded_margin.height());
        debug_assert!(Rect::from_origin_size(*rect.origin(), max).contains_rect(rect));
    }
    debug_assert!(rect.contains_rect(&Rect::from_origin_size(
        *rect.origin(),
        original_min_window_size
    )));

    // Compute the aspect ratio with the excluded margin removed from both the
    // rectangle and the maximum size. The edge that is asked for does not
    // matter here: the resulting rectangle is positioned later.
    let mut new_size = Size::new(
        rect.width() - excluded_margin.width(),
        rect.height() - excluded_margin.height(),
    );
    let max_window_size = max_window_size.map(|max| {
        Size::new(
            max.width() - excluded_margin.width(),
            max.height() - excluded_margin.height(),
        )
    });

    // The margin is removed from the minimum size too, since it is added back at
    // the end.
    let min_window_size = original_min_window_size - excluded_margin;

    if is_resizing_horizontally(resize_edge) {
        new_size.set_height(clamp_round(new_size.width() as f32 / aspect_ratio));
        if min_window_size.height() > new_size.height()
            || max_window_size.is_some_and(|max| new_size.height() > max.height())
        {
            if let Some(max) = max_window_size {
                new_size.set_height(clamp_value(
                    new_size.height(),
                    min_window_size.height(),
                    max.height(),
                ));
            } else {
                new_size.set_height(min_window_size.height());
            }
            new_size.set_width(clamp_round(new_size.height() as f32 * aspect_ratio));
        }
    } else {
        new_size.set_width(clamp_round(new_size.height() as f32 * aspect_ratio));
        if min_window_size.width() > new_size.width()
            || max_window_size.is_some_and(|max| new_size.width() > max.width())
        {
            if let Some(max) = max_window_size {
                new_size.set_width(clamp_value(
                    new_size.width(),
                    min_window_size.width(),
                    max.width(),
                ));
            } else {
                new_size.set_width(min_window_size.width());
            }
            new_size.set_height(clamp_round(new_size.width() as f32 / aspect_ratio));
        }
    }

    // The dimensions can still be outside of the allowed ranges. That happens
    // when the aspect ratio makes it impossible to fit `rect` within the size
    // limits without letter- or pillarboxing.
    if let Some(max) = max_window_size {
        new_size.set_to_min(&max);
    }

    // The minimum size does not include the excluded margin, so the content
    // area makes up the difference.
    new_size.set_to_max(&min_window_size);

    // Add the excluded margin back, so that the total size is aligned with the
    // resize edge.
    new_size.enlarge(excluded_margin.width(), excluded_margin.height());

    // The bounds of `rect` before it is sized to the aspect ratio.
    let mut left = rect.x();
    let mut top = rect.y();
    let mut right = rect.right();
    let mut bottom = rect.bottom();

    match resize_edge {
        ResizeEdge::Right | ResizeEdge::Bottom => {
            right = new_size.width() + left;
            bottom = top + new_size.height();
        }
        ResizeEdge::Top => {
            right = new_size.width() + left;
            top = bottom - new_size.height();
        }
        ResizeEdge::Left | ResizeEdge::TopLeft => {
            left = right - new_size.width();
            top = bottom - new_size.height();
        }
        ResizeEdge::TopRight => {
            right = left + new_size.width();
            top = bottom - new_size.height();
        }
        ResizeEdge::BottomLeft => {
            left = right - new_size.width();
            bottom = top + new_size.height();
        }
        ResizeEdge::BottomRight => {
            right = left + new_size.width();
            bottom = top + new_size.height();
        }
    }

    rect.set_by_bounds(left, top, right, bottom);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASPECT_RATIO_SQUARE: f32 = 1.0;
    const ASPECT_RATIO_HORIZONTAL: f32 = 2.0;
    const ASPECT_RATIO_VERTICAL: f32 = 0.5;
    fn min_size_horizontal() -> Size {
        Size::new(20, 10)
    }
    fn max_size_horizontal() -> Size {
        Size::new(50, 25)
    }
    fn min_size_vertical() -> Size {
        Size::new(10, 20)
    }
    fn max_size_vertical() -> Size {
        Size::new(25, 50)
    }

    struct SizingParams {
        resize_edge: ResizeEdge,
        aspect_ratio: f32,
        min_size: Size,
        max_size: Option<Size>,
        input_rect: Rect,
        expected_output_rect: Rect,
    }

    fn check_size_rect_to_aspect_ratio(params: &SizingParams) {
        let mut rect = params.input_rect;
        size_rect_to_aspect_ratio(
            params.resize_edge,
            params.aspect_ratio,
            params.min_size,
            params.max_size,
            &mut rect,
        );
        assert_eq!(
            rect, params.expected_output_rect,
            "{:?}",
            params.resize_edge
        );
    }

    fn check_with_excluded_margin(params: &SizingParams) {
        let mut rect = params.input_rect;
        let excluded_margin = Size::new(2, 4);
        size_rect_to_aspect_ratio_with_excluded_margin(
            params.resize_edge,
            params.aspect_ratio,
            params.min_size,
            params.max_size,
            excluded_margin,
            &mut rect,
        );
        // Without the excluded margin, the size keeps the aspect ratio.
        let adjusted = *rect.size() - excluded_margin;
        let actual_ratio = f64::from(adjusted.width()) / f64::from(adjusted.height());
        // All of the aspect ratios are exactly representable, so equality is
        // expected.
        assert_eq!(
            actual_ratio,
            f64::from(params.aspect_ratio),
            "{:?}",
            params.resize_edge
        );

        // The minimum and maximum sizes hold.
        assert!(rect.size().width() >= params.min_size.width());
        assert!(rect.size().height() >= params.min_size.height());
        if let Some(max) = params.max_size {
            assert!(rect.size().width() <= max.width());
            assert!(rect.size().height() <= max.height());
        }
    }

    fn run_all(cases: &[SizingParams]) {
        for case in cases {
            check_size_rect_to_aspect_ratio(case);
            check_with_excluded_margin(case);
        }
    }

    fn case(
        resize_edge: ResizeEdge,
        aspect_ratio: f32,
        min_size: Size,
        max_size: Option<Size>,
        input_rect: Rect,
        expected_output_rect: Rect,
    ) -> SizingParams {
        SizingParams {
            resize_edge,
            aspect_ratio,
            min_size,
            max_size,
            input_rect,
            expected_output_rect,
        }
    }

    #[test]
    fn square() {
        let cases = [
            // Dragging the top resizer up.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 98, 22, 24),
                Rect::from_xywh(100, 98, 24, 24),
            ),
            // Dragging the bottom resizer down.
            case(
                ResizeEdge::Bottom,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 100, 22, 24),
                Rect::from_xywh(100, 100, 24, 24),
            ),
            // Dragging the left resizer right.
            case(
                ResizeEdge::Left,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(102, 100, 22, 24),
                Rect::from_xywh(102, 102, 22, 22),
            ),
            // Dragging the right resizer left.
            case(
                ResizeEdge::Right,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 100, 22, 24),
                Rect::from_xywh(100, 100, 22, 22),
            ),
            // Dragging the top-left resizer right.
            case(
                ResizeEdge::TopLeft,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(102, 100, 22, 24),
                Rect::from_xywh(102, 102, 22, 22),
            ),
            // Dragging the top-right resizer down.
            case(
                ResizeEdge::TopRight,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 102, 24, 22),
                Rect::from_xywh(100, 102, 22, 22),
            ),
            // Dragging the bottom-left resizer right.
            case(
                ResizeEdge::BottomLeft,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 102, 22, 24),
                Rect::from_xywh(100, 102, 22, 22),
            ),
            // Dragging the bottom-right resizer up.
            case(
                ResizeEdge::BottomRight,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 100, 24, 22),
                Rect::from_xywh(100, 100, 22, 22),
            ),
            // Dragging the bottom-right resizer left. The rectangle is already
            // as small as the minimum size allows.
            case(
                ResizeEdge::BottomRight,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_horizontal().width(),
                    min_size_horizontal().width(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_horizontal().width(),
                    min_size_horizontal().width(),
                ),
            ),
            // Dragging the top-left resizer left. The rectangle is already as
            // large as the maximum size allows.
            case(
                ResizeEdge::TopLeft,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_horizontal().height(),
                    max_size_horizontal().height(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_horizontal().height(),
                    max_size_horizontal().height(),
                ),
            ),
            // Dragging the top-left resizer left, with no maximum size.
            case(
                ResizeEdge::TopLeft,
                ASPECT_RATIO_SQUARE,
                min_size_horizontal(),
                None,
                Rect::from_xywh(102, 100, 22, 24),
                Rect::from_xywh(102, 102, 22, 22),
            ),
        ];
        run_all(&cases);
    }

    #[test]
    fn horizontal() {
        let cases = [
            // Dragging the top resizer down.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_HORIZONTAL,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(100, 102, 48, 22),
                Rect::from_xywh(100, 102, 44, 22),
            ),
            // Dragging the left resizer left.
            case(
                ResizeEdge::Left,
                ASPECT_RATIO_HORIZONTAL,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(96, 100, 48, 22),
                Rect::from_xywh(96, 98, 48, 24),
            ),
            // The rectangle is already as small as the minimum size allows.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_HORIZONTAL,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_horizontal().width(),
                    min_size_horizontal().height(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_horizontal().width(),
                    min_size_horizontal().height(),
                ),
            ),
            // The rectangle is already as large as the maximum size allows.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_HORIZONTAL,
                min_size_horizontal(),
                Some(max_size_horizontal()),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_horizontal().width(),
                    max_size_horizontal().height(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_horizontal().width(),
                    max_size_horizontal().height(),
                ),
            ),
            // Dragging the left resizer left, with no maximum size.
            case(
                ResizeEdge::Left,
                ASPECT_RATIO_HORIZONTAL,
                min_size_horizontal(),
                None,
                Rect::from_xywh(96, 100, 48, 22),
                Rect::from_xywh(96, 98, 48, 24),
            ),
        ];
        run_all(&cases);
    }

    #[test]
    fn vertical() {
        let cases = [
            // Dragging the bottom resizer up.
            case(
                ResizeEdge::Bottom,
                ASPECT_RATIO_VERTICAL,
                min_size_vertical(),
                Some(max_size_vertical()),
                Rect::from_xywh(100, 100, 24, 44),
                Rect::from_xywh(100, 100, 22, 44),
            ),
            // Dragging the right resizer right.
            case(
                ResizeEdge::Right,
                ASPECT_RATIO_VERTICAL,
                min_size_vertical(),
                Some(max_size_vertical()),
                Rect::from_xywh(100, 100, 24, 44),
                Rect::from_xywh(100, 100, 24, 48),
            ),
            // The rectangle is already as small as the minimum size allows.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_VERTICAL,
                min_size_vertical(),
                Some(max_size_vertical()),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_vertical().width(),
                    min_size_vertical().height(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    min_size_vertical().width(),
                    min_size_vertical().height(),
                ),
            ),
            // The rectangle is already as large as the maximum size allows.
            case(
                ResizeEdge::Top,
                ASPECT_RATIO_VERTICAL,
                min_size_vertical(),
                Some(max_size_vertical()),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_vertical().width(),
                    max_size_vertical().height(),
                ),
                Rect::from_xywh(
                    100,
                    100,
                    max_size_vertical().width(),
                    max_size_vertical().height(),
                ),
            ),
            // Dragging the right resizer right, with no maximum size.
            case(
                ResizeEdge::Right,
                ASPECT_RATIO_VERTICAL,
                min_size_vertical(),
                None,
                Rect::from_xywh(100, 100, 24, 44),
                Rect::from_xywh(100, 100, 24, 48),
            ),
        ];
        run_all(&cases);
    }
}
