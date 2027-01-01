// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `core/layout/layout_invalidation_reason.h` and `.cc`: the names of
//! the reasons for a layout. They are for tracing only; layout logic must not
//! depend on them.

pub const UNKNOWN: &str = "Unknown";
pub const SIZE_CHANGED: &str = "Size changed";
pub const STYLE_CHANGE: &str = "Style changed";
pub const DOM_CHANGED: &str = "DOM changed";
pub const TEXT_CHANGED: &str = "Text changed";
pub const PRINTING_CHANGED: &str = "Printing changed";
pub const PAINT_PREVIEW: &str = "Enter/exit paint preview";
pub const ATTRIBUTE_CHANGED: &str = "Attribute changed";
pub const ANONYMOUS_BLOCK_CHANGE: &str = "Anonymous block change";
pub const FONTS_CHANGED: &str = "Fonts changed";
pub const CHILD_CHANGED: &str = "Child changed";
pub const LIST_VALUE_CHANGE: &str = "List value change";
pub const LIST_STYLE_TYPE_CHANGE: &str = "List style type change";
pub const COUNTER_STYLE_CHANGE: &str = "Counter style change";
pub const SLIDER_VALUE_CHANGED: &str = "Slider value changed";
pub const SVG_RESOURCE_INVALIDATED: &str = "SVG resource invalidated";
pub const GRID_CHANGED: &str = "Grid changed";
pub const MENU_OPTIONS_CHANGED: &str = "Menu options changed";
pub const REMOVED_FROM_LAYOUT: &str = "Removed from layout";
pub const ADDED_TO_LAYOUT: &str = "Added to layout";
pub const TABLE_CHANGED: &str = "Table changed";
pub const TEXT_CONTROL_CHANGED: &str = "Text control changed";
/// The C++ notes that this is too generic.
pub const SVG_CHANGED: &str = "SVG changed";
pub const SCROLLBAR_CHANGED: &str = "Scrollbar changed";
pub const DISPLAY_LOCK: &str = "Display lock";
pub const DEVTOOLS: &str = "Inspected by devtools";
pub const ANCHOR_POSITIONING: &str = "Anchor positioning";
pub const SCROLL_MARKERS_CHANGED: &str = "::scroll-markers changed";
pub const OUT_OF_FLOW_ALIGNMENT_CHANGED: &str = "Out-of-flow alignment changed";

/// `LayoutInvalidationReasonForTracing`: a string for tracing.
pub type LayoutInvalidationReasonForTracing = &'static str;
