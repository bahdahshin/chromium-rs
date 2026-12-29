// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/offloading_video_decoder.h` and
//! `media/filters/offloading_video_decoder.cc`, in part.
//!
//! The Rust port has the [`OffloadableVideoDecoder`] trait, the
//! [`CancellationHelper`], and the constructor and type of
//! [`OffloadingVideoDecoder`]. The offloading itself, the `VideoDecoder` methods
//! of [`OffloadingVideoDecoder`], are not ported: see the crate documentation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use media_base_s3::video_codecs::VideoCodec;
use media_base_s5::decoder::VideoDecoderType;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s8::video_decoder::{DecodeCb, VideoDecoder};

/// `OffloadableVideoDecoder::OffloadState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffloadState {
    /// The decoder is used with [`OffloadingVideoDecoder`], and the callbacks
    /// given to the `VideoDecoder` methods are not bound to the current loop.
    Offloaded,
    /// The decoder is used as a normal `VideoDecoder`: callbacks are always
    /// asynchronous.
    Normal,
}

/// `OffloadableVideoDecoder`: a decoder whose `reset` and `decode` run
/// synchronously, so that they can be serialized on the offloading sequence.
pub trait OffloadableVideoDecoder: VideoDecoder {
    /// Called by the offloading wrapper when it closes the decoder and switches
    /// task runners. Called on the task runner that `initialize` was called on.
    /// When it returns, the decoder can be initialized on another thread.
    fn detach(&mut self);
}

/// `CancellationHelper`: manages cancellation of `Decode()` after `Reset()`.
/// The C++ class is destructed on the offloading sequence; the Rust value is
/// dropped where its owner is dropped.
pub struct CancellationHelper {
    /// Replaced by `reset`, so that the decodes queued before a reset are
    /// aborted and the decodes after it are not.
    cancellation_flag: Arc<AtomicBool>,
    decoder: Box<dyn OffloadableVideoDecoder>,
}

impl CancellationHelper {
    /// `CancellationHelper::CancellationHelper`.
    pub fn new(decoder: Box<dyn OffloadableVideoDecoder>) -> Self {
        Self {
            cancellation_flag: Arc::new(AtomicBool::new(false)),
            decoder,
        }
    }

    /// `CancellationHelper::Cancel`: sets the flag of the current cancellation
    /// generation.
    pub fn cancel(&self) {
        self.cancellation_flag.store(true, Ordering::SeqCst);
    }

    /// `CancellationHelper::Decode`: runs `decode_cb` with `kAborted` when the
    /// flag is set, and otherwise decodes `buffer` with the wrapped decoder.
    pub fn decode(&mut self, buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
        if self.cancellation_flag.load(Ordering::SeqCst) {
            decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Aborted));
            return;
        }

        self.decoder.decode(buffer, decode_cb);
    }

    /// `CancellationHelper::Reset`. The wrapped decoder's `Reset` is
    /// synchronous, so its own callback is a no-op, as in C++. The flag is
    /// replaced before `reset_cb` runs, so that a reset issued by `reset_cb`
    /// does not see the old flag.
    pub fn reset(&mut self, reset_cb: Box<dyn FnOnce()>) {
        self.decoder.reset(Box::new(|| {}));
        self.cancellation_flag = Arc::new(AtomicBool::new(false));
        reset_cb();
    }

    /// `CancellationHelper::decoder`: the wrapped decoder.
    pub fn decoder(&self) -> &dyn OffloadableVideoDecoder {
        self.decoder.as_ref()
    }
}

/// `OffloadingVideoDecoder`: wraps an [`OffloadableVideoDecoder`] and runs it
/// on another task pool when the stream is large enough.
///
/// Only the state that the constructor sets and the decoder type are ported.
/// The `VideoDecoder` methods are not, because they run the decoder on the
/// offloading sequence, and that needs the decoder and its frames to move to
/// another thread. The Rust [`VideoDecoder`] uses `Rc` for its callbacks and
/// frames, and the task queue of `chromium-base` runs on one thread only.
pub struct OffloadingVideoDecoder {
    /// Coded widths at or above this value are offloaded.
    min_offloading_width: i32,
    /// Codecs that can be offloaded.
    supported_codecs: Vec<VideoCodec>,
    /// The wrapped decoder, with the cancellation state.
    helper: Box<CancellationHelper>,
}

impl OffloadingVideoDecoder {
    /// `OffloadingVideoDecoder::OffloadingVideoDecoder`: offloads `decoder` for
    /// the configurations of `initialize` with a coded width of at least
    /// `min_offloading_width` and a codec in `supported_codecs`.
    pub fn new(
        min_offloading_width: i32,
        supported_codecs: Vec<VideoCodec>,
        decoder: Box<dyn OffloadableVideoDecoder>,
    ) -> Self {
        Self {
            min_offloading_width,
            supported_codecs,
            helper: Box::new(CancellationHelper::new(decoder)),
        }
    }

