// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/views/frame/layout/browser_view_layout_params.{h,cc}`.
//!
//! The C++ `operator<<` writes with the `ostream` format. Here `Display` writes
//! the same fields, and the floats use Rust's formatting.

use std::fmt;

use ui_gfx_s1::geometry::{Insets, Point, SizeF};
use ui_gfx_s2::geometry::rect::Rect;

/// `BrowserLayoutExclusionArea`: an area that the frame occupies.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BrowserLayoutExclusionArea {
    /// The area that has visual elements managed by the frame. No drawing
    /// should occur here.
    pub content: SizeF,
    /// The area next to the content that stays empty for visual balance. It
    /// is okay for edges and borders to be drawn in this space.
    pub horizontal_padding: f32,
    /// The area below the content that stays empty for visual balance.
    pub vertical_padding: f32,
}

impl BrowserLayoutExclusionArea {
    /// The content area plus the padding, if any.
    pub fn content_with_padding(&self) -> SizeF {
        SizeF::new(
            self.content.width() + self.horizontal_padding,
            self.content.height() + self.vertical_padding,
        )
    }

    /// As [`Self::content_with_padding`], but subtracts the insets from the
    /// margins, with a minimum margin of zero.
    pub fn content_with_padding_and_insets(
        &self,
        horizontal_inset: f32,
        vertical_inset: f32,
    ) -> SizeF {
        SizeF::new(
            self.content.width() + f32::max(0.0, self.horizontal_padding - horizontal_inset),
            self.content.height() + f32::max(0.0, self.vertical_padding - vertical_inset),
        )
    }

    /// Whether there is no exclusion area.
    pub fn is_empty(&self) -> bool {
        self.content_with_padding().is_empty()
    }
}

/// `ShrinkBy`: takes `width` and `height` from the content, and then from the
/// padding where the content has run out.
fn shrink_by(area: &mut BrowserLayoutExclusionArea, width: f32, height: f32) {
    let resulting_width = area.content.width() - width;
    let resulting_height = area.content.height() - height;
    area.content.set_width(f32::max(0.0, resulting_width));
    area.content.set_height(f32::max(0.0, resulting_height));
    area.horizontal_padding = f32::max(
        0.0,
        area.horizontal_padding + f32::min(0.0, resulting_width),
    );
    area.vertical_padding = f32::max(0.0, area.vertical_padding + f32::min(0.0, resulting_height));
}

/// `BrowserLayoutParams`: where browser view elements can be laid out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BrowserLayoutParams {
    /// A rectangle in which it is generally safe to lay out browser view
    /// elements, in window coordinates.
    pub visual_client_area: Rect,
    /// The area in the leading corner occupied by frame-owned controls, from
    /// the edge of the visual client area.
    pub leading_exclusion: BrowserLayoutExclusionArea,
    /// The area in the trailing corner occupied by frame-owned controls, from
    /// the edge of the visual client area.
    pub trailing_exclusion: BrowserLayoutExclusionArea,
}

impl BrowserLayoutParams {
    /// Whether the visual area is empty.
    pub fn is_empty(&self) -> bool {
        self.visual_client_area.is_empty()
    }

    /// Applies `insets` to the contents area, in place.
    pub fn inset(&mut self, insets: Insets) {
        self.visual_client_area.inset(insets);
        if self.visual_client_area.width() < 0 {
            self.visual_client_area.set_width(0);
        }
        if self.visual_client_area.height() < 0 {
            self.visual_client_area.set_height(0);
        }
        if !self.leading_exclusion.is_empty() {
            shrink_by(
                &mut self.leading_exclusion,
                insets.left() as f32,
                insets.top() as f32,
            );
        }
        if !self.trailing_exclusion.is_empty() {
            shrink_by(
                &mut self.trailing_exclusion,
                insets.right() as f32,
                insets.top() as f32,
            );
        }
    }

    /// Moves the top of the visual client area down to `top`.
    pub fn set_top(&mut self, top: i32) {
        self.inset(Insets::tlbr(
            top.wrapping_sub(self.visual_client_area.y()),
            0,
            0,
            0,
        ));
    }

    /// Insets by `amount` on either the leading or the trailing edge, to a
    /// minimum of zero width.
    pub fn inset_horizontal(&mut self, amount: i32, leading: bool) {
        let amount = amount.min(self.visual_client_area.width());
        self.inset(if leading {
            Insets::tlbr(0, amount, 0, 0)
        } else {
            Insets::tlbr(0, 0, 0, amount)
        });
    }

    /// A new set of params after applying `insets` to the visual client area.
    pub fn with_insets(&self, insets: Insets) -> Self {
        let mut result = *self;
        result.inset(insets);
        result
    }

    /// A new set of params after moving the visual client area to
    /// `new_client_area`, which must be inside it.
    ///
    /// # Panics
    ///
    /// Panics if the visual client area does not contain `new_client_area`.
    pub fn with_client_area(&self, new_client_area: Rect) -> Self {
        assert!(
            self.visual_client_area.contains_rect(&new_client_area),
            "Expected {} to contain {}",
            rect_to_string(&self.visual_client_area),
            rect_to_string(&new_client_area),
        );
        let insets = self.visual_client_area.insets_from(&new_client_area);
        self.with_insets(insets)
    }

    /// Converts these params to local coordinates in `rect`.
    ///
    /// # Panics
    ///
    /// Panics if the visual client area does not contain `rect`.
    pub fn in_local_coordinates(&self, rect: Rect) -> Self {
        let mut result = self.with_client_area(rect);
        result.visual_client_area.set_origin(Point::default());
        result
    }
}

/// `gfx::Rect::ToString()`: `x,y widthxheight`.
fn rect_to_string(rect: &Rect) -> String {
    format!(
        "{},{} {}x{}",
        rect.x(),
        rect.y(),
        rect.width(),
        rect.height()
    )
}

impl fmt::Display for BrowserLayoutExclusionArea {
    /// `operator<<` of `BrowserLayoutExclusionArea`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} +h: {} +v: {}",
            self.content.width(),
            self.content.height(),
            self.horizontal_padding,
            self.vertical_padding
        )
    }
}

impl fmt::Display for BrowserLayoutParams {
    /// `operator<<` of `BrowserLayoutParams`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "client: {} leading: {{ {}}} trailing: {{ {} }}",
            rect_to_string(&self.visual_client_area),
            self.leading_exclusion,
            self.trailing_exclusion
        )
    }
}

/// `ClientFrameElementInfo`: the heights of the elements at the top of the
/// frame. Zero means not present.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClientFrameElementInfo {
    /// The preferred height of any horizontal tabstrip.
    pub tabstrip_preferred_height: i32,
    /// The minimum height of any toolbar.
    pub toolbar_minimum_height: i32,
    /// The preferred height of any toolbar.
    pub toolbar_preferred_height: i32,
}

impl ClientFrameElementInfo {
    /// The full top area height.
    pub fn top_area_height(&self) -> i32 {
        self.tabstrip_preferred_height + self.toolbar_minimum_height
    }
}
