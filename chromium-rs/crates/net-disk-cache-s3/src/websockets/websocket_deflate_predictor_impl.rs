// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_deflate_predictor_impl.{h,cc}`: the
//! predictor that always deflates.

use websocket_frames::frame::WebSocketFrame;

use crate::websockets::websocket_deflate_predictor::{
    DeflatePrediction, WebSocketDeflatePredictor,
};

/// `WebSocketDeflatePredictorImpl`: always predicts `DEFLATE`, and keeps no
/// state.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebSocketDeflatePredictorImpl;

impl WebSocketDeflatePredictor for WebSocketDeflatePredictorImpl {
    /// `Predict`: always deflates.
    fn predict(
        &mut self,
        _frames: &[Box<WebSocketFrame<'_>>],
        _frame_index: usize,
    ) -> DeflatePrediction {
        DeflatePrediction::Deflate
    }

    /// `RecordInputDataFrame`: does nothing.
    fn record_input_data_frame(&mut self, _frame: &WebSocketFrame<'_>) {}

    /// `RecordWrittenDataFrame`: does nothing.
    fn record_written_data_frame(&mut self, _frame: &WebSocketFrame<'_>) {}
}

#[cfg(test)]
mod tests {
    use websocket_frames::frame::{opcode, WebSocketFrame};

    use super::*;

    #[test]
    fn predict() {
        let mut predictor = WebSocketDeflatePredictorImpl;
        let frames = vec![Box::new(WebSocketFrame::new(opcode::TEXT))];
        let result = predictor.predict(&frames, 0);
        assert_eq!(DeflatePrediction::Deflate, result);
    }
}