    /// `OffloadingVideoDecoder::GetDecoderType`: the type of the wrapped
    /// decoder, which is a static value.
    pub fn get_decoder_type(&self) -> VideoDecoderType {
        self.helper.decoder().get_decoder_type()
    }

    /// The configured minimum width for offloading.
    pub fn min_offloading_width(&self) -> i32 {
        self.min_offloading_width
    }

    /// The codecs that can be offloaded.
    pub fn supported_codecs(&self) -> &[VideoCodec] {
        &self.supported_codecs
    }

    /// The cancellation helper of the wrapped decoder.
    pub fn helper(&self) -> &CancellationHelper {
        &self.helper
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_base_s2::waiting::WaitingCb;
    use media_base_s5::decoder::Decoder;
    use media_base_s5::decoder_buffer::DecoderBuffer;
    use media_base_s5::video_decoder_config::VideoDecoderConfig;
    use media_base_s6::audio_decoder::CdmContext;
    use media_base_s6::decoder_status::DecoderStatusCodes;
    use media_base_s8::video_decoder::{InitCb, OutputCb};
    use std::cell::Cell;
    use std::rc::Rc;

    /// A decoder that counts its decodes and resets, and completes each decode
    /// with `kOk`.
    struct CountingDecoder {
        decodes: Rc<Cell<u32>>,
        resets: Rc<Cell<u32>>,
    }

    impl Decoder for CountingDecoder {}

    impl VideoDecoder for CountingDecoder {
        fn initialize(
            &mut self,
            _config: &VideoDecoderConfig,
            _low_delay: bool,
            _cdm_context: Option<&dyn CdmContext>,
            _init_cb: InitCb,
            _output_cb: OutputCb,
            _waiting_cb: WaitingCb,
        ) {
            panic!("initialize is not used by the cancellation tests");
        }

        fn decode(&mut self, _buffer: Arc<DecoderBuffer>, decode_cb: DecodeCb) {
            self.decodes.set(self.decodes.get() + 1);
            decode_cb(DecoderStatus::from_code(DecoderStatusCodes::Ok));
        }

        fn reset(&mut self, closure: Box<dyn FnOnce()>) {
            self.resets.set(self.resets.get() + 1);
            closure();
        }

        fn get_decoder_type(&self) -> VideoDecoderType {
            VideoDecoderType::Testing
        }
    }

    impl OffloadableVideoDecoder for CountingDecoder {
        fn detach(&mut self) {}
    }

    // The decode interface takes an Arc, as the port of VideoDecoder does.
    #[allow(clippy::arc_with_non_send_sync)]
    fn eos() -> Arc<DecoderBuffer> {
        Arc::new(DecoderBuffer::create_eos_buffer(None))
    }

    /// A decode callback that records the status it gets.
    fn recording_cb(status: Rc<Cell<Option<DecoderStatusCodes>>>) -> DecodeCb {
        Box::new(move |result: DecoderStatus| status.set(result.code()))
    }

    #[test]
    fn cancelled_decode_is_aborted_without_reaching_the_decoder() {
        let decodes = Rc::new(Cell::new(0));
        let resets = Rc::new(Cell::new(0));
        let mut helper = CancellationHelper::new(Box::new(CountingDecoder {
            decodes: Rc::clone(&decodes),
            resets: Rc::clone(&resets),
        }));

        let status = Rc::new(Cell::new(None));
        helper.decode(eos(), recording_cb(Rc::clone(&status)));
        assert_eq!(status.get(), Some(DecoderStatusCodes::Ok));
        assert_eq!(decodes.get(), 1);

        helper.cancel();
        helper.decode(eos(), recording_cb(Rc::clone(&status)));
        assert_eq!(status.get(), Some(DecoderStatusCodes::Aborted));
        assert_eq!(decodes.get(), 1);
    }

    #[test]
    fn reset_runs_the_closure_and_starts_a_new_generation() {
        let decodes = Rc::new(Cell::new(0));
        let resets = Rc::new(Cell::new(0));
        let mut helper = CancellationHelper::new(Box::new(CountingDecoder {
            decodes: Rc::clone(&decodes),
            resets: Rc::clone(&resets),
        }));

        helper.cancel();
        let ran = Rc::new(Cell::new(false));
        let ran_in_closure = Rc::clone(&ran);
        helper.reset(Box::new(move || ran_in_closure.set(true)));
        assert!(ran.get());
        assert_eq!(resets.get(), 1);

        // Decodes after the reset are not cancelled by the earlier cancel.
        let status = Rc::new(Cell::new(None));
        helper.decode(eos(), recording_cb(Rc::clone(&status)));
        assert_eq!(status.get(), Some(DecoderStatusCodes::Ok));
        assert_eq!(decodes.get(), 1);
        assert_eq!(
            helper.decoder().get_decoder_type(),
            VideoDecoderType::Testing
        );
    }
}
