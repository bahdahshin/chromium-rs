// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decrypting_video_decoder.h` and `.cc`.
//!
//! [`DecryptingVideoDecoder`] decrypts and decodes the buffers of an encrypted
//! video stream with a [`Decryptor`] of the CDM.
//!
//! ## Differences from the C++
//!
//! - The C++ class is a `VideoDecoder`. The `VideoDecoder` trait of
//!   `media-base-s8` takes a marker `CdmContext` with no methods, so the
//!   decoder could not reach the decryptor or the event registration through
//!   it. The methods here take the real CDM handle, so the class does not
//!   implement that trait.
//! - Callbacks that the C++ wraps with `BindPostTaskToCurrentDefault` are
//!   posted to the [`TaskQueue`]. The waiting callback is called directly, as
//!   in C++.
//! - The C++ sets the color space and the HDR metadata of each frame. A frame
//!   that another owner still shares cannot be changed here, so the decode fails
//!   with `Failed` and the decoder enters the decode-finished state.
//! - Tracing is left out. `GetTracingTrack` and the `TRACE_EVENT` calls are not
//!   ported. The `CompletePendingDecode` and `CompleteWaitingForDecryptionKey`
//!   functions keep their state checks only.
//! - `DVLOG` logging is left out.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::strings::hex_encode;
use chromium_base::task::TaskQueue;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{CdmEvent, EventCb};
use media_base_s10::decryptor::{DecryptorStatus, StreamType, VideoDecodeCb};
use media_base_s10::hdr_metadata_reordering_map::HdrMetadataReorderingMap;
use media_base_s2::waiting::{WaitingCb, WaitingReason};
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s5::decoder::{Decoder, VideoDecoderType};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{DecodeCb, InitCb, OutputCb};

use crate::decrypting_audio_decoder::{SharedCdmContext, SharedDecryptor};

/// The name of the decoder, `DecryptingVideoDecoder::kDecoderName`.
pub const DECODER_NAME: &str = "DecryptingVideoDecoder";

/// Writes `message` at `level` if there is a log.
fn log(media_log: Option<&MediaLog>, level: MediaLogMessageLevel, message: String) {
    if let Some(media_log) = media_log {
        media_log.add_message(level, message);
    }
}

/// Runs `task` on the queue, as `BindPostTaskToCurrentDefault` does.
fn post(queue: &TaskQueue, task: impl FnOnce() + 'static) {
    let _ = queue.post(task);
}

/// `DecryptingVideoDecoder::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Uninitialized,
    PendingDecoderInit,
    Idle,
    PendingDecode,
    WaitingForKey,
    DecodeFinished,
    Error,
}

/// The state that the callbacks of the decoder use.
struct Inner {
    task_runner: TaskQueue,
    media_log: Option<MediaLog>,
    state: State,
    init_cb: Option<InitCb>,
    output_cb: Option<OutputCb>,
    decode_cb: Option<DecodeCb>,
    reset_cb: Option<Box<dyn FnOnce()>>,
    waiting_cb: Option<WaitingCb>,
    config: VideoDecoderConfig,
    decryptor: Option<SharedDecryptor>,
    pending_buffer_to_decode: Option<Rc<DecoderBuffer>>,
    hdr_metadata_reordering_map: HdrMetadataReorderingMap,
    /// Set when a key is added while a decode is pending. If `NoKey` is then
    /// returned, decryption is tried again.
    key_added_while_decode_pending: bool,
    /// Once initialized with encryption support, if the stream changes to
    /// clear content, this decoder remains used.
    support_clear_content: bool,
    has_clear_lead: Option<bool>,
    switched_clear_to_encrypted: bool,
    /// Keeps the CDM event callback registered.
    event_cb_registration: Option<Box<dyn CallbackRegistration>>,
}

/// Posts `init_cb` with `status`, if the initialization callback is pending.
fn finish_init(inner: &mut Inner, status: DecoderStatus) {
    if let Some(init_cb) = inner.init_cb.take() {
        post(&inner.task_runner, move || init_cb(status));
    }
}

/// Posts `decode_cb` with `status`, if the decode callback is pending.
fn finish_decode(inner: &mut Inner, status: DecoderStatus) {
    if let Some(decode_cb) = inner.decode_cb.take() {
        post(&inner.task_runner, move || decode_cb(status));
    }
}

/// `DecryptingVideoDecoder::DoReset`.
fn do_reset(inner: &mut Inner) {
    debug_assert!(inner.init_cb.is_none());
    debug_assert!(inner.decode_cb.is_none());
    inner.hdr_metadata_reordering_map.clear();
    inner.state = State::Idle;
    if let Some(reset_cb) = inner.reset_cb.take() {
        post(&inner.task_runner, reset_cb);
    }
}

/// `DecryptingVideoDecoder`.
pub struct DecryptingVideoDecoder {
    inner: Rc<RefCell<Inner>>,
}

impl DecryptingVideoDecoder {
    /// Creates a decoder that posts its callbacks to `task_runner`, and logs to
    /// a clone of `media_log` (`MediaLog::CloneSafely`).
    pub fn new(task_runner: TaskQueue, media_log: Option<&MediaLog>) -> Self {
        let inner = Inner {
            task_runner,
            media_log: MediaLog::clone_safely(media_log),
            state: State::Uninitialized,
            init_cb: None,
            output_cb: None,
            decode_cb: None,
            reset_cb: None,
            waiting_cb: None,
            config: VideoDecoderConfig::default(),
            decryptor: None,
            pending_buffer_to_decode: None,
            hdr_metadata_reordering_map: HdrMetadataReorderingMap::new(),
            key_added_while_decode_pending: false,
            support_clear_content: false,
            has_clear_lead: None,
            switched_clear_to_encrypted: false,
            event_cb_registration: None,
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
        }
    }

    /// `GetDecoderType()`.
    pub fn get_decoder_type(&self) -> VideoDecoderType {
        VideoDecoderType::Decrypting
    }

    /// `HasClearLead()`: the stream started with clear buffers. Used by the tests.
    #[cfg(test)]
    fn has_clear_lead(&self) -> bool {
        self.inner.borrow().has_clear_lead.unwrap_or(false)
    }

