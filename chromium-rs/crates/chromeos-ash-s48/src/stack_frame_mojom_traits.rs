// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/mojom/stack_frame_mojom_traits.{h,cc}`.
//!
//! The generated `extensions::mojom::StackFrameDataView` is not in
//! `chromium-mojom`, so [`StackFrameData`] stands for it, with the four fields
//! of the mojom struct. The strings are UTF-16 code units, as the C++
//! `std::u16string` is.

use chrome_browser_s40::stack_frame::StackFrame;

/// The wire form of `extensions::mojom::StackFrame`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StackFrameData {
    pub line_number: u32,
    pub column_number: u32,
    pub source: Vec<u16>,
    pub function: Vec<u16>,
}

/// `StructTraits::line_number`, `column_number`, `source` and `function`.
pub fn stack_frame_to_data(frame: &StackFrame) -> StackFrameData {
    StackFrameData {
        line_number: frame.line_number,
        column_number: frame.column_number,
        source: frame.source.clone(),
        function: frame.function.clone(),
    }
}

/// `StructTraits::Read`. Every field of the data is valid, so the frame is read.
pub fn read_stack_frame(data: &StackFrameData) -> Option<StackFrame> {
    Some(StackFrame {
        line_number: data.line_number,
        column_number: data.column_number,
        source: data.source.clone(),
        function: data.function.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trips_with_utf16_strings() {
        let frame = StackFrame {
            line_number: 42,
            column_number: 7,
            // A surrogate pair, which is one character outside the BMP.
            source: "chrome-extension://abc/background.js"
                .encode_utf16()
                .collect(),
            function: vec![0xD83D, 0xDE00],
        };
        let output = read_stack_frame(&stack_frame_to_data(&frame)).expect("the frame reads");
        assert_eq!(frame, output);
        assert_eq!(42, output.line_number);
        assert_eq!(7, output.column_number);
        assert_eq!(vec![0xD83D, 0xDE00], output.function);
    }
}
