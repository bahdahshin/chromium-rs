// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/css/css_anchor_query_enums.h`.

/// The kinds of anchor query function, as bit flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CssAnchorQueryType {
    Anchor = 1 << 0,
    AnchorSize = 1 << 1,
}

/// A set of [`CssAnchorQueryType`] flags.
pub type CssAnchorQueryTypes = u8;

/// No anchor query types.
pub const CSS_ANCHOR_QUERY_TYPES_NONE: CssAnchorQueryTypes = 0;
/// All anchor query types.
pub const CSS_ANCHOR_QUERY_TYPES_ALL: CssAnchorQueryTypes = !CSS_ANCHOR_QUERY_TYPES_NONE;

/// The value of an `anchor()` function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CssAnchorValue {
    Inside,
    Outside,
    Top,
    Left,
    Right,
    Bottom,
    Start,
    End,
    SelfStart,
    SelfEnd,
    Center,
    Percentage,
}

/// The value of an `anchor-size()` function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CssAnchorSizeValue {
    Implicit,
    Width,
    Height,
    Block,
    Inline,
    SelfBlock,
    SelfInline,
}