    /// `Initialize(config, low_delay, cdm_context, init_cb, output_cb,
    /// waiting_cb)`. `low_delay` is not used by the C++ code.
    ///
    /// `cdm_context` is `None` for a stream without a CDM. `decryptor` is the
    /// decryptor of the CDM, which the C++ gets with `GetDecryptor()`. `None`
    /// means that the CDM has no decryptor.
    ///
    /// # Panics
    ///
    /// Panics if the configuration is not valid, or if a decode or a reset is
    /// pending (a `DCHECK`).
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
        &mut self,
        config: &VideoDecoderConfig,
        _low_delay: bool,
        cdm_context: Option<&SharedCdmContext>,
        decryptor: Option<SharedDecryptor>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    ) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(matches!(
            inner.state,
            State::Uninitialized | State::Idle | State::DecodeFinished
        ));
        debug_assert!(inner.decode_cb.is_none());
        debug_assert!(inner.reset_cb.is_none());
        debug_assert!(config.is_valid_config());

        inner.init_cb = Some(init_cb);

        let Some(cdm_context) = cdm_context else {
            // Once we have a CDM context, one should always be present.
            debug_assert!(!inner.support_clear_content);
            finish_init(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
            );
            return;
        };

        if !config.is_encrypted() && !inner.support_clear_content {
            finish_init(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
            );
            return;
        }

        // Once initialized with encryption support, the value is sticky, so
        // we'll use the decryptor for clear content as well.
        inner.support_clear_content = true;
        inner.output_cb = Some(output_cb);
        inner.config = config.clone();
        inner.waiting_cb = Some(waiting_cb);

        if inner.state == State::Uninitialized {
            let Some(decryptor) = decryptor else {
                finish_init(
                    &mut inner,
                    DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
                );
                return;
            };
            inner.decryptor = Some(decryptor);

            let weak = Rc::downgrade(&self.inner);
            let event_cb: EventCb = Rc::new(move |event| {
                if let Some(this) = weak.upgrade() {
                    on_cdm_context_event(&this, event);
                }
            });
            inner.event_cb_registration = cdm_context.borrow_mut().register_event_cb(event_cb);
        } else if let Some(decryptor) = inner.decryptor.clone() {
            // Reinitialization (i.e. upon a config change). The new config can
            // be encrypted or clear.
            decryptor
                .borrow_mut()
                .deinitialize_decoder(StreamType::Video);
        }

        inner.state = State::PendingDecoderInit;
        let decryptor = inner.decryptor.clone();
        let config = inner.config.clone();
        let queue = inner.task_runner.clone();
        drop(inner);

        let Some(decryptor) = decryptor else {
            return;
        };
        let weak: Weak<RefCell<Inner>> = Rc::downgrade(&self.inner);
        decryptor.borrow_mut().initialize_video_decoder(
            &config,
            Box::new(move |success| {
                post(&queue, move || {
                    if let Some(this) = weak.upgrade() {
                        finish_initialization(&this, success);
                    }
                });
            }),
        );
    }

    /// `Decode(buffer, decode_cb)`.
    ///
    /// # Panics
    ///
    /// Panics if another decode is pending (a `CHECK`).
    pub fn decode(&mut self, buffer: Rc<DecoderBuffer>, decode_cb: DecodeCb) {
        let decode_now = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(matches!(
                inner.state,
                State::Idle | State::DecodeFinished | State::Error
            ));
            assert!(
                inner.decode_cb.is_none(),
                "Overlapping decodes are not supported."
            );
            inner.decode_cb = Some(decode_cb);

            if inner.state == State::Error {
                finish_decode(
                    &mut inner,
                    DecoderStatus::from_code(DecoderStatusCodes::PlatformDecodeFailure),
                );
                return;
            }

            // Return empty frames if decoding has finished.
            if inner.state == State::DecodeFinished {
                finish_decode(&mut inner, DecoderStatus::from_code(DecoderStatusCodes::Ok));
                return;
            }

            // One time set of `has_clear_lead`.
            if inner.has_clear_lead.is_none() {
                inner.has_clear_lead =
                    Some(!buffer.end_of_stream() && buffer.decrypt_config().is_none());
            }

            // Although the stream may switch from clear to encrypted to clear
            // multiple times (e.g ad-insertions), only the first switch from
            // clear to encrypted is logged.
            let has_clear_lead = inner.has_clear_lead.unwrap_or(false);
            if has_clear_lead
                && !inner.switched_clear_to_encrypted
                && !buffer.end_of_stream()
                && buffer.is_encrypted()
            {
                log(
                    inner.media_log.as_ref(),
                    MediaLogMessageLevel::Info,
                    "video stream: First switch from clear to encrypted buffers.".to_owned(),
                );
                inner.switched_clear_to_encrypted = true;
            }

            inner.hdr_metadata_reordering_map.insert(&buffer);
            inner.pending_buffer_to_decode = Some(buffer);
            inner.state = State::PendingDecode;
            true
        };
        if decode_now {
            decode_pending_buffer(&self.inner);
        }
    }

    /// `Reset(closure)`.
    ///
    /// # Panics
    ///
    /// Panics if a reset or an initialization is pending (a `DCHECK`).
    pub fn reset(&mut self, closure: Box<dyn FnOnce()>) {
        let decryptor = {
            let mut inner = self.inner.borrow_mut();
            debug_assert!(matches!(
                inner.state,
                State::Idle
                    | State::PendingDecode
                    | State::WaitingForKey
                    | State::DecodeFinished
                    | State::Error
            ));
            debug_assert!(inner.init_cb.is_none());
            debug_assert!(inner.reset_cb.is_none());
            inner.reset_cb = Some(closure);
            inner.decryptor.clone()
        };
        if let Some(decryptor) = decryptor {
            decryptor.borrow_mut().reset_decoder(StreamType::Video);
        }

        let mut inner = self.inner.borrow_mut();
        // Reset() cannot complete if the decode callback is still pending.
        // Defer the resetting process in this case. The reset callback is fired
        // after the decode callback is fired - see decode_pending_buffer() and
        // deliver_frame().
        if inner.state == State::PendingDecode {
            debug_assert!(inner.decode_cb.is_some());
            return;
        }
        if inner.state == State::WaitingForKey {
            complete_waiting_for_decryption_key(&inner);
            debug_assert!(inner.decode_cb.is_some());
            inner.pending_buffer_to_decode = None;
            finish_decode(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::Aborted),
            );
        }
        debug_assert!(inner.decode_cb.is_none());
        do_reset(&mut inner);
    }
}

impl Decoder for DecryptingVideoDecoder {
    fn supports_decryption(&self) -> bool {
        true
    }
}

