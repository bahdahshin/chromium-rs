// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/filters/decrypting_audio_decoder.h` and `.cc`.
//!
//! [`DecryptingAudioDecoder`] decrypts and decodes the buffers of an encrypted
//! audio stream with a [`Decryptor`] of the CDM.
//!
//! ## Differences from the C++
//!
//! - The C++ class is an `AudioDecoder`. The `AudioDecoder` trait of
//!   `media-base-s6` takes a marker `CdmContext` with no methods, so the
//!   decoder could not reach the decryptor or the event registration through
//!   it. The methods here take the real CDM handle, so the class does not
//!   implement that trait.
//! - Callbacks that the C++ wraps with `BindPostTaskToCurrentDefault` are
//!   posted to the [`TaskQueue`]. The waiting callback is called directly, as
//!   in C++. The CDM event callback runs when the CDM calls it.
//! - The C++ sets the timestamp of each decoded frame. A frame that another
//!   owner still shares cannot be changed here, so the decode fails with
//!   `Failed` and the decoder enters the decode-finished state.
//! - `DVLOG` logging is left out. The `DVLOG` in `ProcessDecodedFrames` is
//!   where `IsOutOfSync` is used in C++, so only the check is kept.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::strings::hex_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use media_base_s10::callback_registry::CallbackRegistration;
use media_base_s10::cdm_context::{CdmContext, CdmEvent, EventCb};
use media_base_s10::decryptor::{AudioFrames, Decryptor, DecryptorStatus, StreamType};
use media_base_s2::waiting::{WaitingCb, WaitingReason};
use media_base_s3::audio_buffer::AudioBuffer;
use media_base_s4::audio_decoder_config::AudioDecoderConfig;
use media_base_s4::media_log_message_levels::MediaLogMessageLevel;
use media_base_s5::audio_timestamp_helper::AudioTimestampHelper;
use media_base_s5::decoder::{AudioDecoderType, Decoder};
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s6::audio_decoder::{DecodeCb, InitCb};
use media_base_s6::decoder_status::{DecoderStatus, DecoderStatusCodes};
use media_base_s6::media_log::MediaLog;

/// A decryptor that a CDM shares with its users.
pub type SharedDecryptor = Rc<RefCell<dyn Decryptor>>;

/// A CDM that a decoder reads its events from.
pub type SharedCdmContext = Rc<RefCell<dyn CdmContext>>;

/// Called for each decoded frame. Only non-end-of-stream frames are passed.
pub type OutputCb = Rc<dyn Fn(Rc<AudioBuffer>)>;

/// Out of sync of 100ms would be pretty noticeable and we should keep any drift
/// below that.
const OUT_OF_SYNC_THRESHOLD_MS: i64 = 100;

/// `IsOutOfSync(timestamp_1, timestamp_2)`.
fn is_out_of_sync(timestamp_1: TimeDelta, timestamp_2: TimeDelta) -> bool {
    let difference = timestamp_1 - timestamp_2;
    let magnitude = difference.in_micros().saturating_abs();
    magnitude > TimeDelta::from_millis(OUT_OF_SYNC_THRESHOLD_MS).in_micros()
}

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

/// `DecryptingAudioDecoder::State`.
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
    config: AudioDecoderConfig,
    decryptor: Option<SharedDecryptor>,
    pending_buffer_to_decode: Option<Rc<DecoderBuffer>>,
    /// Set when a key is added while a decode is pending. If `NoKey` is then
    /// returned, decryption is tried again.
    key_added_while_decode_pending: bool,
    timestamp_helper: Option<AudioTimestampHelper>,
    /// Once initialized with encrypted content support, the value is sticky, so
    /// the decryptor is used for clear content as well.
    support_clear_content: bool,
    /// Keeps the CDM event callback registered.
    event_cb_registration: Option<Box<dyn CallbackRegistration>>,
}

/// Posts `init_cb` with `status`, if the initialization callback is still
/// pending.
fn finish_init(inner: &mut Inner, status: DecoderStatus) {
    if let Some(init_cb) = inner.init_cb.take() {
        post(&inner.task_runner, move || init_cb(status));
    }
}

/// Posts `decode_cb` with `status`, if the decode callback is still pending.
fn finish_decode(inner: &mut Inner, status: DecoderStatus) {
    if let Some(decode_cb) = inner.decode_cb.take() {
        post(&inner.task_runner, move || decode_cb(status));
    }
}

