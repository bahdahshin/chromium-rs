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

use std::sync::Arc;

use chromium_base::command_line::CommandLine;
use chromium_base::task::TaskQueue;
use media_base_s1::limits::MAX_CANVAS;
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
    DavXdCodec, DavXdVideoDecoder, DavXdVideoDecoderBase,
};
use media_filters_s3::offloading_video_decoder::{
    OffloadState, OffloadableVideoDecoder, OffloadingVideoDecoder,
};
use ui_gfx_s5::hdr_metadata::SkHdrAgtmParser;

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
    fn data_wrap(&mut self, buffer: Arc<DecoderBuffer>) -> Result<CodecInput, i32> {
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

        if !buffer.end_of_stream() {
            base.record_buffer_metadata(&buffer);
            match self.library.data_wrap(Arc::clone(&buffer)) {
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

impl<L: Dav1dLibrary> DavXdCodec for Dav1dCodec<L> {
    fn get_decoder_type(&self) -> VideoDecoderType {
        Dav1dCodec::get_decoder_type(self)
    }

    fn get_supported_codec(&self) -> VideoCodec {
        Dav1dCodec::get_supported_codec(self)
    }

    fn open_decoder(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        low_delay: bool,
        n_threads: i32,
    ) -> DecoderStatus {
        Dav1dCodec::open_decoder(self, &*base, low_delay, n_threads)
    }

    fn close_codec(&mut self) {
        Dav1dCodec::close_codec(self)
    }

    fn flush_codec(&mut self) {
        Dav1dCodec::flush_codec(self)
    }

    fn decode_buffer(
        &mut self,
        base: &mut DavXdVideoDecoderBase,
        buffer: Arc<DecoderBuffer>,
    ) -> bool {
        Dav1dCodec::decode_buffer(self, base, buffer)
    }
}

/// `Dav1dVideoDecoder`: the dav1d decoder, which is the base class
/// `DavXdVideoDecoderBase` with a [`Dav1dCodec`].
///
/// The C++ destructor calls `CloseDecoder()` before the base class is
/// destroyed, and so does the drop here.
pub struct Dav1dVideoDecoder<L: Dav1dLibrary> {
    decoder: DavXdVideoDecoder<Dav1dCodec<L>>,
}

impl<L: Dav1dLibrary> Dav1dVideoDecoder<L> {
    /// `Dav1dVideoDecoder(media_log, offload_state)`. The other arguments are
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
            decoder: DavXdVideoDecoder::new(base, Dav1dCodec::new(library)),
        }
    }

    /// The base class.
    pub fn base(&self) -> &DavXdVideoDecoderBase {
        self.decoder.base()
    }
}

impl<L: Dav1dLibrary> Decoder for Dav1dVideoDecoder<L> {
    fn is_platform_decoder(&self) -> bool {
        self.decoder.is_platform_decoder()
    }

    fn supports_decryption(&self) -> bool {
        self.decoder.supports_decryption()
    }
}

impl<L: Dav1dLibrary> VideoDecoder for Dav1dVideoDecoder<L> {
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

impl<L: Dav1dLibrary> OffloadableVideoDecoder for Dav1dVideoDecoder<L> {
    fn detach(&mut self) {
        self.decoder.detach()
    }
}

/// `Dav1dVideoDecoder::~Dav1dVideoDecoder`: closes the decoder.
impl<L: Dav1dLibrary> Drop for Dav1dVideoDecoder<L> {
    fn drop(&mut self) {
        self.decoder.close_decoder();
    }
}

/// `OffloadingDav1dVideoDecoder`: the helper that makes an
/// [`OffloadingVideoDecoder`] for AV1 content, with a [`Dav1dVideoDecoder`] in
/// the offloaded state. Its minimum width is 0 and its codecs are AV1 only, as
/// in the C++ constructor.
pub struct OffloadingDav1dVideoDecoder;

impl OffloadingDav1dVideoDecoder {
    /// The C++ class is an `OffloadingVideoDecoder`, and its constructor gives that
    /// type, so the result is not `Self`.
    /// `OffloadingDav1dVideoDecoder(media_log)`, with the arguments that
    /// [`Dav1dVideoDecoder::new`] takes after the offload state.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<L: Dav1dLibrary + 'static>(
        media_log: Box<MediaLog>,
        task_queue: TaskQueue,
        agtm_parser: Box<dyn SkHdrAgtmParser>,
        parse_old_syntax: bool,
        command_line: CommandLine,
        library: L,
    ) -> OffloadingVideoDecoder {
        let decoder = Dav1dVideoDecoder::new(
            media_log,
            OffloadState::Offloaded,
            task_queue,
            agtm_parser,
            parse_old_syntax,
            command_line,
            library,
        );
        OffloadingVideoDecoder::new(0, vec![VideoCodec::AV1], Box::new(decoder))
    }
}

#[cfg(test)]
mod tests;
