// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/dav2d_video_decoder.h` and
//! `media/filters/dav2d_video_decoder.cc`: the codec of the dav2d decoder.
//!
//! The decoder class is `DavXdVideoDecoderBase` with this codec. The base
//! class is not in a crate this crate can use, so the codec takes the calls
//! it makes on the base as [`DavXdBase`], and the calls to the dav2d library
//! as [`Dav2dLibrary`]. The library is third-party C code, and its binding is
//! not in this crate.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use media_base_s1::limits::MAX_CANVAS;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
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

/// The settings that `dav2d_open` gets, after `dav2d_default_settings`. The
/// fields that the C++ does not set keep the values of the library, so they
/// are not here.
#[derive(Clone)]
pub struct Dav2dSettings {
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

/// The calls to the dav2d library that the decoder makes.
///
/// A binding wraps `dav2d_open`, `dav2d_close`, `dav2d_flush`,
/// `dav2d_send_data`, `dav2d_get_picture` and the picture type. The
/// allocation callback calls [`alloc_picture`] and the release callback calls
/// [`CodecPicture::release_custom_picture`]. The binding also routes the log
/// messages of the library to the media log.
pub trait Dav2dLibrary {
    /// `Dav2dContext`.
    type Context;
    /// `Dav2dPicture`.
    type Picture: CodecPicture;

    /// `DAV2D_PICTURE_ALIGNMENT`, which the allocation callback uses.
    const PICTURE_ALIGNMENT: usize;

    /// `dav2d_open`. Returns the library error code on failure.
    fn open(&mut self, settings: &Dav2dSettings) -> Result<Self::Context, i32>;

    /// `dav2d_flush`.
    fn flush(&mut self, context: &mut Self::Context);

    /// `dav2d_send_data`. `None` is the end of stream, which the C++ code
    /// sends as a null packet. Otherwise this takes the bytes of `data` that
    /// the library accepts, and advances its `offset`.
    fn send_data(
        &mut self,
        context: &mut Self::Context,
        data: Option<&mut CodecInput>,
    ) -> SendResult;

    /// `dav2d_get_picture`.
    fn get_picture(&mut self, context: &mut Self::Context) -> GetPictureResult<Self::Picture>;

    /// `dav2d_data_wrap`: the input of the library for `buffer`. Returns the
    /// library error code on failure.
    fn data_wrap(&mut self, buffer: Rc<DecoderBuffer>) -> Result<CodecInput, i32> {
        Ok(CodecInput::new(buffer))
    }

    /// `dav2d_close`. The default drops the context, so a binding whose
    /// context closes itself on drop does not need to override it.
    fn close(&mut self, context: Self::Context) {
        drop(context);
    }

    /// `dav2d_data_unref`: releases the input and its reference to the buffer.
    /// The default drops the input.
    fn data_unref(&mut self, data: CodecInput) {
        drop(data);
    }

    /// `dav2d_picture_unref`: releases the picture. As in C++, this calls the
    /// release callback of the picture's memory, which the default does.
    fn picture_unref(&mut self, mut picture: Self::Picture) {
        picture.release_custom_picture();
    }
}

/// `Dav2dVideoDecoder`'s codec: the state and the calls of dav2d.
pub struct Dav2dCodec<L: Dav2dLibrary> {
    library: L,
    /// `dav2d_decoder_`: null before Initialize() and after CloseCodec().
    context: Option<L::Context>,
    /// `extra_data_sent_`: whether the extra data of the configuration was
    /// sent.
    extra_data_sent: bool,
    /// `pts_queue_`: the timestamps of the input, smallest first. A workaround
    /// for libdav2d failing to propagate `pic.m.timestamp` on output.
    pts_queue: BinaryHeap<Reverse<TimeDelta>>,
}

impl<L: Dav2dLibrary> Dav2dCodec<L> {
    /// Makes a codec without an open context.
    pub fn new(library: L) -> Self {
        Self {
            library,
            context: None,
            extra_data_sent: false,
            pts_queue: BinaryHeap::new(),
        }
    }

    /// `GetDecoderType()`.
    pub fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Dav2d
    }