/// `DecryptingAudioDecoder::DoReset`: resets the timestamps and calls the reset
/// callback.
fn do_reset(inner: &mut Inner) {
    debug_assert!(inner.init_cb.is_none());
    debug_assert!(inner.decode_cb.is_none());
    if let Some(helper) = inner.timestamp_helper.as_mut() {
        helper.reset();
    }
    inner.state = State::Idle;
    if let Some(reset_cb) = inner.reset_cb.take() {
        post(&inner.task_runner, reset_cb);
    }
}

/// `DecryptingAudioDecoder::DecryptingAudioDecoder`-side state, held by the
/// decoder and by its callbacks.
pub struct DecryptingAudioDecoder {
    inner: Rc<RefCell<Inner>>,
}

impl DecryptingAudioDecoder {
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
            config: AudioDecoderConfig::default(),
            decryptor: None,
            pending_buffer_to_decode: None,
            key_added_while_decode_pending: false,
            timestamp_helper: None,
            support_clear_content: false,
            event_cb_registration: None,
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
        }
    }

    /// `GetDecoderType()`.
    pub fn get_decoder_type(&self) -> AudioDecoderType {
        AudioDecoderType::Decrypting
    }

    /// `Initialize(config, cdm_context, init_cb, output_cb, waiting_cb)`.
    ///
    /// `cdm_context` is `None` for a stream without a CDM. `decryptor` is the
    /// decryptor of the CDM, which the C++ gets with `GetDecryptor()`. `None`
    /// means that the CDM has no decryptor.
    ///
    /// # Panics
    ///
    /// Panics if a decode or a reset is pending (a `DCHECK`).
    #[allow(clippy::too_many_arguments)]
    pub fn initialize(
        &mut self,
        config: &AudioDecoderConfig,
        cdm_context: Option<&SharedCdmContext>,
        decryptor: Option<SharedDecryptor>,
        init_cb: InitCb,
        output_cb: OutputCb,
        waiting_cb: WaitingCb,
    ) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(inner.decode_cb.is_none());
        debug_assert!(inner.reset_cb.is_none());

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
        inner.waiting_cb = Some(waiting_cb);

        if !config.is_valid_config() {
            finish_init(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::UnsupportedCodec),
            );
            return;
        }

        inner.config = config.clone();

        if inner.state == State::Uninitialized {
            let Some(decryptor) = decryptor else {
                finish_init(
                    &mut inner,
                    DecoderStatus::from_code(DecoderStatusCodes::UnsupportedEncryptionMode),
                );
                return;
            };
            inner.decryptor = Some(decryptor);
            // The borrow ends before the CDM is called, because the CDM may run
            // the event callback during the registration.
            drop(inner);

            let weak = Rc::downgrade(&self.inner);
            let event_cb: EventCb = Rc::new(move |event| {
                if let Some(this) = weak.upgrade() {
                    on_cdm_context_event(&this, event);
                }
            });
            let registration = cdm_context.borrow_mut().register_event_cb(event_cb);
            self.inner.borrow_mut().event_cb_registration = registration;
        } else {
            let decryptor = inner.decryptor.clone();
            drop(inner);
            if let Some(decryptor) = decryptor {
                // Reinitialization (i.e. upon a config change). The new config
                // can be encrypted or clear.
                decryptor
                    .borrow_mut()
                    .deinitialize_decoder(StreamType::Audio);
            }
        }
        initialize_decoder(&self.inner);
    }

    /// `Decode(buffer, decode_cb)`.
    ///
    /// # Panics
    ///
    /// Panics if another decode is pending (a `CHECK`).
    pub fn decode(&mut self, buffer: Rc<DecoderBuffer>, decode_cb: DecodeCb) {
        let mut inner = self.inner.borrow_mut();
        debug_assert!(matches!(inner.state, State::Idle | State::DecodeFinished));
        assert!(
            inner.decode_cb.is_none(),
            "Overlapping decodes are not supported."
        );
        inner.decode_cb = Some(decode_cb);

        // Return empty (end-of-stream) frames if decoding has finished.
        if inner.state == State::DecodeFinished {
            if let Some(output_cb) = inner.output_cb.clone() {
                let eos = Rc::new(AudioBuffer::create_eos_buffer());
                post(&inner.task_runner, move || output_cb(eos));
            }
            finish_decode(&mut inner, DecoderStatus::from_code(DecoderStatusCodes::Ok));
            return;
        }

        // Initialize the next output timestamp to be the timestamp of the first
        // non-EOS buffer.
        if !buffer.end_of_stream() {
            if let Some(helper) = inner.timestamp_helper.as_mut() {
                if helper.base_timestamp().is_none() {
                    helper.set_base_timestamp(buffer.timestamp());
                }
            }
        }

        inner.pending_buffer_to_decode = Some(buffer);
        inner.state = State::PendingDecode;
        drop(inner);
        decode_pending_buffer(&self.inner);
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
                State::Idle | State::PendingDecode | State::WaitingForKey | State::DecodeFinished
            ));
            debug_assert!(inner.init_cb.is_none());
            debug_assert!(inner.reset_cb.is_none());
            inner.reset_cb = Some(closure);
            inner.decryptor.clone()
        };
        if let Some(decryptor) = decryptor {
            decryptor.borrow_mut().reset_decoder(StreamType::Audio);
        }

        let mut inner = self.inner.borrow_mut();
        // Reset() cannot complete if the read callback is still pending. Defer
        // the resetting process in this case. The reset callback is fired after
        // the read callback is fired - see decode_pending_buffer() and
        // deliver_frame().
        if inner.state == State::PendingDecode {
            debug_assert!(inner.decode_cb.is_some());
            return;
        }
        if inner.state == State::WaitingForKey {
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

    /// The name of the decoder in log messages, `GetDecoderType()` as text.
    fn decoder_name() -> String {
        AudioDecoderType::Decrypting.to_string()
    }
}

