// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cc/input/browser_controls_offset_manager_client.h`: the interface
//! that the browser controls offset manager calls.

use cc_base_s1::begin_main_frame_metrics::BeginMainFrameReason;
use ui_gfx_s1::geometry::point_f::PointF;

use crate::browser_controls_snap_hint::BrowserControlsSnapHint;

/// `cc::BrowserControlsOffsetManagerClient`. The methods that change state
/// take `&mut self`, as the C++ methods are not const.
pub trait BrowserControlsOffsetManagerClient {
    fn top_controls_height(&self) -> f32;
    fn top_controls_min_height(&self) -> f32;
    fn bottom_controls_height(&self) -> f32;
    fn bottom_controls_min_height(&self) -> f32;
    fn set_current_browser_controls_shown_ratio(&mut self, top_ratio: f32, bottom_ratio: f32);
    fn current_top_controls_shown_ratio(&self) -> f32;
    fn current_bottom_controls_shown_ratio(&self) -> f32;
    fn viewport_scroll_offset(&self) -> PointF;
    fn max_viewport_scroll_offset_y(&self) -> f32;
    fn did_change_browser_controls_position(&mut self);
    fn only_expand_top_controls_at_page_top(&self) -> bool;
    fn have_root_scroll_node(&self) -> bool;
    /// `SetNeedsCommit(reason)`. The C++ default reason is
    /// `BeginMainFrameReason::kOther`.
    fn set_needs_commit(&mut self, reason: BeginMainFrameReason);
    fn device_scale_factor(&self) -> f32;
    /// Forwards a snap animation hint to the browser process. Only called when
    /// the browser process owns the controls position.
    fn report_browser_controls_snap_hint(&mut self, hint: &BrowserControlsSnapHint);
}
