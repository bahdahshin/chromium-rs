// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `browser_view_layout_params.rs`, ported from
//! `browser_view_layout_params_unittest.cc`.

use ui_gfx_s1::geometry::{Insets, SizeF};
use ui_gfx_s2::geometry::rect::Rect;

use crate::browser_view_layout_params::{BrowserLayoutExclusionArea, BrowserLayoutParams};

fn content_area() -> Rect {
    Rect::from_xywh(11, 12, 100, 120)
}

fn leading_exclusion() -> BrowserLayoutExclusionArea {
    BrowserLayoutExclusionArea {
        content: SizeF::new(20.0, 15.0),
        horizontal_padding: 30.0,
        vertical_padding: 25.0,
    }
}

fn trailing_exclusion() -> BrowserLayoutExclusionArea {
    BrowserLayoutExclusionArea {
        content: SizeF::new(21.0, 16.0),
        horizontal_padding: 31.0,
        vertical_padding: 26.0,
    }
}

fn inset_rect(rect: Rect, insets: Insets) -> Rect {
    Rect::from_xywh(
        rect.x() + insets.left(),
        rect.y() + insets.top(),
        rect.width() - insets.width(),
        rect.height() - insets.height(),
    )
}

fn add_insets(first: Insets, second: Insets) -> Insets {
    Insets::tlbr(
        first.top() + second.top(),
        first.left() + second.left(),
        first.bottom() + second.bottom(),
        first.right() + second.right(),
    )
}

fn small_insets() -> Insets {
    Insets::tlbr(4, 2, 0, 3)
}

fn smaller_area_rect() -> Rect {
    inset_rect(content_area(), small_insets())
}

fn aligned_insets() -> Insets {
    Insets::tlbr(15, 20, 0, 21)
}

fn aligned_area_rect() -> Rect {
    inset_rect(content_area(), aligned_insets())
}

fn margin_adjustments() -> Insets {
    Insets::tlbr(3, 4, 0, 5)
}

fn into_margins_insets() -> Insets {
    add_insets(aligned_insets(), margin_adjustments())
}

fn into_margins_rect() -> Rect {
    inset_rect(content_area(), into_margins_insets())
}

#[test]
fn browser_layout_params_same_no_client_insets() {
    let params = BrowserLayoutParams {
        visual_client_area: Rect::from_size(*content_area().size()),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };
    let rect = Rect::from_size(*content_area().size());

    let in_local_result = params.in_local_coordinates(rect);
    assert_eq!(params, in_local_result);

    let with_client_area_result = params.with_client_area(rect);
    assert_eq!(params, with_client_area_result);

    let with_insets_result = params.with_insets(Insets::default());
    assert_eq!(params, with_insets_result);
}

#[test]
fn browser_layout_params_same_with_client_insets() {
    let params = BrowserLayoutParams {
        visual_client_area: content_area(),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };
    let mut expected = BrowserLayoutParams {
        visual_client_area: Rect::from_size(*content_area().size()),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };

    let in_local_result = params.in_local_coordinates(content_area());
    assert_eq!(expected, in_local_result);

    expected
        .visual_client_area
        .set_origin(*content_area().origin());
    let with_client_area_result = params.with_client_area(content_area());
    assert_eq!(expected, with_client_area_result);

    let with_insets_result = params.with_insets(Insets::default());
    assert_eq!(expected, with_insets_result);
}

#[test]
fn browser_layout_params_different_overlaps_content() {
    let params = BrowserLayoutParams {
        visual_client_area: content_area(),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };
    let mut expected = BrowserLayoutParams {
        visual_client_area: Rect::from_size(*smaller_area_rect().size()),
        leading_exclusion: BrowserLayoutExclusionArea {
            content: SizeF::new(
                leading_exclusion().content.width() - small_insets().left() as f32,
                leading_exclusion().content.height() - small_insets().top() as f32,
            ),
            horizontal_padding: leading_exclusion().horizontal_padding,
            vertical_padding: leading_exclusion().vertical_padding,
        },
        trailing_exclusion: BrowserLayoutExclusionArea {
            content: SizeF::new(
                trailing_exclusion().content.width() - small_insets().right() as f32,
                trailing_exclusion().content.height() - small_insets().top() as f32,
            ),
            horizontal_padding: trailing_exclusion().horizontal_padding,
            vertical_padding: trailing_exclusion().vertical_padding,
        },
    };

    let in_local_result = params.in_local_coordinates(smaller_area_rect());
    assert_eq!(expected, in_local_result);

    expected
        .visual_client_area
        .set_origin(*smaller_area_rect().origin());
    let with_client_area_result = params.with_client_area(smaller_area_rect());
    assert_eq!(expected, with_client_area_result);

    let with_insets_result = params.with_insets(small_insets());
    assert_eq!(expected, with_insets_result);
}