impl Decoder for DecryptingAudioDecoder {
    fn supports_decryption(&self) -> bool {
        true
    }
}

impl Drop for DecryptingAudioDecoder {
    /// `~DecryptingAudioDecoder()`. Releases the decryptor and interrupts the
    /// callbacks that are pending.
    fn drop(&mut self) {
        let decryptor = {
            let mut inner = self.inner.borrow_mut();
            if inner.state == State::Uninitialized {
                return;
            }
            inner.decryptor.take()
        };
        if let Some(decryptor) = decryptor {
            decryptor
                .borrow_mut()
                .deinitialize_decoder(StreamType::Audio);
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

/// `InitializeDecoder()`: starts the initialization of the audio decoder of the
/// decryptor.
fn initialize_decoder(this: &Rc<RefCell<Inner>>) {
    let (decryptor, config, queue) = {
        let mut inner = this.borrow_mut();
        inner.state = State::PendingDecoderInit;
        (
            inner.decryptor.clone(),
            inner.config.clone(),
            inner.task_runner.clone(),
        )
    };
    let Some(decryptor) = decryptor else {
        return;
    };
    let weak: Weak<RefCell<Inner>> = Rc::downgrade(this);
    decryptor.borrow_mut().initialize_audio_decoder(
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

/// `FinishInitialization(success)`: the decryptor has finished the
/// initialization of its audio decoder.
fn finish_initialization(this: &Rc<RefCell<Inner>>, success: bool) {
    let mut inner = this.borrow_mut();
    debug_assert_eq!(inner.state, State::PendingDecoderInit);
    debug_assert!(inner.init_cb.is_some());
    debug_assert!(inner.reset_cb.is_none());
    debug_assert!(inner.decode_cb.is_none());

    if !success {
        finish_init(
            &mut inner,
            DecoderStatus::from_code(DecoderStatusCodes::FailedToCreateDecoder),
        );
        inner.decryptor = None;
        inner.event_cb_registration = None;
        inner.state = State::Error;
        return;
    }

    // Success!
    let samples_per_second = inner.config.samples_per_second();
    inner.timestamp_helper = Some(AudioTimestampHelper::new(samples_per_second));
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
                "DecryptingAudioDecoder: Subsamples for Buffer do not match".to_owned(),
            );
            inner.state = State::Error;
            finish_decode(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::Failed),
            );
            return;
        }
        (buffer, inner.decryptor.clone(), inner.task_runner.clone())
    };
    let Some(decryptor) = decryptor else {
        return;
    };

    let weak = Rc::downgrade(this);
    let queue_for_callback = queue.clone();
    decryptor.borrow_mut().decrypt_and_decode_audio(
        buffer,
        Box::new(move |status, frames| {
            post(&queue_for_callback, move || {
                if let Some(this) = weak.upgrade() {
                    deliver_frame(&this, status, frames);
                }
            });
        }),
    );
}

/// `DeliverFrame(status, frames)`: the decryptor has decrypted and decoded a
/// buffer.
fn deliver_frame(this: &Rc<RefCell<Inner>>, status: DecryptorStatus, frames: AudioFrames) {
    let mut inner = this.borrow_mut();
    debug_assert_eq!(inner.state, State::PendingDecode);
    debug_assert!(inner.decode_cb.is_some());
    debug_assert!(inner.pending_buffer_to_decode.is_some());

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

    debug_assert_eq!(status == DecryptorStatus::Success, !frames.is_empty());
    let decoder_name = DecryptingAudioDecoder::decoder_name();
    match status {
        DecryptorStatus::Error => {
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Error,
                format!("{decoder_name}: decode error"),
            );
            // As in C++, the state becomes DecodeFinished here. The C++ code has a
            // note that an error state is missing.
            inner.state = State::DecodeFinished;
            finish_decode(
                &mut inner,
                DecoderStatus::from_code(DecoderStatusCodes::Failed),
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
            debug_assert!(!frames.is_empty());
            let eos = scoped_pending_buffer_to_decode
                .as_ref()
                .is_some_and(|buffer| buffer.end_of_stream());
            if !process_decoded_frames(&mut inner, frames) {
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
            log(
                inner.media_log.as_ref(),
                MediaLogMessageLevel::Info,
                format!(
                    "{}: key added, resuming decode",
                    DecryptingAudioDecoder::decoder_name()
                ),
            );
            inner.state = State::PendingDecode;
            drop(inner);
            decode_pending_buffer(this);
        }
        _ => {}
    }
}

/// `ProcessDecodedFrames(frames)`: sets the timestamps of `frames` and passes
/// them to the output callback. Returns false if a frame is shared, so its
/// timestamp cannot be set.
fn process_decoded_frames(inner: &mut Inner, frames: AudioFrames) -> bool {
    for mut frame in frames {
        debug_assert!(!frame.end_of_stream(), "EOS frame returned.");
        debug_assert!(frame.frame_count() > 0, "Empty frame returned.");

        let Some(helper) = inner.timestamp_helper.as_mut() else {
            return false;
        };
        let current_time = helper.get_timestamp();
        // The C++ code logs a message with DVLOG if this is true. DVLOG is not
        // ported.
        let _out_of_sync = is_out_of_sync(current_time, frame.timestamp());

        let frame_count = frame.frame_count();
        let Some(frame_mut) = Rc::get_mut(&mut frame) else {
            return false;
        };
        frame_mut.set_timestamp(current_time);
        helper.add_frames(frame_count);

        if let Some(output_cb) = inner.output_cb.clone() {
            post(&inner.task_runner, move || output_cb(frame));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use media_base_s1::channel_layout::{ChannelLayout, ChannelLayoutConfig};
    use media_base_s1::sample_format::SampleFormat;
    use media_base_s1::timestamp_constants::NO_TIMESTAMP;
    use media_base_s10::decryptor::{AudioDecodeCb, DecoderInitCb, DecryptCb, VideoDecodeCb};
    use media_base_s2::audio_codecs::AudioCodec;
    use media_base_s2::encryption_scheme::EncryptionScheme;
    use media_base_s2::waiting::WaitingReason;
    use media_base_s3::subsample_entry::SubsampleEntry;
    use media_base_s4::media_log_record::MediaLogRecord;
    use media_base_s5::decrypt_config::DecryptConfig;
    use media_base_s5::video_decoder_config::VideoDecoderConfig;
    use media_base_s6::media_log::MediaLogBackend;
    use std::cell::Cell;
    use std::sync::{Arc, Mutex};

    const SAMPLE_RATE: i32 = 44100;
    const FAKE_AUDIO_FRAME_SIZE: i32 = 48;
    const DECODING_DELAY: usize = 3;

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

    /// What the fake decryptor does for each audio buffer.
    /// The decrypt-and-decode function of the fake decryptor.
    type AudioScript = Box<dyn FnMut(&Rc<DecoderBuffer>) -> (DecryptorStatus, AudioFrames)>;

    enum AudioBehavior {
        /// Keeps the callback, so that the test runs it later.
        Pending,
        /// Answers each buffer with the status and frames of the script.
        Script(AudioScript),
    }

    /// A decryptor that does what its behaviour says and counts its calls.
    struct FakeDecryptor {
        init_success: bool,
        init_count: usize,
        deinit_count: usize,
        reset_count: usize,
        audio: AudioBehavior,
        pending_audio_cb: Option<AudioDecodeCb>,
    }

    impl Default for FakeDecryptor {
        fn default() -> Self {
            Self {
                init_success: true,
                init_count: 0,
                deinit_count: 0,
                reset_count: 0,
                audio: AudioBehavior::Script(Box::new(|_| (DecryptorStatus::Error, Vec::new()))),
                pending_audio_cb: None,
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
            // The audio decoder does not call this method.
            decrypt_cb(DecryptorStatus::Error, None);
        }

        fn cancel_decrypt(&mut self, _stream_type: StreamType) {}

        fn initialize_audio_decoder(
            &mut self,
            _config: &AudioDecoderConfig,
            init_cb: DecoderInitCb,
        ) {
            self.init_count += 1;
            init_cb(self.init_success);
        }

        fn initialize_video_decoder(
            &mut self,
            _config: &VideoDecoderConfig,
            init_cb: DecoderInitCb,
        ) {
            // The audio decoder does not call this method.
            init_cb(false);
        }

        fn decrypt_and_decode_audio(
            &mut self,
            encrypted: Rc<DecoderBuffer>,
            audio_decode_cb: AudioDecodeCb,
        ) {
            match &mut self.audio {
                AudioBehavior::Pending => self.pending_audio_cb = Some(audio_decode_cb),
                AudioBehavior::Script(script) => {
                    let (status, frames) = script(&encrypted);
                    audio_decode_cb(status, frames);
                }
            }
        }

        fn decrypt_and_decode_video(
            &mut self,
            _encrypted: Rc<DecoderBuffer>,
            video_decode_cb: VideoDecodeCb,
        ) {
            // The audio decoder does not call this method.
            video_decode_cb(DecryptorStatus::Error, None);
        }

        fn reset_decoder(&mut self, _stream_type: StreamType) {
            self.reset_count += 1;
            if let Some(cb) = self.pending_audio_cb.take() {
                cb(DecryptorStatus::Success, Vec::new());
            }
        }

        fn deinitialize_decoder(&mut self, _stream_type: StreamType) {
            self.deinit_count += 1;
            if let Some(cb) = self.pending_audio_cb.take() {
                cb(DecryptorStatus::Success, Vec::new());
            }
        }
    }

    fn new_frame() -> Rc<AudioBuffer> {
        Rc::new(AudioBuffer::create_empty_buffer(
            ChannelLayout::Stereo,
            2,
            SAMPLE_RATE,
            FAKE_AUDIO_FRAME_SIZE,
            NO_TIMESTAMP,
        ))
    }

    /// The decrypt-and-decode behaviour of the C++ test: a decoding delay of
    /// `DECODING_DELAY` buffers, and then a flush at end of stream.
    fn delayed_decoding(frames_in_decryptor: Rc<Cell<usize>>) -> AudioBehavior {
        let mut calls = 0;
        AudioBehavior::Script(Box::new(move |encrypted| {
            calls += 1;
            if !encrypted.end_of_stream() {
                frames_in_decryptor.set(frames_in_decryptor.get() + 1);
            }
            if calls <= DECODING_DELAY || frames_in_decryptor.get() == 0 {
                return (DecryptorStatus::NeedMoreData, Vec::new());
            }
            frames_in_decryptor.set(frames_in_decryptor.get() - 1);
            (DecryptorStatus::Success, vec![new_frame()])
        }))
    }

    fn encrypted_config(
        codec: AudioCodec,
        format: SampleFormat,
        layout: ChannelLayout,
        rate: i32,
        scheme: EncryptionScheme,
    ) -> AudioDecoderConfig {
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            codec,
            format,
            ChannelLayoutConfig::from_layout(layout),
            rate,
            &[],
            scheme,
            TimeDelta::ZERO,
            0,
        );
        config
    }

    fn vorbis_config() -> AudioDecoderConfig {
        encrypted_config(
            AudioCodec::Vorbis,
            SampleFormat::PlanarF32,
            ChannelLayout::Stereo,
            SAMPLE_RATE,
            EncryptionScheme::Cenc,
        )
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

    /// `CreateMismatchedBufferForTest()`: the subsamples do not add up to the
    /// size of the buffer.
    fn create_mismatched_buffer() -> Rc<DecoderBuffer> {
        let data = [42, 22, 26, 13, 7, 16, 8, 2];
        let mut buffer = DecoderBuffer::copy_from(&data);
        buffer.set_timestamp(TimeDelta::from_secs(42));
        buffer.set_duration(TimeDelta::from_secs(64));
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

    /// The fixture of the C++ `DecryptingAudioDecoderTest`.
    struct Fixture {
        queue: TaskQueue,
        messages: Messages,
        /// The root log. The decoder's clone stops working when it is dropped.
        _media_log: MediaLog,
        decryptor: Rc<RefCell<FakeDecryptor>>,
        cdm: Rc<RefCell<FakeCdm>>,
        /// Whether the CDM has a decryptor. The C++ test sets this with `GetDecryptor()`.
        cdm_has_decryptor: bool,
        decoder: Option<DecryptingAudioDecoder>,
        frames: Rc<RefCell<Vec<Rc<AudioBuffer>>>>,
        init_results: Rc<RefCell<Vec<Option<DecoderStatusCodes>>>>,
        decode_results: Rc<RefCell<Vec<Option<DecoderStatusCodes>>>>,
        waiting: Rc<RefCell<Vec<WaitingReason>>>,
        reset_count: Rc<RefCell<usize>>,
        config: AudioDecoderConfig,
        encrypted: Rc<DecoderBuffer>,
        /// The frames that the fake decryptor holds, for `delayed_decoding`.
        frames_in_decryptor: Rc<Cell<usize>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let messages = Messages::default();
            let media_log = MediaLog::with_backend(Box::new(RecordingBackend(messages.clone())));
            let decoder = DecryptingAudioDecoder::new(queue.clone(), Some(&media_log));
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
                config: AudioDecoderConfig::default(),
                encrypted: create_fake_encrypted_buffer(),
                frames_in_decryptor: Rc::default(),
            }
        }

        fn decoder(&mut self) -> &mut DecryptingAudioDecoder {
            self.decoder
                .get_or_insert_with(|| DecryptingAudioDecoder::new(self.queue.clone(), None))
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

        /// `Initialize()` with the vorbis config, and a decryptor that
        /// initializes.
        fn initialize(&mut self) {
            self.set_cdm_type(true);
            let config = vorbis_config();
            self.initialize_and_expect_result(&config, true);
        }

        /// `InitializeAndExpectResult(config, success)`.
        fn initialize_and_expect_result(&mut self, config: &AudioDecoderConfig, success: bool) {
            self.config = config.clone();
            let cdm: SharedCdmContext = self.cdm.clone();
            let shared: SharedDecryptor = self.decryptor.clone();
            let decryptor: Option<SharedDecryptor> = if self.cdm_has_decryptor {
                Some(shared)
            } else {
                None
            };
            let init_cb = self.init_cb();
            let output_cb = self.output_cb();
            let waiting_cb = self.waiting_cb();
            self.decoder().initialize(
                config,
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

        /// `ReinitializeConfigChange(new_config)`: starts a new initialization
        /// with `new_config`. The caller runs the queue.
        fn reinitialize_config_change(&mut self, new_config: &AudioDecoderConfig) {
            let cdm: SharedCdmContext = self.cdm.clone();
            let shared: SharedDecryptor = self.decryptor.clone();
            let decryptor = Some(shared);
            let init_cb = self.init_cb();
            let output_cb = self.output_cb();
            let waiting_cb = self.waiting_cb();
            self.decoder().initialize(
                new_config,
                Some(&cdm),
                decryptor,
                init_cb,
                output_cb,
                waiting_cb,
            );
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
            self.decryptor.borrow_mut().audio =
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
            self.decode_and_expect(
                Rc::new(DecoderBuffer::create_eos_buffer(None)),
                DecoderStatusCodes::Ok,
            );
            assert_eq!(self.frames.borrow().len(), before + DECODING_DELAY);
            assert_eq!(self.frames_in_decryptor.get(), 0);
        }

        /// `EnterPendingDecodeState()`: the decryptor keeps the callback.
        fn enter_pending_decode_state(&mut self) {
            self.decryptor.borrow_mut().audio = AudioBehavior::Pending;
            let encrypted = Rc::clone(&self.encrypted);
            self.decode_pending(encrypted);
            assert!(self.decryptor.borrow().pending_audio_cb.is_some());
        }

        /// `EnterWaitingForKeyState()`.
        fn enter_waiting_for_key_state(&mut self) {
            self.decryptor.borrow_mut().audio =
                AudioBehavior::Script(Box::new(|_| (DecryptorStatus::NoKey, Vec::new())));
            let encrypted = Rc::clone(&self.encrypted);
            self.decode_pending(encrypted);
            assert_eq!(
                self.waiting.borrow().as_slice(),
                &[WaitingReason::NoDecryptionKey]
            );
        }

        /// `Reset()`: resets the decoder, and checks that the reset closure ran.
        fn reset(&mut self) {
            let reset_count = Rc::clone(&self.reset_count);
            let before = *self.reset_count.borrow();
            self.decoder().reset(Box::new(move || {
                *reset_count.borrow_mut() += 1;
            }));
            self.queue.run_until_idle();
            assert_eq!(*self.reset_count.borrow(), before + 1);
        }

        /// Sends `event` from the CDM to the decoder.
        fn send_cdm_event(&mut self, event: CdmEvent) {
            let cb = self.cdm.borrow().event_cb.clone();
            if let Some(cb) = cb {
                cb(event);
            }
            self.queue.run_until_idle();
        }
    }

    impl Drop for Fixture {
        /// `Destroy()`: the decoder is released, and its pending callbacks run.
        fn drop(&mut self) {
            self.decoder.take();
            self.queue.run_until_idle();
        }
    }

    #[test]
    fn initialize_normal() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        assert_eq!(fixture.decryptor.borrow().init_count, 1);
        assert!(fixture.cdm.borrow().event_cb.is_some());
    }

    #[test]
    fn initialize_invalid_audio_config() {
        let mut fixture = Fixture::new();
        let mut config = AudioDecoderConfig::default();
        config.initialize(
            AudioCodec::Unknown,
            SampleFormat::Unknown,
            ChannelLayoutConfig::stereo(),
            0,
            &[],
            EncryptionScheme::Cenc,
            TimeDelta::ZERO,
            0,
        );
        fixture.initialize_and_expect_result(&config, false);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::UnsupportedCodec)]
        );
    }

    #[test]
    fn initialize_unsupported_audio_config() {
        let mut fixture = Fixture::new();
        fixture.set_cdm_type(true);
        fixture.decryptor.borrow_mut().init_success = false;
        fixture.initialize_and_expect_result(&vorbis_config(), false);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::FailedToCreateDecoder)]
        );
        assert!(fixture.cdm.borrow().event_cb.is_some());
    }

