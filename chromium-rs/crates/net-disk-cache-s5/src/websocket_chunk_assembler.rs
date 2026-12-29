// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/websockets/websocket_chunk_assembler.h` and `.cc`.
//!
//! The assembler turns the chunks of a frame into frames. A data frame is
//! passed on chunk by chunk, so it is not kept in memory. A control frame is
//! kept until all its chunks have arrived, because it is small.

use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, ERR_WS_PROTOCOL_ERROR};
use websocket_frames::frame::{
    mask_payload, opcode, WebSocketFrame, WebSocketFrameChunk, WebSocketFrameHeader,
};

/// The most payload that a control frame may have (RFC 6455 section 5.5).
const MAX_CONTROL_FRAME_PAYLOAD: u64 = 125;

/// `WebSocketChunkAssembler::AssemblyState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AssemblyState {
    /// The frame is complete, and the next chunk starts a new frame.
    MessageFinished,
    /// The first chunk of a frame.
    InitialFrame,
    /// A later chunk of a data frame.
    ContinuationFrame,
    /// A control frame that is being buffered.
    ControlFrame,
}

/// `MakeWebSocketFrame`. Unmasks `payload` in place, with the masking key of
/// `header`, and returns the frame. The payload is taken as it is, at offset 0
/// (see the differences in `lib.rs`).
fn make_websocket_frame<'a>(
    header: &WebSocketFrameHeader,
    payload: &'a mut [u8],
) -> WebSocketFrame<'a> {
    if header.masked {
        mask_payload(&header.masking_key, 0, payload);
    }
    WebSocketFrame {
        header: header.clone(),
        payload,
    }
}

/// `WebSocketChunkAssembler`.
#[derive(Debug)]
pub struct WebSocketChunkAssembler {
    state: AssemblyState,
    current_frame_header: Option<WebSocketFrameHeader>,
    chunk_buffer: Vec<u8>,
}

impl Default for WebSocketChunkAssembler {
    fn default() -> Self {
        Self::new()
    }
}

impl WebSocketChunkAssembler {
    /// `WebSocketChunkAssembler()`.
    pub fn new() -> Self {
        Self {
            state: AssemblyState::MessageFinished,
            current_frame_header: None,
            chunk_buffer: Vec::new(),
        }
    }

    /// `Reset`: forgets the frame in progress.
    pub fn reset(&mut self) {
        self.current_frame_header = None;
        self.chunk_buffer.clear();
        self.state = AssemblyState::InitialFrame;
    }

