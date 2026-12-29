// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/dav1d_video_decoder.h` and
//! `media/filters/dav1d_video_decoder.cc`: the codec of the dav1d decoder.
//!
//! The decoder class is `DavXdVideoDecoderBase` with this codec. The base
//! class is not in a crate this crate can use, so the codec takes the calls
//! it makes on the base as [`DavXdBase`], and the calls to the dav1d library
//! as [`Dav1dLibrary`]. The library is third-party C code, and its binding is
//! not in this crate.
//!
//! The context is closed when the codec is dropped, which the C++ destructor
//! does through `CloseDecoder()`. The binding of [`Dav1dLibrary`] closes the
//! context in its `Drop`.

use std::rc::Rc;
use std::sync::Arc;

use media_base_s1::limits::MAX_CANVAS;
use media_base_s10::frame_buffer_pool::FrameBufferPool;
use media_base_s3::video_codecs::VideoCodec;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};

use crate::dav_common::{
    alloc_picture_for_layout, CodecInput, CodecPicture, DavXdBase, GetPictureResult, SendResult,
    ENOMEM,
};

/// The settings that `dav1d_open` gets, after `dav1d_default_settings`. The
/// fields that the C++ does not set keep the values of the library, so they
/// are not here.
#[derive(Clone)]
pub struct Dav1dSettings {
    /// `n_threads`.
    pub n_threads: i32,
    /// `max_frame_delay`: `Some(1)` in low delay mode. `None` keeps the value of
    /// the library.
    pub max_frame_delay: Option<i32>,
    /// `all_layers`: always false, so that only the highest spatial layer is
    /// output.
    pub all_layers: bool,
    /// `frame_size_limit`: `limits::kMaxCanvas`.
    pub frame_size_limit: i32,
    /// `allocator.cookie`: the pool that the allocation callback takes picture
    /// memory from.
    pub frame_pool: Option<Arc<FrameBufferPool>>,
}

/// The calls to the dav1d library that the decoder makes.
///
/// A binding wraps `dav1d_open`, `dav1d_close`, `dav1d_flush`,
/// `dav1d_send_data`, `dav1d_get_picture` and the picture type. The
/// allocation callback calls [`alloc_picture`] and the release callback calls
/// [`CodecPicture::release_custom_picture`]. The binding also routes the log
/// messages of the library to the media log.
pub trait Dav1dLibrary {
    /// `Dav1dContext`.
    type Context;
    /// `Dav1dPicture`.
    type Picture: CodecPicture;

    /// `DAV1D_PICTURE_ALIGNMENT`, which the allocation callback uses.
    const PICTURE_ALIGNMENT: usize;

    /// `dav1d_open`. Returns the library error code on failure.
    fn open(&mut self, settings: &Dav1dSettings) -> Result<Self::Context, i32>;

    /// `dav1d_flush`.
    fn flush(&mut self, context: &mut Self::Context);

    /// `dav1d_send_data`. Takes the bytes of `data` that the library accepts,
    /// and advances its `offset`.
    fn send_data(&mut self, context: &mut Self::Context, data: &mut CodecInput) -> SendResult;

    /// `dav1d_get_picture`.
    fn get_picture(&mut self, context: &mut Self::Context) -> GetPictureResult<Self::Picture>;

    /// `dav1d_data_wrap`: the input of the library for `buffer`. Returns the
    /// library error code on failure.
    fn data_wrap(&mut self, buffer: Rc<DecoderBuffer>) -> Result<CodecInput, i32> {
        Ok(CodecInput::new(buffer))
    }

    /// `dav1d_close`. The default drops the context, so a binding whose
    /// context closes itself on drop does not need to override it.
    fn close(&mut self, context: Self::Context) {
        drop(context);
    }

    /// `dav1d_data_unref`: releases the input and its reference to the buffer.
    /// The default drops the input.
    fn data_unref(&mut self, data: CodecInput) {
        drop(data);
    }

    /// `dav1d_picture_unref`: releases the picture. As in C++, this calls the
    /// release callback of the picture's memory, which the default does.
    fn picture_unref(&mut self, mut picture: Self::Picture) {
        picture.release_custom_picture();
    }
}

/// `Dav1dVideoDecoder`'s codec: the state and the calls of dav1d.
pub struct Dav1dCodec<L: Dav1dLibrary> {
    library: L,
    /// `dav1d_decoder_`: null before Initialize() and after CloseCodec().
    context: Option<L::Context>,
}

impl<L: Dav1dLibrary> Dav1dCodec<L> {
    /// Makes a codec without an open context.
    pub fn new(library: L) -> Self {
        Self {
            library,
            context: None,
        }
    }

