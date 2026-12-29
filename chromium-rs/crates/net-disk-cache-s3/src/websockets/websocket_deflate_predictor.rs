// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_deflate_predictor.h`: predicts whether a
//! WebSocket message should be compressed.

use websocket_frames::frame::WebSocketFrame;

/// `WebSocketDeflatePredictor::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeflatePrediction {
    /// Deflate and send the message.
    Deflate,
    /// Do not deflate and send the original message.
    DoNotDeflate,
    /// Compress the message and send the smaller one of the original and the
    /// compressed message. This implies that the deflater runs in the
    /// DoNotTakeOverContext mode and the entire message is visible.
    TryDeflate,
}

/// `WebSocketDeflatePredictor`: predicts, for each message, whether the
/// deflater should compress it.
pub trait WebSocketDeflatePredictor {
    /// `Predict(frames, frame_index)`: whether to deflate the message that
    /// begins with `frames[frame_index]`. The frames after it, if any, are
    /// future frames, and may include control frames. `frames[frame_index]`
    /// must be the first frame of a data message, and all the data frames
    /// before it must be recorded already.
    ///
    /// The C++ `size_t` index is `usize`. The caller checks that it is in range.
    fn predict(
        &mut self,
        frames: &[Box<WebSocketFrame<'_>>],
        frame_index: usize,
    ) -> DeflatePrediction;

    /// `RecordInputDataFrame(frame)`: records the data of an input frame for
    /// future predictions. Only data frames are recorded, and all of them must
    /// be recorded in order.
    fn record_input_data_frame(&mut self, frame: &WebSocketFrame<'_>);

    /// `RecordWrittenDataFrame(frame)`: records the data of a written frame for
    /// future predictions. Only data frames are recorded, and all of them must
    /// be recorded in order, compressed or not.
    fn record_written_data_frame(&mut self, frame: &WebSocketFrame<'_>);
}