impl Drop for DecryptingVideoDecoder {
    /// `~DecryptingVideoDecoder()`.
    fn drop(&mut self) {
        let decryptor = {
            let mut inner = self.inner.borrow_mut();
            if inner.state == State::Uninitialized {
                return;
            }
            if inner.state == State::WaitingForKey {
                complete_waiting_for_decryption_key(&inner);
            }
            if inner.state == State::PendingDecode {
                complete_pending_decode(&inner, DecryptorStatus::Error);
            }
            inner.decryptor.take()
        };
        if let Some(decryptor) = decryptor {
            decryptor
                .borrow_mut()
                .deinitialize_decoder(StreamType::Video);
        }
        let mut inner = self.inner.borrow_mut();
        inner.pending_buffer_to_decode = None;
        finish_init(
            &mut inner,
            DecoderStatus::from_code(DecoderStatusCodes::Interrupted),
        );
        finish_decode(
            &mut inner,
            DecoderStatus::from_code(DecoderStatusCodes::Aborted),
        );
        if let Some(reset_cb) = inner.reset_cb.take() {
            post(&inner.task_runner, reset_cb);
        }
    }
}

/// `FinishInitialization(success)`: the decryptor has finished the
/// initialization of its video decoder.
fn finish_initialization(this: &Rc<RefCell<Inner>>, success: bool) {
    let mut inner = this.borrow_mut();
    debug_assert_eq!(inner.state, State::PendingDecoderInit);
    debug_assert!(inner.init_cb.is_some());
    debug_assert!(inner.reset_cb.is_none());
    debug_assert!(inner.decode_cb.is_none());

    if !success {
        finish_init(
            &mut inner,
            DecoderStatus::from_code(DecoderStatusCodes::Failed),
        );
        inner.decryptor = None;
        inner.event_cb_registration = None;
        inner.state = State::Error;
        return;
    }

    // Success!
    inner.state = State::Idle;
    finish_init(&mut inner, DecoderStatus::from_code(DecoderStatusCodes::Ok));
}

/// `DecodePendingBuffer()`: passes the pending buffer to the decryptor.
fn decode_pending_buffer(this: &Rc<RefCell<Inner>>) {
    let (buffer, decryptor, queue) = {
        let mut inner = this.borrow_mut();
        debug_assert_eq!(inner.state, State::PendingDecode);
        let Some(buffer) = inner.pending_buffer_to_decode.clone() else {
            return;
        };
        if !DecoderBuffer::do_subsamples_match(&buffer) {
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Error,
                "DecryptingVideoDecoder: Subsamples for Buffer do not match".to_owned(),
            );
            inner.state = State::Error;
            finish_decode(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::PlatformDecodeFailure),
            );
            return;
        }
        (buffer, inner.decryptor.clone(), inner.task_runner.clone())
    };
    let Some(decryptor) = decryptor else {
        return;
    };

    let weak = Rc::downgrade(this);
    let decode_cb: VideoDecodeCb = Box::new(move |status, frame| {
        post(&queue, move || {
            if let Some(this) = weak.upgrade() {
                deliver_frame(&this, status, frame);
            }
        });
    });
    decryptor
        .borrow_mut()
        .decrypt_and_decode_video(buffer, decode_cb);
}

/// `DeliverFrame(status, frame)`: the decryptor has decrypted and decoded a
/// buffer.
fn deliver_frame(
    this: &Rc<RefCell<Inner>>,
    status: DecryptorStatus,
    frame: Option<Rc<VideoFrame>>,
) {
    let mut inner = this.borrow_mut();
    debug_assert_eq!(inner.state, State::PendingDecode);
    debug_assert!(inner.decode_cb.is_some());
    debug_assert!(inner.pending_buffer_to_decode.is_some());
    complete_pending_decode(&inner, status);

    let need_to_try_again_if_nokey_is_returned = inner.key_added_while_decode_pending;
    inner.key_added_while_decode_pending = false;
    let scoped_pending_buffer_to_decode = inner.pending_buffer_to_decode.take();

    if inner.reset_cb.is_some() {
        finish_decode(
            &mut inner,
            DecoderStatus::from_code(DecoderStatusCodes::Aborted),
        );
        do_reset(&mut inner);
        return;
    }

    debug_assert_eq!(frame.is_some(), status == DecryptorStatus::Success);
    let decoder_name = DECODER_NAME;
    match status {
        DecryptorStatus::Error => {
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Error,
                format!("{decoder_name}: decode error"),
            );
            inner.state = State::Error;
            finish_decode(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::PlatformDecodeFailure),
            );
        }
        DecryptorStatus::NoKey => {
            let key_id = scoped_pending_buffer_to_decode
                .as_ref()
                .and_then(|buffer| buffer.decrypt_config())
                .map(|config| config.key_id().to_vec())
                .unwrap_or_default();
            let log_message = format!(
                "no key for key ID {}; will resume decoding after new usable key is available",
                hex_encode(&key_id)
            );
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Info,
                format!("{decoder_name}: {log_message}"),
            );

            // Set the pending buffer back, as decoding must be tried again when
            // a new key is added to the decryptor.
            inner.pending_buffer_to_decode = scoped_pending_buffer_to_decode;
            if need_to_try_again_if_nokey_is_returned {
                // The state is still PendingDecode.
                log(
                    inner.media_log.as_ref(),
                    MediaLogMessageLevel::Info,
                    format!("{decoder_name}: key was added, resuming decode"),
                );
                drop(inner);
                decode_pending_buffer(this);
                return;
            }

            inner.state = State::WaitingForKey;
            let waiting_cb = inner.waiting_cb.clone();
            drop(inner);
            if let Some(waiting_cb) = waiting_cb {
                waiting_cb(WaitingReason::NoDecryptionKey);
            }
        }
        DecryptorStatus::NeedMoreData => {
            inner.state = if scoped_pending_buffer_to_decode
                .as_ref()
                .is_some_and(|buffer| buffer.end_of_stream())
            {
                State::DecodeFinished
            } else {
                State::Idle
            };
            finish_decode(&mut inner, DecoderStatus::from_code(DecoderStatusCodes::Ok));
        }
        DecryptorStatus::Success => {
            let Some(frame) = frame else {
                // The C++ code has a CHECK here.
                panic!("a successful decode returned no frame");
            };
            let eos = scoped_pending_buffer_to_decode
                .as_ref()
                .is_some_and(|buffer| buffer.end_of_stream());
            if !complete_frame(&mut inner, frame) {
                inner.state = State::DecodeFinished;
                finish_decode(
                    &mut inner,
                    DecoderStatus::from_code(DecoderStatusCodes::Failed),
                );
                return;
            }
            if eos {
                // Keep the pending buffer, as the decryptor must be flushed until
                // NeedMoreData is returned.
                inner.pending_buffer_to_decode = scoped_pending_buffer_to_decode;
                drop(inner);
                decode_pending_buffer(this);
                return;
            }
            inner.state = State::Idle;
            finish_decode(&mut inner, DecoderStatus::from_code(DecoderStatusCodes::Ok));
        }
    }
}

