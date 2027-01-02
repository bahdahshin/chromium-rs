// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::LobsterTextInputContext`: the text input that Lobster works with.

use ui_base_s1::text_input_type::TextInputType;
use ui_gfx_s2::geometry::rect::Rect;

/// `ash::LobsterTextInputContext`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobsterTextInputContext {
    /// The type of the text input.
    pub text_input_type: TextInputType,
    /// The bounds of the caret.
    pub caret_bounds: Rect,
    /// True when the input can take an inserted image.
    pub support_image_insertion: bool,
}

impl LobsterTextInputContext {
    /// `LobsterTextInputContext(text_input_type, caret_bounds, can_insert_image)`.
    pub fn new(text_input_type: TextInputType, caret_bounds: Rect, can_insert_image: bool) -> Self {
        Self {
            text_input_type,
            caret_bounds,
            support_image_insertion: can_insert_image,
        }
    }
}

impl Default for LobsterTextInputContext {
    /// `LobsterTextInputContext()`: no input, an empty caret and no image
    /// insertion.
    fn default() -> Self {
        Self::new(TextInputType::None, Rect::default(), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_context_takes_no_input() {
        let context = LobsterTextInputContext::default();
        assert_eq!(context.text_input_type, TextInputType::None);
        assert_eq!(context.caret_bounds, Rect::default());
        assert!(!context.support_image_insertion);
    }

    #[test]
    fn the_constructor_keeps_each_argument() {
        let bounds = Rect::from_xywh(1, 2, 3, 4);
        let context = LobsterTextInputContext::new(TextInputType::Text, bounds, true);
        assert_eq!(context.caret_bounds, bounds);
        assert!(context.support_image_insertion);
    }
}
