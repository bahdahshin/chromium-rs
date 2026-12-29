// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/d3d_video_decoder_wrapper.{h,cc}`.
//!
//! The C++ class is abstract. Its virtual methods are the trait
//! [`D3DVideoDecoderWrapper`]'s required methods, and its non-virtual methods
//! are default methods of the same trait. The data members are in
//! [`D3DVideoDecoderWrapperState`], which an implementation keeps and returns
//! from [`D3DVideoDecoderWrapper::state`].
//!
//! The DXVA slice structures of `dxva.h` have the same layout here: see
//! [`DxvaSliceShort`].

use std::sync::Arc;

use media_base_s6::media_log::MediaLog;
use media_gpu_s2::windows::scoped_d3d_buffers::{
    ScopedD3DBuffer, ScopedRandomAccessD3DInputBuffer, ScopedSequenceD3DInputBuffer,
};

use crate::d3d_status::D3DStatus;

/// `D3DVideoDecoderWrapper::BufferType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferType {
    PictureParameters,
    InverseQuantizationMatrix,
    SliceControl,
    Bitstream,
}

/// The `DXVA_Slice_H264_Short`, `DXVA_Slice_HEVC_Short` and
/// `DXVA_Slice_VPx_Short` structures of `dxva.h`. They have the same fields,
/// which are 32 bit, 32 bit and 16 bit, so the size is 12 bytes with 2 bytes
/// of padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DxvaSliceShort {
    /// `BSNALunitDataLocation`.
    pub bs_nal_unit_data_location: u32,
    /// `SliceBytesInBuffer`.
    pub slice_bytes_in_buffer: u32,
    /// `wBadSliceChopping`.
    pub w_bad_slice_chopping: u16,
}

impl DxvaSliceShort {
    /// The size of the structure in bytes, as `sizeof` gives it on Windows.
    pub const SIZE: usize = 12;

    /// The bytes of the structure, in the little endian layout of Windows. The
    /// padding bytes are zero.
    pub fn to_bytes(self) -> [u8; Self::SIZE] {
        let mut bytes = [0u8; Self::SIZE];
        bytes[0..4].copy_from_slice(&self.bs_nal_unit_data_location.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.slice_bytes_in_buffer.to_le_bytes());
        bytes[8..10].copy_from_slice(&self.w_bad_slice_chopping.to_le_bytes());
        bytes
    }
}

/// The data members of `D3DVideoDecoderWrapper`.
pub struct D3DVideoDecoderWrapperState {
    /// `slice_info_bytes_`: the slice structures that are submitted at the end.
    pub slice_info_bytes: Vec<u8>,
    /// `bitstream_buffer_`.
    pub bitstream_buffer: Option<ScopedSequenceD3DInputBuffer<'static>>,
    /// `media_log_`: a copy of the log that the constructor got, or `None`.
    pub media_log: Option<MediaLog>,
}

impl D3DVideoDecoderWrapperState {
    /// `D3DVideoDecoderWrapper::D3DVideoDecoderWrapper(MediaLog*)`.
    pub fn new(media_log: Option<&MediaLog>) -> Self {
        Self {
            slice_info_bytes: Vec::new(),
            bitstream_buffer: None,
            media_log: MediaLog::clone_safely(media_log),
        }
    }
}

/// `D3DVideoDecoderWrapper`: the operations of a D3D video decoder wrapper.
pub trait D3DVideoDecoderWrapper {
    /// The picture buffers of the decoder. `D3DPictureBuffer` in C++.
    type PictureBuffer;

    /// The data members of the wrapper.
    fn state(&self) -> &D3DVideoDecoderWrapperState;

    /// The data members of the wrapper, for writing.
    fn state_mut(&mut self) -> &mut D3DVideoDecoderWrapperState;

    /// `UseSingleTexture`: whether the driver recommends a single decoder
    /// texture. `None` if the query fails.
    fn use_single_texture(&self) -> Option<bool>;

    /// `Reset`: clears all internal states.
    fn reset(&mut self);