    /// `GetSupportedCodec()`.
    pub fn get_supported_codec(&self) -> VideoCodec {
        VideoCodec::AV2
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
        let settings = Dav2dSettings {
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
                self.extra_data_sent = false;
                DecoderStatus::from_code(DecoderStatusCodes::Ok)
            }
            Err(res) => DecoderStatus::from_code_with_message(
                DecoderStatusCodes::FailedToCreateDecoder,
                "dav2d_open() failed",
            )
            .with_data("error_code", res),
        }
    }

    /// `CloseCodec()`: the context is closed through the library, and the state
    /// of the input is reset.
    pub fn close_codec(&mut self) {
        if let Some(context) = self.context.take() {
            self.library.close(context);
        }
        self.extra_data_sent = false;
        self.pts_queue.clear();
    }

    /// `FlushCodec()`.
    pub fn flush_codec(&mut self) {
        if let Some(context) = self.context.as_mut() {
            self.library.flush(context);
        }
        self.extra_data_sent = false;
        self.pts_queue.clear();
    }

    /// Sends the extra data of the configuration. Returns false when the
    /// library fails, and the decoder then fails too.
    fn send_extra_data<B: DavXdBase>(
        library: &mut L,
        context: &mut L::Context,
        base: &mut B,
        extra_data: Rc<DecoderBuffer>,
    ) -> bool {
        let mut wrapped = match library.data_wrap(extra_data) {
            Ok(wrapped) => wrapped,
            Err(res) => {
                if res == -ENOMEM {
                    base.set_error_status(DecoderStatusCodes::OutOfMemory);
                }
                media_base_s6::media_log!(
                    Error,
                    base.media_log(),
                    "dav2d_data_wrap() failed on extra_data with error {res}"
                );
                return false;
            }
        };
        // The library takes the extra data once. Only an error is reported.
        let mut ok = true;
        if wrapped.remaining() > 0 {
            if let SendResult::Error(send_res) = library.send_data(context, Some(&mut wrapped)) {
                media_base_s6::media_log!(
                    Error,
                    base.media_log(),
                    "dav2d_send_data() failed on extra_data with error {send_res}"
                );
                ok = false;
            }
        }
        library.data_unref(wrapped);
        ok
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

        // The extra data of the configuration goes first, once.
        if !self.extra_data_sent {
            self.extra_data_sent = true;
            let extra_data = base.extra_data();
            if !extra_data.is_empty() {
                let extra_data = Rc::new(DecoderBuffer::copy_from(extra_data));
                if !Self::send_extra_data(&mut self.library, context, base, extra_data) {
                    return false;
                }
            }
        }

        if !buffer.end_of_stream() {
            base.record_buffer_metadata(&buffer);
            match self.library.data_wrap(Rc::clone(&buffer)) {
                Ok(mut wrapped) => {
                    wrapped.timestamp_micros = buffer.timestamp().in_micros();
                    if buffer.timestamp() != NO_TIMESTAMP {
                        self.pts_queue.push(Reverse(buffer.timestamp()));
                    }
                    *input = Some(wrapped);
                }
                Err(res) => {
                    if res == -ENOMEM {
                        base.set_error_status(DecoderStatusCodes::OutOfMemory);
                    }
                    media_base_s6::media_log!(
                        Error,
                        base.media_log(),
                        "dav2d_data_wrap() failed with error {res}"
                    );
                    return false;
                }
            }
        }

        // The packet must be taken by dav2d_send_data() before this returns. At
        // end of stream the library gets a null packet, which flushes it.
        let mut send_data_completed = buffer.end_of_stream();
        if buffer.end_of_stream() {
            let _ = self.library.send_data(context, None);
        }
        while input.as_ref().is_none_or(|data| data.remaining() > 0) {
            if let Some(data) = input.as_mut() {
                match self.library.send_data(context, Some(data)) {
                    SendResult::Error(res) => {
                        media_base_s6::media_log!(
                            Error,
                            base.media_log(),
                            "dav2d_send_data() failed with error {res}"
                        );
                        return false;
                    }
                    SendResult::Ok => send_data_completed = true,
                    // Even if dav2d_send_data() returned EAGAIN, try dav2d_get_picture().
                    SendResult::Again => {}
                }
            }

            let mut picture = match self.library.get_picture(context) {
                GetPictureResult::Picture(picture) => picture,
                GetPictureResult::Error(res) => {
                    media_base_s6::media_log!(
                        Error,
                        base.media_log(),
                        "dav2d_get_picture() failed with error {res}"
                    );
                    return false;
                }
                GetPictureResult::Again | GetPictureResult::Eof => {
                    // End of stream and no frames remain to drain.
                    if input.is_none() {
                        debug_assert!(send_data_completed);
                        return true;
                    }
                    continue;
                }
            };

            if picture.timestamp_micros() == i64::MIN {
                // The library did not keep the timestamp: use the oldest input.
                let Some(Reverse(oldest)) = self.pts_queue.pop() else {
                    media_base_s6::media_log!(
                        Error,
                        base.media_log(),
                        "dav2d_get_picture() produced a frame with no timestamp."
                    );
                    self.library.picture_unref(picture);
                    return false;
                };
                picture.set_timestamp_micros(oldest.in_micros());
            } else {
                let pic_timestamp = TimeDelta::from_micros(picture.timestamp_micros());
                while self
                    .pts_queue
                    .peek()
                    .is_some_and(|Reverse(queued)| *queued <= pic_timestamp)
                {
                    self.pts_queue.pop();
                }
            }

            // The color space of a picture comes from its color description.
            // Without one it is the default color space.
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

        debug_assert!(send_data_completed);
        true
    }
}

/// The C++ `~Dav2dVideoDecoder` calls `CloseDecoder()`, which closes the
/// context. The context is closed here when the codec is dropped.
impl<L: Dav2dLibrary> Drop for Dav2dCodec<L> {
    fn drop(&mut self) {
        self.close_codec();
    }
}

/// `Dav2dVideoDecoder::AllocPicture`: the allocation callback. The binding
/// calls it with the picture and the pool of [`Dav2dSettings`], and with
/// [`Dav2dLibrary::PICTURE_ALIGNMENT`].
pub fn alloc_picture<P: CodecPicture>(
    p: &mut P,
    frame_pool: Option<&Arc<FrameBufferPool>>,
    alignment: usize,
) -> i32 {
    alloc_picture_for_layout(p, alignment, frame_pool)
}