    /// `GetDecoderType()`.
    pub fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Dav1d
    }

    /// `GetSupportedCodec()`.
    pub fn get_supported_codec(&self) -> VideoCodec {
        VideoCodec::AV1
    }

    /// `OpenDecoder(low_delay, n_threads)`.
    pub fn open_decoder<B: DavXdBase>(
        &mut self,
        base: &B,
        low_delay: bool,
        n_threads: i32,
    ) -> DecoderStatus {
        // Only one frame thread in low delay mode, since otherwise at least two
        // buffers are needed before the first frame can be output.
        let settings = Dav1dSettings {
            n_threads,
            max_frame_delay: if low_delay { Some(1) } else { None },
            all_layers: false,
            frame_size_limit: MAX_CANVAS,
            frame_pool: base.frame_pool().cloned(),
        };
        match self.library.open(&settings) {
            Ok(context) => {
                // `dav1d_decoder_.reset(decoder)` of the C++ code closes an old context.
                if let Some(old) = self.context.replace(context) {
                    self.library.close(old);
                }
                DecoderStatus::from_code(DecoderStatusCodes::Ok)
            }
            Err(res) => DecoderStatus::from_code_with_message(
                DecoderStatusCodes::FailedToCreateDecoder,
                "dav1d_open() failed",
            )
            .with_data("error_code", res),
        }
    }

    /// `CloseCodec()`: the context is closed through the library.
    pub fn close_codec(&mut self) {
        if let Some(context) = self.context.take() {
            self.library.close(context);
        }
    }

    /// `FlushCodec()`.
    pub fn flush_codec(&mut self) {
        if let Some(context) = self.context.as_mut() {
            self.library.flush(context);
        }
    }

    /// `DecodeBuffer(buffer)`. Returns false when the buffer fails to decode,
    /// and also when no context is open.
    pub fn decode_buffer<B: DavXdBase>(&mut self, base: &mut B, buffer: Rc<DecoderBuffer>) -> bool {
        let mut input: Option<CodecInput> = None;
        let ok = self.decode_buffer_with_input(base, buffer, &mut input);
        // The input is released on every return path, as the C++ unique_ptr does.
        if let Some(data) = input {
            self.library.data_unref(data);
        }
        ok
    }

    /// The body of [`decode_buffer`](Self::decode_buffer). The wrapped input
    /// is stored in `input`, so that the caller releases it.
    fn decode_buffer_with_input<B: DavXdBase>(
        &mut self,
        base: &mut B,
        buffer: Rc<DecoderBuffer>,
        input: &mut Option<CodecInput>,
    ) -> bool {
        let Some(context) = self.context.as_mut() else {
            return false;
        };

        if !buffer.end_of_stream() {
            base.record_buffer_metadata(&buffer);
            match self.library.data_wrap(Rc::clone(&buffer)) {
                Ok(mut wrapped) => {
                    wrapped.timestamp_micros = buffer.timestamp().in_micros();
                    *input = Some(wrapped);
                }
                Err(res) => {
                    if res == -ENOMEM {
                        base.set_error_status(DecoderStatusCodes::OutOfMemory);
                    }
                    media_base_s6::media_log!(
                        Error,
                        base.media_log(),
                        "dav1d_data_wrap() failed with error {res}"
                    );
                    return false;
                }
            }
        }

        // The packet must be taken by dav1d_send_data() before this returns. At
        // end of stream there is no packet to send.
        let mut send_data_completed = buffer.end_of_stream();
        while input.as_ref().is_none_or(|data| data.remaining() > 0) {
            if let Some(data) = input.as_mut() {
                match self.library.send_data(context, data) {
                    SendResult::Error(res) => {
                        media_base_s6::media_log!(
                            Error,
                            base.media_log(),
                            "dav1d_send_data() failed with error {res}"
                        );
                        return false;
                    }
                    SendResult::Ok => send_data_completed = true,
                    // Even if dav1d_send_data() returned EAGAIN, try dav1d_get_picture().
                    SendResult::Again => {}
                }
            }

            match self.library.get_picture(context) {
                GetPictureResult::Error(res) => {
                    media_base_s6::media_log!(
                        Error,
                        base.media_log(),
                        "dav1d_get_picture() failed with error {res}"
                    );
                    return false;
                }
                // dav1d does not report an end of stream: the binding returns
                // `Again` for it, as the C++ does for EAGAIN.
                GetPictureResult::Again | GetPictureResult::Eof => {
                    // End of stream and no frames remain to drain.
                    if input.is_none() {
                        debug_assert!(send_data_completed);
                        return true;
                    }
                }
                GetPictureResult::Picture(picture) => {
                    // The color space of an AV1 picture comes from its sequence
                    // header. Without one it is the default color space.
                    let color_space = picture
                        .color_description()
                        .map(|description| description.to_video_color_space())
                        .unwrap_or_else(VideoColorSpace::default);
                    let output_ok = base.output_decoded_picture(&picture, &color_space);
                    self.library.picture_unref(picture);
                    if !output_ok {
                        return false;
                    }
                }
            }
        }

        debug_assert!(send_data_completed);
        true
    }
}

/// The C++ `~Dav1dVideoDecoder` calls `CloseDecoder()`, which closes the
/// context. The context is closed here when the codec is dropped.
impl<L: Dav1dLibrary> Drop for Dav1dCodec<L> {
    fn drop(&mut self) {
        self.close_codec();
    }
}

/// `Dav1dVideoDecoder::AllocPicture`: the allocation callback. The binding
/// calls it with the picture and the pool of [`Dav1dSettings`], and with
/// [`Dav1dLibrary::PICTURE_ALIGNMENT`].
pub fn alloc_picture<P: CodecPicture>(
    p: &mut P,
    frame_pool: Option<&Arc<FrameBufferPool>>,
    alignment: usize,
) -> i32 {
    alloc_picture_for_layout(p, alignment, frame_pool)
}