    #[test]
    fn initialize_cdm_without_decryptor() {
        let mut fixture = Fixture::new();
        fixture.set_cdm_type(false);
        fixture.initialize_and_expect_result(&vorbis_config(), false);
        assert_eq!(
            fixture.init_results.borrow().as_slice(),
            &[Some(DecoderStatusCodes::UnsupportedEncryptionMode)]
        );
        assert!(fixture.cdm.borrow().event_cb.is_none());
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
        fixture.decryptor.borrow_mut().audio =
            AudioBehavior::Script(Box::new(|_| (DecryptorStatus::Error, Vec::new())));
        fixture.decode_and_expect(create_mismatched_buffer(), DecoderStatusCodes::Failed);
        assert!(
            fixture.messages_contain("DecryptingAudioDecoder: Subsamples for Buffer do not match")
        );
    }

    #[test]
    fn decrypt_and_decode_decode_error() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.decryptor.borrow_mut().audio =
            AudioBehavior::Script(Box::new(|_| (DecryptorStatus::Error, Vec::new())));
        let encrypted = Rc::clone(&fixture.encrypted);
        fixture.decode_and_expect(encrypted, DecoderStatusCodes::Failed);
        assert!(fixture.messages_contain("DecryptingAudioDecoder: decode error"));
    }

    #[test]
    fn decrypt_and_decode_multiple_frames() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        let mut calls = 0;
        fixture.decryptor.borrow_mut().audio = AudioBehavior::Script(Box::new(move |_| {
            calls += 1;
            if calls == 1 {
                (
                    DecryptorStatus::Success,
                    vec![new_frame(), new_frame(), new_frame()],
                )
            } else {
                (DecryptorStatus::NeedMoreData, Vec::new())
            }
        }));
        let encrypted = Rc::clone(&fixture.encrypted);
        fixture.decode_and_expect(encrypted, DecoderStatusCodes::Ok);
        assert_eq!(fixture.frames.borrow().len(), 3);
    }

    #[test]
    fn decrypt_and_decode_end_of_stream() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_normal_decoding_state();
        fixture.enter_end_of_stream_state();
    }

    #[test]
    fn reinitialize_encrypted_to_encrypted() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        // The new config is different from the initial config in bytes per
        // channel, channel layout and samples per second.
        let new_config = encrypted_config(
            AudioCodec::Vorbis,
            SampleFormat::PlanarS16,
            ChannelLayout::FiveOne,
            88200,
            EncryptionScheme::Cenc,
        );
        assert_ne!(
            new_config.bytes_per_channel(),
            fixture.config.bytes_per_channel()
        );
        assert_ne!(new_config.channel_layout(), fixture.config.channel_layout());
        assert_ne!(
            new_config.samples_per_second(),
            fixture.config.samples_per_second()
        );
        assert!(new_config.is_encrypted());
        fixture.reinitialize_config_change(&new_config);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.decryptor.borrow().deinit_count, 1);
        assert_eq!(fixture.decryptor.borrow().init_count, 2);
        assert_eq!(
            fixture.init_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Ok))
        );
    }

    #[test]
    fn reinitialize_encrypted_to_clear() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        let new_config = encrypted_config(
            AudioCodec::Vorbis,
            SampleFormat::PlanarS16,
            ChannelLayout::FiveOne,
            88200,
            EncryptionScheme::Unencrypted,
        );
        assert_ne!(
            new_config.bytes_per_channel(),
            fixture.config.bytes_per_channel()
        );
        assert_ne!(new_config.channel_layout(), fixture.config.channel_layout());
        assert_ne!(
            new_config.samples_per_second(),
            fixture.config.samples_per_second()
        );
        assert!(!new_config.is_encrypted());
        fixture.reinitialize_config_change(&new_config);
        fixture.queue.run_until_idle();
        assert_eq!(fixture.decryptor.borrow().deinit_count, 1);
        assert_eq!(
            fixture.init_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Ok))
        );
    }

    #[test]
    fn key_added_during_waiting_for_key() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_waiting_for_key_state();
        assert!(fixture.messages_contain("DecryptingAudioDecoder: no key for key"));

        fixture.decryptor.borrow_mut().audio =
            AudioBehavior::Script(Box::new(|_| (DecryptorStatus::Success, vec![new_frame()])));
        fixture.send_cdm_event(CdmEvent::HasAdditionalUsableKey);
        assert_eq!(fixture.frames.borrow().len(), 1);
        assert_eq!(
            fixture.decode_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Ok))
        );
        assert!(fixture.messages_contain("DecryptingAudioDecoder: key added, resuming decode"));
    }

    #[test]
    fn key_added_during_pending_decode() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_pending_decode_state();

        fixture.decryptor.borrow_mut().audio =
            AudioBehavior::Script(Box::new(|_| (DecryptorStatus::Success, vec![new_frame()])));
        // The audio decode callback is returned after the correct decryption
        // key is added.
        fixture.send_cdm_event(CdmEvent::HasAdditionalUsableKey);
        let cb = fixture.decryptor.borrow_mut().pending_audio_cb.take();
        if let Some(cb) = cb {
            cb(DecryptorStatus::NoKey, Vec::new());
        }
        fixture.queue.run_until_idle();
        assert!(fixture.messages_contain("DecryptingAudioDecoder: no key for key"));
        assert_eq!(fixture.frames.borrow().len(), 1);
        assert_eq!(
            fixture.decode_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Ok))
        );
        assert!(fixture.messages_contain("DecryptingAudioDecoder: key was added, resuming decode"));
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
            fixture.decode_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Aborted))
        );
    }

    #[test]
    fn reset_during_waiting_for_key() {
        let mut fixture = Fixture::new();
        fixture.initialize();
        fixture.enter_waiting_for_key_state();
        assert!(fixture.messages_contain("DecryptingAudioDecoder: no key for key"));
        fixture.reset();
        assert_eq!(
            fixture.decode_results.borrow().last().copied(),
            Some(Some(DecoderStatusCodes::Aborted))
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
}
