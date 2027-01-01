// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/public/cpp/annotator/annotator_tool.{h,cc}`.

use chromium_base::strings::hex_encode;
use third_party_api::skia::{
    color_get_a, color_get_b, color_get_g, color_get_r, Color, COLOR_BLACK,
};

/// `AnnotatorToolType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotatorToolType {
    Marker = 0,
    Pen,
    Highlighter,
    Eraser,
    ToolNone,
}

/// `AnnotatorTool`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnnotatorTool {
    /// The color of the annotator.
    pub color: Color,
    /// The size of the annotator stroke tip.
    pub size: i32,
    /// The type of the annotator tool.
    pub type_: AnnotatorToolType,
}

impl Default for AnnotatorTool {
    fn default() -> Self {
        Self {
            color: COLOR_BLACK,
            size: 4,
            type_: AnnotatorToolType::Marker,
        }
    }
}

impl AnnotatorTool {
    /// `GetColorHexString`: the hex value in RGBA format. For example, green
    /// gives "00FF00FF".
    pub fn get_color_hex_string(&self) -> String {
        let bytes = [
            color_get_r(self.color),
            color_get_g(self.color),
            color_get_b(self.color),
            color_get_a(self.color),
        ];
        hex_encode(&bytes)
    }

    /// `GetToolString`: the tool as a string. `ToolNone` gives an empty string.
    pub fn get_tool_string(&self) -> String {
        match self.type_ {
            AnnotatorToolType::Marker => "marker",
            AnnotatorToolType::Pen => "pen",
            AnnotatorToolType::Highlighter => "highlighter",
            AnnotatorToolType::Eraser => "eraser",
            AnnotatorToolType::ToolNone => "",
        }
        .to_string()
    }
}

#[cfg(test)]
mod tests {
    use third_party_api::skia::{color_set_argb, COLOR_BLACK};

    use super::*;

    #[test]
    fn default_is_black_marker_of_size_4() {
        let tool = AnnotatorTool::default();
        assert_eq!(tool.color, COLOR_BLACK);
        assert_eq!(tool.size, 4);
        assert_eq!(tool.type_, AnnotatorToolType::Marker);
    }

    #[test]
    fn color_hex_string_is_rgba() {
        let tool = AnnotatorTool {
            color: color_set_argb(0xff, 0, 0xff, 0),
            ..Default::default()
        };
        assert_eq!(tool.get_color_hex_string(), "00FF00FF");
        assert_eq!(AnnotatorTool::default().get_color_hex_string(), "000000FF");
    }

    #[test]
    fn tool_strings() {
        let mut tool = AnnotatorTool::default();
        for (kind, text) in [
            (AnnotatorToolType::Marker, "marker"),
            (AnnotatorToolType::Pen, "pen"),
            (AnnotatorToolType::Highlighter, "highlighter"),
            (AnnotatorToolType::Eraser, "eraser"),
            (AnnotatorToolType::ToolNone, ""),
        ] {
            tool.type_ = kind;
            assert_eq!(tool.get_tool_string(), text);
        }
    }
}
