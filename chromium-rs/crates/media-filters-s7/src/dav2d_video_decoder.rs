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
use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use media_base_s1::limits::MAX_CANVAS;
use media_base_s1::timestamp_constants::NO_TIMESTAMP;
use media_base_s10::frame_buffer_pool::FrameBufferPool;
use media_base_s2::waiting::WaitingCb;
use media_base_s3::video_codecs::VideoCodec;
use media_base_s4::video_color_space::VideoColorSpace;
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::audio_decoder::CdmContext;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s8::video_decoder::{DecodeCb, InitCb, OutputCb, VideoDecoder};
use media_filters_s3::davxd_video_decoder_base::{
    DavXdCodec, DavXdPicture, DavXdVideoDecoder, DavXdVideoDecoderBase,
};
use media_filters_s3::offloading_video_decoder::{
    OffloadState, OffloadableVideoDecoder, OffloadingVideoDecoder,
};
use ui_gfx_s5::hdr_metadata::SkHdrAgtmParser;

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
    fn data_wrap(&mut self, buffer: Arc<DecoderBuffer>) -> Result<CodecInput, i32> {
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
        extra_data: Arc<DecoderBuffer>,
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
    pub fn decode_buffer<B: DavXdBase>(
        &mut self,
        base: &mut B,
        buffer: Arc<DecoderBuffer>,
    ) -> bool {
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
        buffer: Arc<DecoderBuffer>,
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
                #[allow(clippy::arc_with_non_send_sync)]
                let extra_data = Arc::new(DecoderBuffer::copy_from(extra_data));
                if !Self::send_extra_data(&mut self.library, context, base, extra_data) {
                    return false;
                }
            }
        }

        if !buffer.end_of_stream() {
            base.record_buffer_metadata(&buffer);
            match self.library.data_wrap(Arc::clone(&buffer)) {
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

impl<L: Dav2dLibrary> DavXdCodec for Dav2dCodec<L> {
    fn get_decoder_type(&self) -> VideoDecoderType {
        Dav2dCodec::get_decoder_type(self)
    }

    fn get_supported_codec(&self) -> VideoCodec {
        Dav2dCodec::get_supported_codec(self)
    }

    fn open_decoder(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        low_delay: bool,
        n_threads: i32,
    ) -> DecoderStatus {
        Dav2dCodec::open_decoder(self, &*base, low_delay, n_threads)
    }

    fn close_codec(&mut self) {
        Dav2dCodec::close_codec(self)
    }

    fn flush_codec(&mut self) {
        Dav2dCodec::flush_codec(self)
    }

    fn decode_buffer(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        buffer: Arc<DecoderBuffer>,
    ) -> bool {
        Dav2dCodec::decode_buffer(self, base, buffer)
    }
}

/// `Dav2dVideoDecoder`: the dav2d decoder, which is the base class
/// `DavXdVideoDecoderBase` with a [`Dav2dCodec`].
///
/// The C++ destructor calls `CloseDecoder()` before the base class is
/// destroyed, and so does the drop here.
pub struct Dav2dVideoDecoder<L: Dav2dLibrary> {
    decoder: DavXdVideoDecoder<Dav2dCodec<L>>,
}

impl<L: Dav2dLibrary> Dav2dVideoDecoder<L> {
    /// `Dav2dVideoDecoder(media_log, offload_state)`. The other arguments are
    /// what the base class takes from the process: the queue for bound
    /// callbacks, the AGTM parser of Skia, the `kHdrAgtmParseOldSyntax`
    /// feature, the command line, and the library.
    pub fn new(
        media_log: Box<MediaLog>,
        offload_state: OffloadState,
        task_queue: TaskQueue,
        agtm_parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
        command_line: CommandLine,
        library: L,
    ) -> Self {
        let base = DavXdVideoDecoderBase::new(
            media_log,
            offload_state,
            task_queue,
            agtm_parser,
            parse_old_syntax,
            command_line,
        );
        Self {
            decoder: DavXdVideoDecoder::new(base, Dav2dCodec::new(library)),
        }
    }

    /// The base class.
    pub fn base(&self) -> &DavXdVideoDecoderBase {
        self.decoder.base()
    }
}

impl<L: Dav2dLibrary> Decoder for Dav2dVideoDecoder<L> {
    fn is_platform_decoder(&self) -> bool {
        self.decoder.is_platform_decoder()
    }

    fn supports_decryption(&self) -> bool {
        self.decoder.supports_decryption()
    }
}

impl<L: Dav2dLibrary> VideoDecoder for Dav2dVideoDecoder<L> {
    fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        low_delay: bool,
        cdm_context: Option<&dyn CdmContext>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    ) {
        self.decoder.initialize(
            config,
            low_delay,
            cdm_context,
            init_cb,
            output_cb,
            waiting_cb,
        )
    }

    fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        self.decoder.decode(buffer, decode_cb)
    }

    fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        self.decoder.reset(closure)
    }

    fn needs_bitstream_conversion(&self) -> bool {
        self.decoder.needs_bitstream_conversion()
    }

    fn can_read_without_stalling(&self) -> bool {
        self.decoder.can_read_without_stalling()
    }

    fn get_max_decode_requests(&self) -> i32 {
        self.decoder.get_max_decode_requests()
    }

    fn frames_hold_external_resources(&self) -> bool {
        self.decoder.frames_hold_external_resources()
    }

    fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoder::get_decoder_type(&self.decoder)
    }
}

impl<L: Dav2dLibrary> OffloadableVideoDecoder for Dav2dVideoDecoder<L> {
    fn detach(&mut self) {
        self.decoder.detach()
    }
}

/// `Dav2dVideoDecoder::~Dav2dVideoDecoder`: closes the decoder.
impl<L: Dav2dLibrary> Drop for Dav2dVideoDecoder<L> {
    fn drop(&mut self) {
        self.decoder.close_decoder();
    }
}

/// `OffloadingDav2dVideoDecoder`: the helper that makes an
/// [`OffloadingVideoDecoder`] for AV2 content, with a [`Dav2dVideoDecoder`] in
/// the offloaded state. Its minimum width is 0 and its codecs are AV2 only, as
/// in the C++ constructor.
pub struct OffloadingDav2dVideoDecoder;

impl OffloadingDav2dVideoDecoder {
    /// The C++ class is an `OffloadingVideoDecoder`, and its constructor gives that
    /// type, so the result is not `Self`.
    /// `OffloadingDav2dVideoDecoder(media_log)`, with the arguments that
    /// [`Dav2dVideoDecoder::new`] takes after the offload state.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<L: Dav2dLibrary + 'static>(
        media_log: Box<MediaLog>,
        task_queue: TaskQueue,
        agtm_parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
        command_line: CommandLine,
        library: L,
    ) -> OffloadingVideoDecoder {
        let decoder = Dav2dVideoDecoder::new(
            media_log,
            OffloadState::Offloaded,
            task_queue,
            agtm_parser,
            parse_old_syntax,
            command_line,
            library,
        );
        OffloadingVideoDecoder::new(0, vec![VideoCodec::AV2], Box::new(decoder))
    }
}

#[cfg(test)]
mod tests;
