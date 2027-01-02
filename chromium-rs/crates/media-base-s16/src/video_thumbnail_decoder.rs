// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_thumbnail_decoder.h` and `.cc`.
//!
//! `VideoThumbnailDecoder` decodes one video frame of an encoded packet, for
//! thumbnail generation. After the first output frame, or after a failure, the
//! callback runs once, as a task of the queue given to
//! [`VideoThumbnailDecoder::start`].
//!
//! The decoder calls are not nested. A call that the port would make while
//! the decoder is in a call (for example the end of stream buffer, from a
//! decode callback that runs during `decode`) is made when that call returns.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use media_base_s2::waiting::WaitingReason;
use media_base_s5::decoder_buffer::DecoderBuffer;
use media_base_s5::video_decoder_config::VideoDecoderConfig;
use media_base_s6::decoder_status::DecoderStatus;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_decoder::{DecodeCb, InitCb, OutputCb, VideoDecoder};

/// Receives the decoded frame, or `None` when decoding failed.
pub type VideoFrameCallback = Box<dyn FnOnce(Option<Rc<VideoFrame>>)>;

/// A decoder call that is waiting to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Decodes the encoded data.
    DecodeEncodedData,
    /// Flushes the decoder with an end of stream buffer.
    DecodeEndOfStream,
}

/// The state that the decoder callbacks share.
struct Shared {
    config: VideoDecoderConfig,
    // The demuxed, encoded video frame waiting to be decoded.
    encoded_data: Vec<u8>,
    // `None` once the callback has been given its frame.
    video_frame_callback: Option<VideoFrameCallback>,
    // Runs the callback, as `BindPostTaskToCurrentDefault` does.
    task_queue: Option<TaskQueue>,
    // True while the decoder is in a call, which may run callbacks.
    in_decoder_call: bool,
    // Decoder calls that are waiting for `in_decoder_call` to end.
    pending: VecDeque<Step>,
}

/// Class to decode a single video frame for video thumbnail generation.
pub struct VideoThumbnailDecoder {
    // The decoder that does the actual decoding.
    decoder: Rc<RefCell<Box<dyn VideoDecoder>>>,
    shared: Rc<RefCell<Shared>>,
}

impl VideoThumbnailDecoder {
    /// Creates the thumbnail decoder with `decoder` that performs the actual
    /// work. `encoded_data` is the encoded frame extracted with ffmpeg.
    ///
    /// # Panics
    ///
    /// Panics when `encoded_data` is empty or `config` is not valid, as the C++
    /// DCHECKs do.
    pub fn new(
        decoder: Box<dyn VideoDecoder>,
        config: VideoDecoderConfig,
        encoded_data: Vec<u8>,
    ) -> Self {
        assert!(!encoded_data.is_empty());
        assert!(config.is_valid_config());
        Self {
            decoder: Rc::new(RefCell::new(decoder)),
            shared: Rc::new(RefCell::new(Shared {
                config,
                encoded_data,
                video_frame_callback: None,
                task_queue: None,
                in_decoder_call: false,
                pending: VecDeque::new(),
            })),
        }
    }

    /// Starts to decode the video frame. `video_frame_callback` runs as a task
    /// of `task_queue`, with the frame or with `None`.
    ///
    /// # Panics
    ///
    /// Panics when called twice.
    pub fn start(&mut self, task_queue: TaskQueue, video_frame_callback: VideoFrameCallback) {
        {
            let mut shared = self.shared.borrow_mut();
            assert!(shared.video_frame_callback.is_none(), "start called twice");
            shared.video_frame_callback = Some(video_frame_callback);
            shared.task_queue = Some(task_queue);
        }

        let init_weak = Rc::downgrade(&self.decoder);
        let init_shared = Rc::downgrade(&self.shared);
        let init_cb: InitCb = Box::new(move |status| {
            if let (Some(decoder), Some(shared)) = (init_weak.upgrade(), init_shared.upgrade()) {
                on_video_decoder_initialized(&decoder, &shared, status);
            }
        });

        let output_weak = Rc::downgrade(&self.shared);
        let output_cb: OutputCb = Rc::new(move |frame| {
            if let Some(shared) = output_weak.upgrade() {
                on_video_frame_decoded(&shared, frame);
            }
        });

        let config = self.shared.borrow().config.clone();
        let waiting_cb: media_base_s2::waiting::WaitingCb = Rc::new(|_: WaitingReason| {});

        self.call_decoder(|decoder| {
            decoder.initialize(&config, false, None, init_cb, output_cb, waiting_cb);
        });
    }