#[test]
fn browser_layout_params_in_local_coordinates_different_aligns_with_content() {
    let params = BrowserLayoutParams {
        visual_client_area: content_area(),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };
    let mut expected = BrowserLayoutParams {
        visual_client_area: Rect::from_size(*aligned_area_rect().size()),
        leading_exclusion: BrowserLayoutExclusionArea {
            content: SizeF::default(),
            horizontal_padding: leading_exclusion().horizontal_padding,
            vertical_padding: leading_exclusion().vertical_padding,
        },
        trailing_exclusion: BrowserLayoutExclusionArea {
            // The content area of the trailing exclusion is 1px taller, so 1px
            // remains.
            content: SizeF::new(0.0, 1.0),
            horizontal_padding: trailing_exclusion().horizontal_padding,
            vertical_padding: trailing_exclusion().vertical_padding,
        },
    };

    let in_local_result = params.in_local_coordinates(aligned_area_rect());
    assert_eq!(expected, in_local_result);

    expected
        .visual_client_area
        .set_origin(*aligned_area_rect().origin());
    let with_client_area_result = params.with_client_area(aligned_area_rect());
    assert_eq!(expected, with_client_area_result);

    let with_insets_result = params.with_insets(aligned_insets());
    assert_eq!(expected, with_insets_result);
}

#[test]
fn browser_layout_params_in_local_coordinates_different_cuts_into_margins() {
    let params = BrowserLayoutParams {
        visual_client_area: content_area(),
        leading_exclusion: leading_exclusion(),
        trailing_exclusion: trailing_exclusion(),
    };
    let mut expected = BrowserLayoutParams {
        visual_client_area: Rect::from_size(*into_margins_rect().size()),
        leading_exclusion: BrowserLayoutExclusionArea {
            content: SizeF::default(),
            horizontal_padding: leading_exclusion().horizontal_padding
                - margin_adjustments().left() as f32,
            vertical_padding: leading_exclusion().vertical_padding
                - margin_adjustments().top() as f32,
        },
        trailing_exclusion: BrowserLayoutExclusionArea {
            content: SizeF::default(),
            horizontal_padding: trailing_exclusion().horizontal_padding
                - margin_adjustments().right() as f32,
            // Note the difference of 1 here because the trailing content area is
            // larger by one pixel.
            vertical_padding: trailing_exclusion().vertical_padding
                - (margin_adjustments().top() - 1) as f32,
        },
    };

    let in_local_result = params.in_local_coordinates(into_margins_rect());
    assert_eq!(expected, in_local_result);

    expected
        .visual_client_area
        .set_origin(*into_margins_rect().origin());
    let with_client_area_result = params.with_client_area(into_margins_rect());
    assert_eq!(expected, with_client_area_result);

    let with_insets_result = params.with_insets(into_margins_insets());
    assert_eq!(expected, with_insets_result);
}

// The tests below are not in the C++ file. They cover the paths the C++ tests
// above do not take.

#[test]
fn set_top_moves_the_top_edge_and_keeps_the_bottom() {
    let mut params = BrowserLayoutParams {
        visual_client_area: content_area(),
        ..BrowserLayoutParams::default()
    };
    params.set_top(20);
    assert_eq!(params.visual_client_area, Rect::from_xywh(11, 20, 100, 112));
}

#[test]
fn inset_horizontal_is_limited_to_the_width() {
    let mut params = BrowserLayoutParams {
        visual_client_area: Rect::from_xywh(0, 0, 10, 5),
        ..BrowserLayoutParams::default()
    };
    params.inset_horizontal(50, true);
    assert_eq!(params.visual_client_area, Rect::from_xywh(10, 0, 0, 5));
}

#[test]
fn exclusion_area_padding_and_emptiness() {
    let area = BrowserLayoutExclusionArea {
        content: SizeF::new(10.0, 10.0),
        horizontal_padding: 5.0,
        vertical_padding: 2.0,
    };
    assert_eq!(area.content_with_padding(), SizeF::new(15.0, 12.0));
    assert_eq!(
        area.content_with_padding_and_insets(3.0, 5.0),
        SizeF::new(12.0, 10.0)
    );
    assert!(!area.is_empty());
    assert!(BrowserLayoutExclusionArea::default().is_empty());
}