/// Sets the color space and HDR metadata of `frame`, and passes it to the
/// output callback. Returns false if the frame is shared, so that it cannot be
/// changed.
fn complete_frame(inner: &mut Inner, mut frame: Rc<VideoFrame>) -> bool {
    debug_assert!(!frame.metadata().end_of_stream);

    // If the color space is not set, use the color space in the config.
    if !frame.color_space().is_valid() && inner.config.color_space_info().is_specified() {
        let Some(frame_mut) = Rc::get_mut(&mut frame) else {
            return false;
        };
        frame_mut.set_color_space(inner.config.color_space_info().to_gfx_color_space());
    }

    // Attach the HDR metadata from the config and any per-frame metadata that
    // was sent with the decoder buffer.
    let mut hdr_metadata = inner.config.hdr_metadata().clone();
    inner
        .hdr_metadata_reordering_map
        .merge_and_erase_metadata_for_timestamp(frame.timestamp(), &mut hdr_metadata);
    let Some(frame_mut) = Rc::get_mut(&mut frame) else {
        return false;
    };
    frame_mut.set_hdr_metadata(hdr_metadata);

    if let Some(output_cb) = inner.output_cb.clone() {
        post(&inner.task_runner, move || output_cb(frame));
    }
    true
}

/// `OnCdmContextEvent(event)`.
fn on_cdm_context_event(this: &Rc<RefCell<Inner>>, event: CdmEvent) {
    if event != CdmEvent::HasAdditionalUsableKey {
        return;
    }
    let mut inner = this.borrow_mut();
    match inner.state {
        State::PendingDecode => {
            inner.key_added_while_decode_pending = true;
        }
        State::WaitingForKey => {
            complete_waiting_for_decryption_key(&inner);
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Info,
                format!("{DECODER_NAME}: key added, resuming decode"),
            );
            inner.state = State::PendingDecode;
            drop(inner);
            decode_pending_buffer(this);
        }
        _ => {}
    }
}

/// `CompletePendingDecode(status)`. The C++ code ends a trace event here, which
/// is not ported. This keeps the state check.
fn complete_pending_decode(inner: &Inner, status: DecryptorStatus) {
    debug_assert_eq!(inner.state, State::PendingDecode);
    let _ = status;
}