    /// `HandleChunk`: processes one chunk, and returns the frame made from it,
    /// or an error. `Err(ERR_IO_PENDING)` means that the frame is not complete
    /// yet and more chunks are needed.
    ///
    /// The frame borrows the payload of `chunk`, or the buffer of this
    /// assembler for a control frame. The payload is unmasked in place.
    ///
    /// # Panics
    ///
    /// Panics where the C++ `CHECK`s fail: a frame header that arrives while a
    /// frame is still in progress, a frame that is neither a data frame nor a
    /// control frame, and a payload length that does not match the chunk. The
    /// header and the chunks come from the frame parser, and are not checked
    /// here.
    pub fn handle_chunk<'a>(
        &'a mut self,
        chunk: WebSocketFrameChunk<'a>,
    ) -> Result<WebSocketFrame<'a>, Error> {
        if self.state == AssemblyState::MessageFinished {
            self.reset();
        }

        let WebSocketFrameChunk {
            header,
            final_chunk,
            payload,
        } = chunk;

        if let Some(header) = header {
            assert_eq!(self.state, AssemblyState::InitialFrame);
            assert!(self.current_frame_header.is_none());
            self.current_frame_header = Some(header);
        }

        let Some(header) = self.current_frame_header.clone() else {
            panic!("WebSocketChunkAssembler: a chunk arrived without a frame header");
        };

        let op = header.opcode;
        let is_control_frame = opcode::is_known_control(op) || opcode::is_reserved_control(op);
        let is_data_frame = opcode::is_known_data(op) || opcode::is_reserved_data(op);
        assert!(is_control_frame || is_data_frame);

        if is_control_frame && !header.fin {
            return Err(ERR_WS_PROTOCOL_ERROR);
        }
        if is_control_frame && header.payload_length > MAX_CONTROL_FRAME_PAYLOAD {
            return Err(ERR_WS_PROTOCOL_ERROR);
        }

        let is_first_chunk = self.state == AssemblyState::InitialFrame;
        let is_final_chunk = final_chunk;

        let is_empty_middle_chunk = !is_first_chunk && !is_final_chunk && payload.is_empty();
        if is_empty_middle_chunk {
            return Err(ERR_IO_PENDING);
        }

        // A frame in one chunk is not buffered.
        let is_single_chunk_frame = is_first_chunk && is_final_chunk;
        if is_single_chunk_frame {
            assert_eq!(header.payload_length, payload.len() as u64);
            self.state = AssemblyState::MessageFinished;
            return Ok(make_websocket_frame(&header, payload));
        }

        // A data frame is passed on chunk by chunk, to the render process.
        if is_data_frame {
            let continuation = self.state == AssemblyState::ContinuationFrame;
            let payload_length = payload.len() as u64;
            let mut frame = make_websocket_frame(&header, payload);

            // The frame is made here, not sent by the origin server, so it must
            // follow RFC 7692: a continuation frame must not be compressed.
            if continuation {
                frame.header.opcode = opcode::CONTINUATION;
                frame.header.reserved1 = false;
                frame.header.reserved2 = false;
                frame.header.reserved3 = false;
            }
            frame.header.payload_length = payload_length;
            frame.header.fin = header.fin && is_final_chunk;

            self.state = if is_final_chunk {
                AssemblyState::MessageFinished
            } else {
                AssemblyState::ContinuationFrame
            };
            return Ok(frame);
        }

        assert!(is_control_frame && header.fin);

        // A control frame is handled as one unit, as it is small.
        self.chunk_buffer.extend_from_slice(payload);

        if !is_final_chunk {
            self.state = AssemblyState::ControlFrame;
            return Err(ERR_IO_PENDING);
        }
        self.state = AssemblyState::MessageFinished;

        assert_eq!(header.payload_length, self.chunk_buffer.len() as u64);

        Ok(make_websocket_frame(&header, &mut self.chunk_buffer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(
        header: Option<WebSocketFrameHeader>,
        final_chunk: bool,
        payload: &mut [u8],
    ) -> WebSocketFrameChunk<'_> {
        WebSocketFrameChunk {
            header,
            final_chunk,
            payload,
        }
    }

    #[test]
    fn single_chunk_text_frame() {
        let mut assembler = WebSocketChunkAssembler::new();
        let mut header = WebSocketFrameHeader::new(opcode::TEXT);
        header.fin = true;
        header.payload_length = 3;
        let mut data = *b"abc";
        let frame = assembler
            .handle_chunk(chunk(Some(header), true, &mut data))
            .expect("single chunk frame");
        assert_eq!(frame.payload, b"abc");
        assert!(frame.header.fin);
    }

    #[test]
    fn control_frame_is_buffered() {
        let mut assembler = WebSocketChunkAssembler::new();
        let mut header = WebSocketFrameHeader::new(opcode::PING);
        header.fin = true;
        header.payload_length = 4;
        let mut first = *b"ab";
        assert_eq!(
            Err(ERR_IO_PENDING),
            assembler
                .handle_chunk(chunk(Some(header), false, &mut first))
                .map(|_| ())
        );
        let mut second = *b"cd";
        let frame = assembler
            .handle_chunk(chunk(None, true, &mut second))
            .expect("control frame complete");
        assert_eq!(frame.payload, b"abcd");
        assert_eq!(frame.header.opcode, opcode::PING);
    }

    #[test]
    fn control_frame_without_fin_is_rejected() {
        let mut assembler = WebSocketChunkAssembler::new();
        let mut header = WebSocketFrameHeader::new(opcode::PING);
        header.payload_length = 1;
        let mut data = [0u8];
        assert_eq!(
            Err(ERR_WS_PROTOCOL_ERROR),
            assembler
                .handle_chunk(chunk(Some(header), true, &mut data))
                .map(|_| ())
        );
    }
}