    /// Runs `call` on the decoder, then the decoder calls that were waiting for
    /// it to end.
    fn call_decoder(&self, call: impl FnOnce(&mut dyn VideoDecoder)) {
        {
            let mut decoder = self.decoder.borrow_mut();
            self.shared.borrow_mut().in_decoder_call = true;
            call(decoder.as_mut());
            self.shared.borrow_mut().in_decoder_call = false;
        }
        run_pending(&self.decoder, &self.shared);
    }
}

/// Runs the decoder calls that were waiting, while no decoder call is active.
fn run_pending(decoder: &Rc<RefCell<Box<dyn VideoDecoder>>>, shared: &Rc<RefCell<Shared>>) {
    loop {
        let step = {
            let mut state = shared.borrow_mut();
            if state.in_decoder_call {
                return;
            }
            match state.pending.pop_front() {
                Some(step) => step,
                None => return,
            }
        };
        let buffer = match step {
            Step::DecodeEncodedData => {
                let mut state = shared.borrow_mut();
                let buffer = DecoderBuffer::copy_from(&state.encoded_data);
                state.encoded_data.clear();
                buffer
            }
            Step::DecodeEndOfStream => DecoderBuffer::create_eos_buffer(None),
        };
        let decode_weak = Rc::downgrade(decoder);
        let decode_shared = Rc::downgrade(shared);
        let decode_cb: DecodeCb = Box::new(move |status| {
            if let (Some(decoder), Some(shared)) = (decode_weak.upgrade(), decode_shared.upgrade())
            {
                match step {
                    Step::DecodeEncodedData => on_video_buffer_decoded(&decoder, &shared, status),
                    Step::DecodeEndOfStream => on_eos_buffer_decoded(&shared, status),
                }
            }
        });
        {
            let mut decoder_ref = decoder.borrow_mut();
            shared.borrow_mut().in_decoder_call = true;
            // `VideoDecoder::decode` takes `Arc<DecoderBuffer>`.
            #[allow(clippy::arc_with_non_send_sync)]
            let shared_buffer = Arc::new(buffer);
            decoder_ref.decode(shared_buffer, decode_cb);
            shared.borrow_mut().in_decoder_call = false;
        }
    }
}

/// `OnVideoDecoderInitialized`.
fn on_video_decoder_initialized(
    decoder: &Rc<RefCell<Box<dyn VideoDecoder>>>,
    shared: &Rc<RefCell<Shared>>,
    status: DecoderStatus,
) {
    if !status.is_ok() {
        notify_complete(shared, None);
        return;
    }
    shared
        .borrow_mut()
        .pending
        .push_back(Step::DecodeEncodedData);
    run_pending(decoder, shared);
}

/// `OnVideoBufferDecoded`.
fn on_video_buffer_decoded(
    decoder: &Rc<RefCell<Box<dyn VideoDecoder>>>,
    shared: &Rc<RefCell<Shared>>,
    status: DecoderStatus,
) {
    if shared.borrow().video_frame_callback.is_none() {
        // The output callback may run before the decode callback, so skip the
        // end of stream handling if so.
        return;
    }
    if !status.is_ok() {
        notify_complete(shared, None);
        return;
    }
    // Enqueue end of stream, since only one video frame is needed for a
    // thumbnail.
    shared
        .borrow_mut()
        .pending
        .push_back(Step::DecodeEndOfStream);
    run_pending(decoder, shared);
}

/// `OnEosBufferDecoded`.
fn on_eos_buffer_decoded(shared: &Rc<RefCell<Shared>>, status: DecoderStatus) {
    if shared.borrow().video_frame_callback.is_none() {
        // The output callback may run before the decode callback, so skip this
        // step if so.
        return;
    }
    if !status.is_ok() {
        notify_complete(shared, None);
    }
}

/// `OnVideoFrameDecoded`: some codecs generate several outputs per input.
fn on_video_frame_decoded(shared: &Rc<RefCell<Shared>>, frame: Rc<VideoFrame>) {
    if shared.borrow().video_frame_callback.is_some() {
        notify_complete(shared, Some(frame));
    }
}

/// `NotifyComplete`: runs the callback with `frame`, as a task of the queue.
fn notify_complete(shared: &Rc<RefCell<Shared>>, frame: Option<Rc<VideoFrame>>) {
    let (callback, queue) = {
        let mut state = shared.borrow_mut();
        let callback = state
            .video_frame_callback
            .take()
            .expect("NotifyComplete called after the callback ran");
        (callback, state.task_queue.clone())
    };
    // The callback runs as a task, since the decoder may be destroyed when it
    // returns.
    match queue {
        Some(queue) => {
            queue.post(move || callback(frame));
        }
        None => callback(frame),
    }
}

#[cfg(test)]
#[path = "video_thumbnail_decoder_tests.rs"]
mod tests;