    /// `SetPictureBuffers`: sets the initialized picture buffers that the decoder
    /// is using.
    fn set_picture_buffers(&mut self, picture_buffers: &[Arc<Self::PictureBuffer>]) -> D3DStatus;

    /// `WaitForFrameBegins`: starts a frame and waits for the hardware to be
    /// ready for decoding. Returns whether this succeeds.
    fn wait_for_frame_begins(&mut self, output_picture: &Self::PictureBuffer) -> bool;

    /// `HasPendingBuffer`: whether a buffer of `type_` has already been done in
    /// this frame, so that copying the same data again can be avoided.
    fn has_pending_buffer(&mut self, type_: BufferType) -> bool;

    /// `SubmitSlice`: submits a slice.
    fn submit_slice(&mut self) -> bool;

    /// `SubmitDecode`: submits a frame to start decoding.
    fn submit_decode(&mut self) -> bool;

    /// `GetBuffer` (protected): returns a buffer of `type_` with at least
    /// `desired_size` bytes.
    fn get_buffer(&mut self, type_: BufferType, desired_size: u32) -> Box<dyn ScopedD3DBuffer>;

    /// `GetPictureParametersBuffer`.
    fn get_picture_parameters_buffer(
        &mut self,
        desired_size: u32,
    ) -> ScopedRandomAccessD3DInputBuffer<'static> {
        debug_assert!(!self.has_pending_buffer(BufferType::PictureParameters));
        ScopedRandomAccessD3DInputBuffer::new(
            self.get_buffer(BufferType::PictureParameters, desired_size),
        )
    }

    /// `GetInverseQuantizationMatrixBuffer`.
    fn get_inverse_quantization_matrix_buffer(
        &mut self,
        desired_size: u32,
    ) -> ScopedRandomAccessD3DInputBuffer<'static> {
        debug_assert!(!self.has_pending_buffer(BufferType::InverseQuantizationMatrix));
        ScopedRandomAccessD3DInputBuffer::new(
            self.get_buffer(BufferType::InverseQuantizationMatrix, desired_size),
        )
    }

    /// `GetSliceControlBuffer`.
    fn get_slice_control_buffer(
        &mut self,
        desired_size: u32,
    ) -> ScopedRandomAccessD3DInputBuffer<'static> {
        debug_assert!(!self.has_pending_buffer(BufferType::SliceControl));
        ScopedRandomAccessD3DInputBuffer::new(
            self.get_buffer(BufferType::SliceControl, desired_size),
        )
    }

    /// `GetBitstreamBuffer`: the sequentially writable shared bitstream buffer.
    /// The buffer is shared across calls and is submitted before the slice ends.
    /// When it is full, the caller calls `submit_slice`, then this method again to
    /// get an unused buffer.
    fn get_bitstream_buffer(
        &mut self,
        desired_size: u32,
    ) -> &mut ScopedSequenceD3DInputBuffer<'static> {
        // Reuse the bitstream buffer before the slices are submitted.
        if self.state().bitstream_buffer.is_none() {
            let buffer = self.get_buffer(BufferType::Bitstream, desired_size);
            self.state_mut().bitstream_buffer = Some(ScopedSequenceD3DInputBuffer::new(buffer));
        }
        match self.state_mut().bitstream_buffer.as_mut() {
            Some(buffer) => buffer,
            // The branch above has just set the buffer.
            None => unreachable!("the bitstream buffer was set above"),
        }
    }

    /// `SubmitAndGetBitstreamBuffer` (private): submits the slices, if the
    /// current bitstream buffer has less than `needed_size` bytes free, and gets
    /// a new bitstream buffer.
    fn submit_and_get_bitstream_buffer(&mut self, needed_size: usize) -> bool {
        let bytes_available = match self.state().bitstream_buffer.as_ref() {
            Some(buffer) => buffer.bytes_available(),
            None => return false,
        };
        if bytes_available < needed_size && !self.submit_slice() {
            return false;
        }
        if self.get_bitstream_buffer(needed_size as u32).empty() {
            return false;
        }
        let buffer = self.get_bitstream_buffer(needed_size as u32);
        assert_eq!(buffer.bytes_written(), 0);
        assert!(buffer.bytes_available() > 0);
        true
    }

    /// `AppendBitstreamAndSliceDataWithStartCode`: appends `start_code` and
    /// `bitstream` to the bitstream buffer, and a slice structure for each part
    /// to the slice info.
    ///
    /// The C++ template takes the slice structure as a parameter. The three
    /// instantiations use the same structure here, so this method takes
    /// [`DxvaSliceShort`].
    ///
    /// When the buffer is full, `bitstream` is cut at the boundaries that
    /// the buffer allows. Each cut is a slice, marked as a bad chop. The rest of
    /// `bitstream` goes into the next buffer.
    fn append_bitstream_and_slice_data_with_start_code(
        &mut self,
        bitstream: &[u8],
        start_code: &[u8],
    ) -> bool {
        // Ideally all slices in a frame are put in the same bitstream buffer.
        // However the bitstream buffer may not fit all the data, so split on the
        // necessary boundaries.
        let total_size = start_code.len() + bitstream.len();
        if self.get_bitstream_buffer(total_size as u32).empty() {
            return false;
        }

        let mut data_offset: usize = 0;
        while data_offset < bitstream.len() {
            let mut bytes_submitted: u32 = 0;
            let mut buffer_offset = bitstream_buffer_mut(self).bytes_written() as u32;
            let contains_start = data_offset == 0;
            if contains_start && !start_code.is_empty() {
                if bitstream_buffer_mut(self).bytes_available() <= start_code.len() {
                    if !self.submit_and_get_bitstream_buffer(total_size) {
                        return false;
                    }
                    buffer_offset = 0;
                    bytes_submitted = 0;
                }
                let written = bitstream_buffer_mut(self).write(start_code);
                bytes_submitted += written as u32;
            }

            if bitstream_buffer_mut(self).bytes_available() == 0 {
                if !self.submit_and_get_bitstream_buffer(total_size - data_offset) {
                    return false;
                }
                buffer_offset = 0;
                bytes_submitted = 0;
            }

            let data_bytes_submitted = bitstream_buffer_mut(self).write(&bitstream[data_offset..]);
            bytes_submitted += data_bytes_submitted as u32;
            data_offset += data_bytes_submitted;

            let contains_end = data_offset == bitstream.len();
            let slice_info = DxvaSliceShort {
                bs_nal_unit_data_location: buffer_offset,
                slice_bytes_in_buffer: bytes_submitted,
                w_bad_slice_chopping: (if contains_start { 0 } else { 2 })
                    | (if contains_end { 0 } else { 1 }),
            };
            self.state_mut()
                .slice_info_bytes
                .extend_from_slice(&slice_info.to_bytes());
        }
        true
    }
}

/// The bitstream buffer of `state`. The callers of this function have set the
/// buffer first, so it is never missing.
fn bitstream_buffer_mut<W: D3DVideoDecoderWrapper + ?Sized>(
    wrapper: &mut W,
) -> &mut ScopedSequenceD3DInputBuffer<'static> {
    match wrapper.state_mut().bitstream_buffer.as_mut() {
        Some(buffer) => buffer,
        None => unreachable!("the bitstream buffer is set before it is used"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxva_slice_short_is_twelve_bytes_little_endian() {
        let slice = DxvaSliceShort {
            bs_nal_unit_data_location: 0x0102_0304,
            slice_bytes_in_buffer: 0x0a0b_0c0d,
            w_bad_slice_chopping: 3,
        };
        assert_eq!(
            slice.to_bytes(),
            [0x04, 0x03, 0x02, 0x01, 0x0d, 0x0c, 0x0b, 0x0a, 0x03, 0x00, 0x00, 0x00]
        );
        assert_eq!(DxvaSliceShort::SIZE, 12);
    }
}
