// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/decorated_text.h` and `.cc`: a string of UTF-16 text with font and
//! strike-through attributes on ranges of it.

use ui_gfx_s1::range::Range;
use ui_gfx_s2::font::Font;

/// `DecoratedText::RangedAttribute`: the style of one range of the text.
#[derive(Clone)]
pub struct RangedAttribute {
    /// The range in the text that this attribute applies to. It should not be
    /// reversed and should lie within the bounds of the text.
    pub range: Range,
    /// The font of the range.
    pub font: Font,
    /// True when the range is struck through. It starts as false.
    pub strike: bool,
}

impl RangedAttribute {
    /// `RangedAttribute(const Range& range, const Font& font)`: `strike` is
    /// false.
    pub fn new(range: Range, font: Font) -> Self {
        Self {
            range,
            font,
            strike: false,
        }
    }
}

/// `gfx::DecoratedText`.
#[derive(Clone, Default)]
pub struct DecoratedText {
    /// The text, as UTF-16 code units. It may hold unpaired surrogates, so it
    /// is not a `String`.
    pub text: Vec<u16>,
    /// The styles of non-overlapping ranges of `text`.
    pub attributes: Vec<RangedAttribute>,
}