/// `CompleteWaitingForDecryptionKey()`. The C++ code ends a trace event here,
/// which is not ported. This keeps the state check.
fn complete_waiting_for_decryption_key(inner: &Inner) {
    debug_assert_eq!(inner.state, State::WaitingForKey);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use chromium_mojom::skia::public::mojom::hdr_metadata::SkHdrContentLightLevelInformation;
    use media_base_s10::cdm_context::CdmContext;
    use media_base_s10::decryptor::{AudioDecodeCb, DecoderInitCb, DecryptCb, Decryptor};
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::video_transformation::{VideoRotation, VideoTransformation};
    use media_base_s3::subsample_entry::SubsampleEntry;
    use media_base_s3::video_codecs::{VideoCodec, VideoCodecProfile};
    use media_base_s4::audio_decoder_config::AudioDecoderConfig;
    use media_base_s4::media_log_record::MediaLogRecord;
    use media_base_s4::video_color_space::VideoColorSpace;
    use media_base_s4::video_color_space::{MatrixID, PrimaryID, TransferID};
    use media_base_s5::decrypt_config::DecryptConfig;
    use media_base_s5::video_decoder_config::AlphaMode;
    use media_base_s6::media_log::MediaLogBackend;
    use std::cell::Cell;
    use std::sync::{Arc, Mutex};

    use crate::decrypting_audio_decoder::SharedDecryptor;

    const DECODING_DELAY: usize = 3;

    /// `TestVideoConfig::GetTestConfig` with the normal coded size (320x240) or
    /// the large one (640x480). The sizes are built from the default config, so
    /// that this module does not name the `ui-gfx` types.
    fn test_config(
        large: bool,
        encrypted: bool,
        color_space: VideoColorSpace,
    ) -> VideoDecoderConfig {
        let mut size = VideoDecoderConfig::default().coded_size();
        if large {
            size.set_size(640, 480);
        } else {
            size.set_size(320, 240);
        }
        let mut visible_rect = VideoDecoderConfig::default().visible_rect();
        visible_rect.set_width(size.width());
        visible_rect.set_height(size.height());
        VideoDecoderConfig::new(
            VideoCodec::AV1,
            VideoCodecProfile::Av1ProfileMain,
            AlphaMode::IsOpaque,
            color_space,
            VideoTransformation::new(VideoRotation::Rotate0, false),
            size,
            visible_rect,
            size,
            &[],
            if encrypted {
                EncryptionScheme::Cenc
            } else {
                EncryptionScheme::Unencrypted
            },
        )
    }

    /// `TestVideoConfig::NormalEncrypted()`.
    fn normal_encrypted() -> VideoDecoderConfig {
        test_config(false, true, VideoColorSpace::jpeg())
    }

    /// `TestVideoConfig::Normal()`.
    fn normal() -> VideoDecoderConfig {
        test_config(false, false, VideoColorSpace::jpeg())
    }

    /// `TestVideoConfig::LargeEncrypted()`.
    fn large_encrypted() -> VideoDecoderConfig {
        test_config(true, true, VideoColorSpace::jpeg())
    }

    /// `TestVideoConfig::NormalHdrEncrypted()`: BT.2020 primaries with the PQ
    /// transfer function, and HDR metadata that is not empty.
    fn normal_hdr_encrypted() -> VideoDecoderConfig {
        let color_space = VideoColorSpace::new(
            PrimaryID::Bt2020,
            TransferID::Smpte2084,
            MatrixID::Bt2020Ncl,
            VideoColorSpace::rec709().range(),
        );
        let mut config = test_config(false, true, color_space);
        let mut hdr_metadata = config.hdr_metadata().clone();
        hdr_metadata.set_clli(Default::default());
        config.set_hdr_metadata(hdr_metadata);
        config
    }

    /// A black frame of the normal coded size.
    fn new_frame() -> Rc<VideoFrame> {
        let mut size = VideoDecoderConfig::default().coded_size();
        size.set_size(320, 240);
        VideoFrame::create_black_frame(&size).unwrap()
    }

    /// `CreateFakeEncryptedBuffer()`: 16 bytes with a CENC config.
    fn create_fake_encrypted_buffer() -> Rc<DecoderBuffer> {
        let mut buffer = DecoderBuffer::new(16);
        let key_id = [0x4b, 0x65, 0x79, 0x20, 0x49, 0x44];
        let iv = [0u8; 16];
        buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
            &key_id,
            &iv,
            &[],
        ))));
        Rc::new(buffer)
    }

    /// `CreateClearBuffer()`: 16 bytes without a decrypt config.
    fn create_clear_buffer() -> Rc<DecoderBuffer> {
        Rc::new(DecoderBuffer::new(16))
    }

    /// `CreateMismatchedBufferForTest()`: the subsamples do not add up to the
    /// size of the buffer.
    fn create_mismatched_buffer() -> Rc<DecoderBuffer> {
        let data = [42, 22, 26, 13, 7, 16, 8, 2];
        let mut buffer = DecoderBuffer::copy_from(&data);
        buffer.set_timestamp(chromium_base::time::TimeDelta::from_secs(42));
        buffer.set_duration(chromium_base::time::TimeDelta::from_secs(64));
        let subsamples = [
            SubsampleEntry {
                clear_bytes: 1,
                cypher_bytes: 1,
            },
            SubsampleEntry {
                clear_bytes: 2,
                cypher_bytes: 2,
            },
            SubsampleEntry {
                clear_bytes: 3,
                cypher_bytes: 3,
            },
        ];
        buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
            b"fake_key_id",
            b"fake_iv_16_bytes",
            &subsamples,
        ))));
        Rc::new(buffer)
    }

    /// The texts of the log messages of a test.
    type Messages = Arc<Mutex<Vec<String>>>;

    /// Keeps the text of each message that the decoder logs.
    struct RecordingBackend(Messages);

    impl MediaLogBackend for RecordingBackend {
        fn add_log_record_locked(&mut self, record: MediaLogRecord) {
            for key in ["error", "info", "warning", "debug"] {
                if let Some(Value::String(text)) = record.params.get(key) {
                    if let Ok(mut messages) = self.0.lock() {
                        messages.push(text.clone());
                    }
                }
            }
        }
    }

    /// A CDM with an event callback. It has no logic of its own.
    #[derive(Default)]
    struct FakeCdm {
        event_cb: Option<EventCb>,
    }

    struct FakeRegistration;

    impl CallbackRegistration for FakeRegistration {}

    impl CdmContext for FakeCdm {
        fn register_event_cb(
            &mut self,
            event_cb: EventCb,
        ) -> Option<Box<dyn CallbackRegistration>> {
            self.event_cb = Some(event_cb);
            Some(Box::new(FakeRegistration))
        }
    }

    /// What the fake decryptor does for each video buffer.
    /// The decrypt-and-decode function of the fake decryptor.
    type VideoScript =
        Box<dyn FnMut(&Rc<DecoderBuffer>) -> (DecryptorStatus, Option<Rc<VideoFrame>>)>;

    enum VideoBehavior {
        /// Keeps the callback, so that the test runs it later.
        Pending,
        /// Answers each buffer with the status and frame of the script.
        Script(VideoScript),
    }

    /// A decryptor that does what its behaviour says and counts its calls.
    struct FakeDecryptor {
        /// The result of the initialization.
        init_success: bool,
        /// Keeps the initialization callback, so that the test runs it later.
        hold_init: bool,
        pending_init_cb: Option<DecoderInitCb>,
        init_count: usize,
        deinit_count: usize,
        reset_count: usize,
        /// Whether `reset_decoder` runs the pending decode callback.
        finish_pending_on_reset: bool,
        video: VideoBehavior,
        pending_video_cb: Option<VideoDecodeCb>,
    }

    impl Default for FakeDecryptor {
        fn default() -> Self {
            Self {
                init_success: true,
                hold_init: false,
                pending_init_cb: None,
                init_count: 0,
                deinit_count: 0,
                reset_count: 0,
                finish_pending_on_reset: true,
                video: VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Error, None))),
                pending_video_cb: None,
            }
        }
    }

    impl Decryptor for FakeDecryptor {
        fn decrypt(
            &mut self,
            _stream_type: StreamType,
            _encrypted: Rc<DecoderBuffer>,
            decrypt_cb: DecryptCb,
        ) {
            // The video decoder does not call this method.
            decrypt_cb(DecryptorStatus::Error, None);
        }

        fn cancel_decrypt(&mut self, _stream_type: StreamType) {}

        fn initialize_audio_decoder(
            &mut self,
            _config: &AudioDecoderConfig,
            init_cb: DecoderInitCb,
        ) {
            // The video decoder does not call this method.
            init_cb(false);
        }

        fn initialize_video_decoder(
            &mut self,
            _config: &VideoDecoderConfig,
            init_cb: DecoderInitCb,
        ) {
            self.init_count += 1;
            if self.hold_init {
                self.pending_init_cb = Some(init_cb);
            } else {
                init_cb(self.init_success);
            }
        }

        fn decrypt_and_decode_audio(
            &mut self,
            _encrypted: Rc<DecoderBuffer>,
            audio_decode_cb: AudioDecodeCb,
        ) {
            // The video decoder does not call this method.
            audio_decode_cb(DecryptorStatus::Error, Vec::new());
        }

        fn decrypt_and_decode_video(
            &mut self,
            encrypted: Rc<DecoderBuffer>,
            video_decode_cb: VideoDecodeCb,
        ) {
            match &mut self.video {
                VideoBehavior::Pending => self.pending_video_cb = Some(video_decode_cb),
                VideoBehavior::Script(script) => {
                    let (status, frame) = script(&encrypted);
                    video_decode_cb(status, frame);
                }
            }
        }

        fn reset_decoder(&mut self, _stream_type: StreamType) {
            self.reset_count += 1;
            if self.finish_pending_on_reset {
                if let Some(cb) = self.pending_video_cb.take() {
                    cb(DecryptorStatus::Success, None);
                }
            }
        }

        fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
            self.deinit_count += 1;
            if let Some(cb) = self.pending_init_cb.take() {
                cb(false);
            } else if let Some(cb) = self.pending_video_cb.take() {
                cb(DecryptorStatus::Success, None);
            }
        }
    }

    /// The decrypt-and-decode behaviour of the C++ test: a decoding delay of
    /// `DECODING_DELAY` buffers, and then a flush at end of stream.
    fn delayed_decoding(frames_in_decryptor: Rc<Cell<usize>>) -> VideoBehavior {
        let mut calls = 0;
        VideoBehavior::Script(Box::new(move |encrypted| {
            calls += 1;
            if !encrypted.end_of_stream() {
                frames_in_decryptor.set(frames_in_decryptor.get() + 1);
            }
            if calls <= DECODING_DELAY || frames_in_decryptor.get() == 0 {
                return (DecryptorStatus::NeedMoreData, None);
            }
            frames_in_decryptor.set(frames_in_decryptor.get() - 1);
            (DecryptorStatus::Success, Some(new_frame()))
        }))
    }

    /// The fixture of the C++ `DecryptingVideoDecoderTest`.
    struct Fixture {
        queue: TaskQueue,
        messages: Messages,
        /// The root log. The decoder's clone stops working when it is dropped.
        _media_log: MediaLog,
        decryptor: Rc<RefCell<FakeDecryptor>>,
        cdm: Rc<RefCell<FakeCdm>>,
        cdm_has_decryptor: bool,
        decoder: Option<DecryptingVideoDecoder>,
        frames: Rc<RefCell<Vec<Rc<VideoFrame>>>>,
        init_results: Rc<RefCell<Vec<Option<DecoderStatusCodes>>>>,
        decode_results: Rc<RefCell<Vec<Option<DecoderStatusCodes>>>>,
        waiting: Rc<RefCell<Vec<WaitingReason>>>,
        reset_count: Rc<Cell<usize>>,
        config: VideoDecoderConfig,
        encrypted: Rc<DecoderBuffer>,
        frames_in_decryptor: Rc<Cell<usize>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let messages = Messages::default();
            let media_log = MediaLog::with_backend(Box::new(RecordingBackend(messages.clone())));
            let decoder = DecryptingVideoDecoder::new(queue.clone(), Some(&media_log));
            Self {
                queue,
                messages,
                _media_log: media_log,
                decryptor: Rc::new(RefCell::new(FakeDecryptor::default())),
                cdm: Rc::new(RefCell::new(FakeCdm::default())),
                cdm_has_decryptor: true,
                decoder: Some(decoder),
                frames: Rc::default(),
                init_results: Rc::default(),
                decode_results: Rc::default(),
                waiting: Rc::default(),
                reset_count: Rc::default(),
                config: VideoDecoderConfig::default(),
                encrypted: create_fake_encrypted_buffer(),
                frames_in_decryptor: Rc::default(),
            }
        }

        fn decoder(&mut self) -> &mut DecryptingVideoDecoder {
            self.decoder
                .get_or_insert_with(|| DecryptingVideoDecoder::new(self.queue.clone(), None))
        }

        fn messages_contain(&self, text: &str) -> bool {
            self.messages
                .lock()
                .map(|messages| messages.iter().any(|m| m.contains(text)))
                .unwrap_or(false)
        }

        fn output_cb(&self) -> OutputCb {
            let frames = Rc::clone(&self.frames);
            Rc::new(move |frame| frames.borrow_mut().push(frame))
        }

        fn waiting_cb(&self) -> WaitingCb {
            let waiting = Rc::clone(&self.waiting);
            Rc::new(move |reason| waiting.borrow_mut().push(reason))
        }

        fn init_cb(&self) -> InitCb {
            let results = Rc::clone(&self.init_results);
            Box::new(move |status: DecoderStatus| results.borrow_mut().push(status.code()))
        }

        fn decode_cb(&self) -> DecodeCb {
            let results = Rc::clone(&self.decode_results);
            Box::new(move |status: DecoderStatus| results.borrow_mut().push(status.code()))
        }

        /// `SetCdmType()`: whether the CDM has a decryptor.
        fn set_cdm_type(&mut self, has_decryptor: bool) {
            self.cdm_has_decryptor = has_decryptor;
        }

        /// `Initialize(config)`: a decryptor that initializes, and an event
        /// callback.
        fn initialize_with(&mut self, config: &VideoDecoderConfig) {
            self.set_cdm_type(true);
            self.initialize_and_expect_result(config, true);
        }

        fn initialize(&mut self) {
            self.initialize_with(&normal_encrypted());
        }

        /// `InitializeAndExpectResult(config, success)`.
        fn initialize_and_expect_result(&mut self, config: &VideoDecoderConfig, success: bool) {
            self.config = config.clone();
            let cdm: SharedCdmContext = self.cdm.clone();
            let shared: SharedDecryptor = self.decryptor.clone();
            let decryptor = if self.cdm_has_decryptor {
                Some(shared)
            } else {
                None
            };
            let init_cb = self.init_cb();
            let output_cb = self.output_cb();
            let waiting_cb = self.waiting_cb();
            self.decoder().initialize(
                config,
                false,
                Some(&cdm),
                decryptor,
                init_cb,
                output_cb,
                waiting_cb,
            );
            self.queue.run_until_idle();
            let last = self.init_results.borrow().last().copied();
            assert_eq!(
                last.map(|code| code == Some(DecoderStatusCodes::Ok))
                    .unwrap_or(false),
                success,
                "init results: {:?}",
                self.init_results.borrow()
            );
        }

        /// `Reinitialize(new_config)`: expects the reinitialization to succeed.
        fn reinitialize(&mut self, new_config: &VideoDecoderConfig) {
            self.initialize_and_expect_result(new_config, true);
        }

        /// `DecodeAndExpect(buffer, status)`.
        fn decode_and_expect(&mut self, buffer: Rc<DecoderBuffer>, code: DecoderStatusCodes) {
            let before = self.decode_results.borrow().len();
            let decode_cb = self.decode_cb();
            self.decoder().decode(buffer, decode_cb);
            self.queue.run_until_idle();
            let results = self.decode_results.borrow().clone();
            assert_eq!(results.len(), before + 1, "decode results: {results:?}");
            assert_eq!(results.last().copied(), Some(Some(code)));
        }

        /// Starts a decode of `buffer` and runs the queue. The decode may still
        /// be pending.
        fn decode_pending(&mut self, buffer: Rc<DecoderBuffer>) {
            let decode_cb = self.decode_cb();
            self.decoder().decode(buffer, decode_cb);
            self.queue.run_until_idle();
        }

        /// `EnterNormalDecodingState()`.
        fn enter_normal_decoding_state(&mut self) {
            self.decryptor.borrow_mut().video =
                delayed_decoding(Rc::clone(&self.frames_in_decryptor));
            let encrypted = Rc::clone(&self.encrypted);
            for _ in 0..=DECODING_DELAY {
                self.decode_and_expect(Rc::clone(&encrypted), DecoderStatusCodes::Ok);
            }
            assert_eq!(self.frames.borrow().len(), 1);
        }

        /// `EnterEndOfStreamState()`: the decryptor is flushed.
        fn enter_end_of_stream_state(&mut self) {
            let before = self.frames.borrow().len();
            let eos = Rc::new(DecoderBuffer::create_eos_buffer(None));
            self.decode_and_expect(eos, DecoderStatusCodes::Ok);
            assert_eq!(self.frames.borrow().len(), before + DECODING_DELAY);
            assert_eq!(self.frames_in_decryptor.get(), 0);
        }

        /// `EnterPendingDecodeState()`: the decryptor keeps the callback.
        fn enter_pending_decode_state(&mut self) {
            self.decryptor.borrow_mut().video = VideoBehavior::Pending;
            let encrypted = Rc::clone(&self.encrypted);
            self.decode_pending(encrypted);
            assert!(self.decryptor.borrow().pending_video_cb.is_some());
        }

        /// `EnterWaitingForKeyState()`.
        fn enter_waiting_for_key_state(&mut self) {
            self.decryptor.borrow_mut().video =
                VideoBehavior::Script(Box::new(|_| (DecryptorStatus::NoKey, None)));
            let encrypted = Rc::clone(&self.encrypted);
            self.decode_pending(encrypted);
            assert_eq!(
                self.waiting.borrow().as_slice(),
                &[WaitingReason::NoDecryptionKey]
            );
        }

        /// `Reset()`: resets the decoder, and checks that the reset closure ran.
        fn reset(&mut self) {
            self.decryptor.borrow_mut().finish_pending_on_reset = true;
            let reset_count = Rc::clone(&self.reset_count);
            let before = self.reset_count.get();
            self.decoder()
                .reset(Box::new(move || reset_count.set(reset_count.get() + 1)));
            self.queue.run_until_idle();
            assert_eq!(self.reset_count.get(), before + 1);
        }

        /// `Destroy()`: the decoder is released, and its pending callbacks run.
        fn destroy(&mut self) {
            self.decoder.take();
            self.queue.run_until_idle();
        }

        /// Sends `event` from the CDM to the decoder.
        fn send_cdm_event(&mut self, event: CdmEvent) {
            let cb = self.cdm.borrow().event_cb.clone();
            if let Some(cb) = cb {
                cb(event);
            }
            self.queue.run_until_idle();
        }

        fn last_decode_code(&self) -> Option<DecoderStatusCodes> {
            self.decode_results.borrow().last().copied().flatten()
        }
    }

    impl Drop for Fixture {
        /// `~DecryptingVideoDecoderTest`: `Destroy()`.
        fn drop(&mut self) {
            self.destroy();
        }
    }

    #[test]
    fn initialize_normal() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        assert_eq!(fixture.last_decode_code(), None);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::Ok)]
        );
        assert!(fixture.cdm.borrow().event_cb.is_some());
    }

    #[test]
    fn initialize_cdm_without_decryptor() {
        let mut fixture = Fixture::new();
        fixture.set_cdm_type(false);
        fixture.initialize_and_expect_result(&normal_encrypted(), false);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::UnsupportedEncryptionMode)]
        );
    }

    #[test]
    fn initialize_failure() {
        let mut fixture = Fixture::new();
        fixture.set_cdm_type(true);
        fixture.decryptor.borrow_mut().init_success = false;
        fixture.initialize_and_expect_result(&normal_encrypted(), false);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::Failed)]
        );
    }

    #[test]
    fn reinitialize_encrypted_to_encrypted() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.reinitialize(&large_encrypted());
        assert_eq!(fixture.decryptor.borrow().deinit_count, 1);
    }

    #[test]
    fn reinitialize_encrypted_to_clear() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.reinitialize(&normal());
        assert_eq!(fixture.decryptor.borrow().deinit_count, 1);
    }

    #[test]
    fn clear_to_encrypted_normal() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Success, Some(new_frame()))));
        // Mimic clear lead content by starting with a clear buffer, and then
        // switching to encrypted buffers.
        fixture.decode_and_expect(create_clear_buffer(), DecoderStatusCodes::Ok);
        assert!(!fixture
            .messages_contain("video stream: First switch from clear to encrypted buffers."));
        fixture.decode_and_expect(create_fake_encrypted_buffer(), DecoderStatusCodes::Ok);
        assert!(
            fixture.messages_contain("video stream: First switch from clear to encrypted buffers.")
        );
        fixture.decode_and_expect(create_fake_encrypted_buffer(), DecoderStatusCodes::Ok);
        assert!(fixture.decoder().has_clear_lead());
    }

    #[test]
    fn encrypted_buffers_no_media_log() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Success, Some(new_frame()))));
        fixture.decode_and_expect(create_fake_encrypted_buffer(), DecoderStatusCodes::Ok);
        fixture.decode_and_expect(create_fake_encrypted_buffer(), DecoderStatusCodes::Ok);
        fixture.decode_and_expect(create_fake_encrypted_buffer(), DecoderStatusCodes::Ok);
        assert!(!fixture
            .messages_contain("video stream: First switch from clear to encrypted buffers."));
    }

    #[test]
    fn reinitialize_failure() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.decryptor.borrow_mut().init_success = false;
        // The reinitialization fails.
        fixture.initialize_and_expect_result(&normal_encrypted(), false);
        assert_eq!(fixture.decryptor.borrow().deinit_count, 1);
        assert_eq!(
            fixture.init_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Failed))
        );
    }

    #[test]
    fn decrypt_and_decode_normal() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
    }

    #[test]
    fn decrypt_and_decode_subsample_error() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Error, None)));
        fixture.decode_and_expect(
            create_mismatched_buffer(),
            DecoderStatusCodes::PlatformDecodeFailure,
        );
        assert!(
            fixture.messages_contain("DecryptingVideoDecoder: Subsamples for Buffer do not match")
        );
        // After a decode error occurred, all following decodes return an error.
        fixture.decode_and_expect(
            create_mismatched_buffer(),
            DecoderStatusCodes::PlatformDecodeFailure,
        );
    }

    #[test]
    fn decrypt_and_decode_decode_error() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Error, None)));
        let encrypted = Rc::clone(&fixture.encrypted);
        fixture.decode_and_expect(
            Rc::clone(&encrypted),
            DecoderStatusCodes::PlatformDecodeFailure,
        );
        assert!(fixture.messages_contain("DecryptingVideoDecoder: decode error"));
        // After a decode error occurred, all following decodes return an error.
        fixture.decode_and_expect(encrypted, DecoderStatusCodes::PlatformDecodeFailure);
    }

    #[test]
    fn decrypt_and_decode_end_of_stream() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.enter_end_of_stream_state();
    }

    #[test]
    fn key_added_during_waiting_for_key() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_waiting_for_key_state();
        assert!(fixture.messages_contain("DecryptingVideoDecoder: no key for key"));

        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Success, Some(new_frame()))));
        fixture.send_cdm_event(CdmEvent::HasAdditionalUsableKey);
        assert_eq!(fixture.frames.borrow().len(), 1);
        assert_eq!(fixture.last_decode_code(), Some(DecoderStatusCodes::Ok));
        assert!(fixture.messages_contain("DecryptingVideoDecoder: key added, resuming decode"));
    }

    #[test]
    fn key_added_during_pending_decode() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_pending_decode_state();

        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Success, Some(new_frame()))));
        // The video decode callback is returned after the correct decryption
        // key is added.
        fixture.send_cdm_event(CdmEvent::HasAdditionalUsableKey);
        let cb = fixture.decryptor.borrow_mut().pending_video_cb.take();
        if let Some(cb) = cb {
            cb(DecryptorStatus::NoKey, None);
        }
        fixture.queue.run_until_idle();
        assert!(fixture.messages_contain("DecryptingVideoDecoder: no key for key"));
        assert_eq!(fixture.frames.borrow().len(), 1);
        assert_eq!(fixture.last_decode_code(), Some(DecoderStatusCodes::Ok));
        assert!(fixture.messages_contain("DecryptingVideoDecoder: key was added, resuming decode"));
    }

    #[test]
    fn reset_during_idle_after_initialization() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.reset();
    }

    #[test]
    fn reset_during_idle_after_decoded_one_frame() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.reset();
    }

    #[test]
    fn reset_during_pending_decode() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_pending_decode_state();
        fixture.reset();
        assert_eq!(
            fixture.last_decode_code(),
            Some(DecoderStatusCodes::Aborted)
        );
    }

    #[test]
    fn reset_during_waiting_for_key() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_waiting_for_key_state();
        assert!(fixture.messages_contain("DecryptingVideoDecoder: no key for key"));
        fixture.reset();
        assert_eq!(
            fixture.last_decode_code(),
            Some(DecoderStatusCodes::Aborted)
        );
    }

    #[test]
    fn reset_after_decode_finished() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.enter_end_of_stream_state();
        fixture.reset();
    }

    #[test]
    fn reset_after_reset() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.reset();
        fixture.reset();
    }

    #[test]
    fn destroy_during_pending_decoder_init() {
        let mut fixture = Fixture::new();
        fixture.set_cdm_type(true);
        fixture.decryptor.borrow_mut().hold_init = true;
        fixture.initialize_and_expect_result(&normal_encrypted(), false);
        assert!(fixture.decryptor.borrow().pending_init_cb.is_some());
        fixture.destroy();
        assert_eq!(
            fixture.init_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Interrupted))
        );
    }

    #[test]
    fn destroy_during_idle_after_initialization() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.destroy();
    }

    #[test]
    fn destroy_during_idle_after_decoded_one_frame() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.destroy();
    }

    #[test]
    fn destroy_during_pending_decode() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_pending_decode_state();
        fixture.destroy();
        assert_eq!(
            fixture.last_decode_code(),
            Some(DecoderStatusCodes::Aborted)
        );
    }

    #[test]
    fn destroy_during_waiting_for_key() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_waiting_for_key_state();
        assert!(fixture.messages_contain("DecryptingVideoDecoder: no key for key"));
        fixture.destroy();
        assert_eq!(
            fixture.last_decode_code(),
            Some(DecoderStatusCodes::Aborted)
        );
    }

    #[test]
    fn destroy_after_decode_finished() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.enter_end_of_stream_state();
        fixture.destroy();
    }

    #[test]
    fn destroy_during_pending_reset() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_pending_decode_state();
        // The decryptor does not finish the pending decode on reset.
        fixture.decryptor.borrow_mut().finish_pending_on_reset = false;
        let reset_count = Rc::clone(&fixture.reset_count);
        fixture
            .decoder()
            .reset(Box::new(move || reset_count.set(reset_count.get() + 1)));
        fixture.destroy();
        assert_eq!(
            fixture.last_decode_code(),
            Some(DecoderStatusCodes::Aborted)
        );
        assert_eq!(fixture.reset_count.get(), 1);
    }

    #[test]
    fn destroy_after_reset() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.reset();
        fixture.destroy();
    }

    #[test]
    fn color_space() {
        let mut fixture = Fixture::new();
        fixture.initialize_with(&normal_encrypted());
        fixture.enter_normal_decoding_state();
        let frame = fixture.frames.borrow().last().cloned().unwrap();
        assert!(frame.color_space().is_valid());
        assert!(!frame.color_space().is_hdr());
        assert!(frame.hdr_metadata().is_empty());
    }

    #[test]
    fn hdr_metadata() {
        let mut fixture = Fixture::new();
        fixture.initialize_with(&normal_hdr_encrypted());
        fixture.enter_normal_decoding_state();
        let frame = fixture.frames.borrow().last().cloned().unwrap();
        assert!(frame.color_space().is_valid());
        assert!(frame.color_space().is_hdr());
        assert!(!frame.hdr_metadata().is_empty());
    }

    #[test]
    fn per_frame_hdr_metadata() {
        let mut fixture = Fixture::new();
        fixture.initialize_with(&normal_hdr_encrypted());
        let mut buffer = DecoderBuffer::new(16);
        // The C++ test sets only a CLLI on a fresh HDRMetadata of the buffer.
        buffer
            .writable_side_data()
            .hdr_metadata
            .set_clli(SkHdrContentLightLevelInformation {
                max_cll: 100.0,
                max_fall: 200.0,
            });
        let key_id = [0x4b, 0x65, 0x79, 0x20, 0x49, 0x44];
        let iv = [0u8; 16];
        buffer.set_decrypt_config(Some(Box::new(DecryptConfig::create_cenc_config(
            &key_id,
            &iv,
            &[],
        ))));
        let buffer_with_metadata = Rc::new(buffer);

        fixture.decryptor.borrow_mut().video =
            VideoBehavior::Script(Box::new(|_| (DecryptorStatus::Success, Some(new_frame()))));
        fixture.decode_and_expect(buffer_with_metadata, DecoderStatusCodes::Ok);
        let frame = fixture.frames.borrow().last().cloned().unwrap();
        let clli = frame
            .hdr_metadata()
            .get_clli()
            .expect("the CLLI of the buffer is in the frame");
        assert_eq!(clli.max_cll, 100.0);
        assert_eq!(clli.max_fall, 200.0);
    }

    #[test]
    fn video_decoder_name_and_type() {
        let fixture = Fixture::new();
        assert_eq!(DECODER_NAME, "DecryptingVideoDecoder");
        assert_eq!(
            fixture.decoder.as_ref().map(|d| d.get_decoder_type()),
            Some(VideoDecoderType::Decrypting)
        );
    }
}
