// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/video_encoder_fallback.h` and
//! `media/video/video_encoder_fallback.cc`.
//!
//! [`VideoEncoderFallback`] is a proxy encoder. It delegates all work to the
//! main encoder until that fails, then it creates a fallback encoder and
//! delegates to it.
//!
//! The C++ class holds a `WeakPtr` to itself in its callbacks. Here the state
//! is in an `Rc<RefCell<Inner>>`, and the callbacks hold a `Weak` to it. No
//! `RefCell` borrow is held while an encoder or a callback runs. The encoder
//! is taken out of its slot during each call, and put back afterwards. A call
//! that replaces the encoder during its own run bumps a generation number, and
//! the old encoder is then dropped instead of put back.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s5::encoder_status::{EncoderStatus, EncoderStatusCodes};
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_encoder::{
    CodecDescription, EncodeOptions, EncoderInfoCb, EncoderStatusCb, Options, OutputCb,
    PendingEncode, VideoEncoder, VideoEncoderBase, VideoEncoderOutput,
};
use net_url_request_s2::video_encoder_info::VideoEncoderInfo;

/// The encoders that this proxy can wrap.
pub type Encoder = dyn VideoEncoder<EncoderInfo = VideoEncoderInfo>;

/// `CreateFallbackCB`: creates the fallback encoder. It runs at most once.
pub type CreateFallbackCb = Box<dyn FnOnce() -> Result<Box<Encoder>, EncoderStatus>>;

/// `VideoEncoderFallback::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Initial state. The main encoder is ready or being used.
    MainEncoder,
    /// Initialize() or Encode() on the main encoder failed, and the fallback
    /// encoder is being initialized.
    InitializingFallbackEncoder,
    /// The fallback encoder is being used.
    FallbackEncoder,
    /// Transition from the main encoder when no fallback encoder is available,
    /// or when the fallback encoder fails.
    Error,
}

/// The state that the callbacks share.
struct Inner {
    encoder: Option<Box<Encoder>>,
    /// Incremented each time the encoder slot is replaced. See the module
    /// comment.
    encoder_generation: u64,
    state: State,
    /// Pending encodes that are retried once the fallback encoder is
    /// initialized.
    encodes_to_retry: Vec<PendingEncode>,
    pending_flush_cb: Option<EncoderStatusCb>,
    create_fallback_cb: Option<CreateFallbackCb>,
    info_cb: Option<EncoderInfoCb<VideoEncoderInfo>>,
    output_cb: Option<OutputCb>,
    profile: VideoCodecProfile,
    options: Options,
}

/// A proxy video encoder that falls back to another encoder on failure.
pub struct VideoEncoderFallback {
    inner: Rc<RefCell<Inner>>,
    base: VideoEncoderBase,
}

/// Runs the done callback of `pending` with `status`, if it has not run yet.
fn run_done(pending: &mut PendingEncode, status: EncoderStatus) {
    if let Some(done) = pending.done_callback.take() {
        done(status);
    }
}

/// Takes the encoder out of the slot. Returns it with the generation it had.
fn take_encoder(inner: &RefCell<Inner>) -> Option<(Box<Encoder>, u64)> {
    let mut inner = inner.borrow_mut();
    let generation = inner.encoder_generation;
    inner.encoder.take().map(|encoder| (encoder, generation))
}

/// Puts an encoder back if the slot is still empty and no replacement happened
/// since it was taken. Otherwise the encoder is dropped.
fn return_encoder(inner: &RefCell<Inner>, encoder: Box<Encoder>, generation: u64) {
    let mut inner = inner.borrow_mut();
    if inner.encoder.is_none() && inner.encoder_generation == generation {
        inner.encoder = Some(encoder);
    }
}

/// Replaces the encoder, as `encoder_.reset()` and `encoder_ = ...` do in C++.
/// The old encoder is dropped after the borrow ends.
fn replace_encoder(inner: &RefCell<Inner>, encoder: Option<Box<Encoder>>) {
    let old = {
        let mut inner = inner.borrow_mut();
        inner.encoder_generation += 1;
        std::mem::replace(&mut inner.encoder, encoder)
    };
    drop(old);
}

/// `CallInfo`: forwards the encoder info to the client, if it has set a callback.
fn call_info(inner: &RefCell<Inner>, info: &VideoEncoderInfo) {
    let cb = inner.borrow().info_cb.clone();
    if let Some(cb) = cb {
        cb(info);
    }
}

/// `CallOutput`: forwards an encoded output to the client. The C++ dereferences
/// `output_cb_` without a check. The port does nothing when no callback is set.
fn call_output(inner: &RefCell<Inner>, output: VideoEncoderOutput, desc: Option<CodecDescription>) {
    let cb = inner.borrow().output_cb.clone();
    if let Some(cb) = cb {
        cb(output, desc);
    }
}

fn info_bound(weak: Weak<RefCell<Inner>>) -> EncoderInfoCb<VideoEncoderInfo> {
    Rc::new(move |info: &VideoEncoderInfo| {
        if let Some(inner) = weak.upgrade() {
            call_info(&inner, info);
        }
    })
}

fn output_bound(weak: Weak<RefCell<Inner>>) -> OutputCb {
    Rc::new(
        move |output: VideoEncoderOutput, desc: Option<CodecDescription>| {
            if let Some(inner) = weak.upgrade() {
                call_output(&inner, output, desc);
            }
        },
    )
}

/// `FallbackInitialize`: creates the fallback encoder and initializes it.
fn fallback_initialize(inner: &Rc<RefCell<Inner>>, init_done_cb: EncoderStatusCb) {
    debug_assert_eq!(inner.borrow().state, State::MainEncoder);
    replace_encoder(inner, None);
    let create = inner.borrow_mut().create_fallback_cb.take();
    let fallback = match create.map(|create| create()) {
        Some(Ok(fallback)) => fallback,
        // Without a create callback, there is no fallback encoder.
        Some(Err(_)) | None => {
            inner.borrow_mut().state = State::Error;
            init_done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderInitializationError,
            ));
            return;
        }
    };
    let (profile, options) = {
        let mut state = inner.borrow_mut();
        state.state = State::InitializingFallbackEncoder;
        (state.profile, state.options.clone())
    };
    replace_encoder(inner, Some(fallback));

    // The client may call Encode() or Flush() from within `init_done_cb`, so
    // the state is updated before the callback runs.
    let weak = Rc::downgrade(inner);
    let complete_cb: EncoderStatusCb = Box::new(move |status| {
        // `self` may have been destroyed while the fallback encoder was
        // initializing. Then nothing runs.
        let Some(inner) = weak.upgrade() else {
            return;
        };
        inner.borrow_mut().state = State::FallbackEncoder;
        init_done_cb(status);
    });

    let info_cb = info_bound(Rc::downgrade(inner));
    let output_cb = output_bound(Rc::downgrade(inner));
    if let Some((mut encoder, generation)) = take_encoder(inner) {
        encoder.initialize(profile, &options, info_cb, output_cb, complete_cb);
        return_encoder(inner, encoder, generation);
    }
}

/// `FallbackEncode`: an encode of the main encoder failed with `status`. The
/// fallback encoder is created, and the encode is retried on it.
fn fallback_encode(inner: &Rc<RefCell<Inner>>, mut args: PendingEncode, status: EncoderStatus) {
    let state = inner.borrow().state;
    // The first frame on which the main encoder's Encode() returns an error.
    if state == State::MainEncoder {
        replace_encoder(inner, None);
        let create = inner.borrow_mut().create_fallback_cb.take();
        let fallback = match create.map(|create| create()) {
            Some(Ok(fallback)) => fallback,
            Some(Err(_)) | None => {
                inner.borrow_mut().state = State::Error;
                // The C++ passes `main_encoder_status.code()`, so the message
                // of the status is dropped and only its code is kept.
                let code_only = status
                    .code()
                    .map_or_else(|| status.clone(), EncoderStatus::from_code);
                run_done(&mut args, code_only);
                let flush = inner.borrow_mut().pending_flush_cb.take();
                if let Some(flush) = flush {
                    flush(EncoderStatus::from_code(
                        EncoderStatusCodes::EncoderFailedFlush,
                    ));
                }
                return;
            }
        };
        let (profile, options) = {
            let mut state = inner.borrow_mut();
            state.state = State::InitializingFallbackEncoder;
            (state.profile, state.options.clone())
        };
        replace_encoder(inner, Some(fallback));

        let weak = Rc::downgrade(inner);
        let init_completed: EncoderStatusCb = Box::new(move |init_status| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            fallback_init_completed(&inner, args, init_status);
        });
        let info_cb = info_bound(Rc::downgrade(inner));
        let output_cb = output_bound(Rc::downgrade(inner));
        if let Some((mut encoder, generation)) = take_encoder(inner) {
            encoder.initialize(profile, &options, info_cb, output_cb, init_completed);
            return_encoder(inner, encoder, generation);
        }
        return;
    }
    debug_assert_eq!(state, State::InitializingFallbackEncoder);
    inner.borrow_mut().encodes_to_retry.push(args);
}

/// `FallbackInitCompleted`: the fallback encoder is initialized with `status`.
/// The encodes that failed on the main encoder, and the ones that came while
/// the fallback encoder was starting, are sent to the fallback encoder.
fn fallback_init_completed(inner: &Rc<RefCell<Inner>>, args: PendingEncode, status: EncoderStatus) {
    inner.borrow_mut().state = State::FallbackEncoder;

    let mut retry = std::mem::take(&mut inner.borrow_mut().encodes_to_retry);
    retry.insert(0, args);
    if status.is_ok() {
        for mut encode in retry {
            let options = encode.options.clone();
            let Some(frame) = encode.frame.take() else {
                run_done(
                    &mut encode,
                    EncoderStatus::from_code(EncoderStatusCodes::EncoderFailedEncode),
                );
                continue;
            };
            match take_encoder(inner) {
                Some((mut encoder, generation)) => {
                    encoder.encode(frame, &options, take_done(&mut encode));
                    return_encoder(inner, encoder, generation);
                }
                None => {
                    run_done(
                        &mut encode,
                        EncoderStatus::from_code(EncoderStatusCodes::EncoderFailedEncode),
                    );
                }
            }
        }
        let has_flush = inner.borrow().pending_flush_cb.is_some();
        if has_flush {
            flush_encoder(inner);
        }
    } else {
        inner.borrow_mut().state = State::Error;
        for mut encode in retry {
            run_done(&mut encode, status.clone());
        }
        let flush = inner.borrow_mut().pending_flush_cb.take();
        if let Some(flush) = flush {
            flush(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderFailedFlush,
            ));
        }
    }
}

/// Moves the done callback out of a pending encode, so that the encoder can
/// own it. A missing callback becomes one that does nothing.
fn take_done(pending: &mut PendingEncode) -> EncoderStatusCb {
    pending
        .done_callback
        .take()
        .unwrap_or_else(|| Box::new(|_status| {}))
}

/// Sends the pending flush to the current encoder, as `Flush()` does in C++,
/// with the state at the time of the call.
fn flush_encoder(inner: &Rc<RefCell<Inner>>) {
    let initial_state = inner.borrow().state;
    let weak = Rc::downgrade(inner);
    let done: EncoderStatusCb = Box::new(move |status| {
        if let Some(inner) = weak.upgrade() {
            on_encoder_flush_done(&inner, initial_state, status);
        }
    });
    if let Some((mut encoder, generation)) = take_encoder(inner) {
        encoder.flush(done);
        return_encoder(inner, encoder, generation);
    }
}

/// `OnEncoderFlushDone`: the flush of the encoder in `initial_state` finished.
fn on_encoder_flush_done(inner: &Rc<RefCell<Inner>>, initial_state: State, status: EncoderStatus) {
    if initial_state != inner.borrow().state {
        // Ignore stale flush completions from a previous encoder before fallback.
        return;
    }
    let flush = inner.borrow_mut().pending_flush_cb.take();
    if let Some(flush) = flush {
        flush(status);
    }
}

impl VideoEncoderFallback {
    /// Creates the proxy with `main_encoder`. `create_fallback_cb` creates the
    /// fallback encoder when the main one fails.
    pub fn new(main_encoder: Box<Encoder>, create_fallback_cb: CreateFallbackCb) -> Self {
        let inner = Inner {
            encoder: Some(main_encoder),
            encoder_generation: 0,
            state: State::MainEncoder,
            encodes_to_retry: Vec::new(),
            pending_flush_cb: None,
            create_fallback_cb: Some(create_fallback_cb),
            info_cb: None,
            output_cb: None,
            profile: VideoCodecProfile::default(),
            options: Options::default(),
        };
        Self {
            inner: Rc::new(RefCell::new(inner)),
            base: VideoEncoderBase::new(),
        }
    }
}

impl VideoEncoder for VideoEncoderFallback {
    type EncoderInfo = VideoEncoderInfo;

    fn base(&self) -> &VideoEncoderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut VideoEncoderBase {
        &mut self.base
    }

    fn initialize(
        &mut self,
        profile: VideoCodecProfile,
        options: &Options,
        info_cb: EncoderInfoCb<VideoEncoderInfo>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    ) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.info_cb = Some(info_cb);
            inner.output_cb = Some(output_cb);
            inner.profile = profile;
            inner.options = options.clone();
        }

        let weak = Rc::downgrade(&self.inner);
        let init_done: EncoderStatusCb = Box::new(move |status| {
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if status.is_ok() {
                done_cb(status);
                return;
            }
            fallback_initialize(&inner, done_cb);
        });

        let info = info_bound(Rc::downgrade(&self.inner));
        let output = output_bound(Rc::downgrade(&self.inner));
        match take_encoder(&self.inner) {
            Some((mut encoder, generation)) => {
                encoder.initialize(profile, options, info, output, init_done);
                return_encoder(&self.inner, encoder, generation);
            }
            None => init_done(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderInitializationError,
            )),
        }
    }

    fn encode(&mut self, frame: Rc<VideoFrame>, options: &EncodeOptions, done_cb: EncoderStatusCb) {
        let state = self.inner.borrow().state;
        if state == State::Error {
            done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderFailedEncode,
            ));
            return;
        }

        if state == State::InitializingFallbackEncoder {
            self.inner
                .borrow_mut()
                .encodes_to_retry
                .push(PendingEncode {
                    done_callback: Some(done_cb),
                    frame: Some(frame),
                    options: options.clone(),
                });
            return;
        }

        let mut done_cb = done_cb;
        if state == State::MainEncoder {
            let args = PendingEncode {
                done_callback: Some(done_cb),
                frame: Some(Rc::clone(&frame)),
                options: options.clone(),
            };
            let weak = Rc::downgrade(&self.inner);
            done_cb = Box::new(move |status| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                let mut args = args;
                if inner.borrow().state == State::Error {
                    // The fallback happened for a prior frame, and its creation or
                    // initialization failed.
                    run_done(
                        &mut args,
                        EncoderStatus::from_code(EncoderStatusCodes::EncoderFailedEncode),
                    );
                    return;
                }
                if status.is_ok() {
                    run_done(&mut args, status);
                    return;
                }
                fallback_encode(&inner, args, status);
            });
        }

        match take_encoder(&self.inner) {
            Some((mut encoder, generation)) => {
                encoder.encode(frame, options, done_cb);
                return_encoder(&self.inner, encoder, generation);
            }
            None => done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderFailedEncode,
            )),
        }
    }

    fn change_options(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb) {
        let (failed, has_encoder) = {
            let inner = self.inner.borrow();
            (inner.state == State::Error, inner.encoder.is_some())
        };
        if failed || !has_encoder {
            done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderIllegalState,
            ));
            return;
        }
        self.inner.borrow_mut().options = options.clone();
        // Keep `output_cb` up to date, so that a later fallback encoder emits
        // outputs through the new callback. The encoder gets the proxy's own
        // output callback.
        self.inner.borrow_mut().output_cb = Some(output_cb);
        let output = output_bound(Rc::downgrade(&self.inner));
        match take_encoder(&self.inner) {
            Some((mut encoder, generation)) => {
                encoder.change_options(options, output, done_cb);
                return_encoder(&self.inner, encoder, generation);
            }
            None => done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderIllegalState,
            )),
        }
    }

    fn flush(&mut self, done_cb: EncoderStatusCb) {
        if self.inner.borrow().state == State::Error {
            done_cb(EncoderStatus::from_code(
                EncoderStatusCodes::EncoderFailedFlush,
            ));
            return;
        }

        debug_assert!(self.inner.borrow().pending_flush_cb.is_none());
        self.inner.borrow_mut().pending_flush_cb = Some(done_cb);

        if self.inner.borrow().state == State::InitializingFallbackEncoder {
            return;
        }

        let has_encoder = self.inner.borrow().encoder.is_some();
        if has_encoder {
            flush_encoder(&self.inner);
        } else {
            let flush = self.inner.borrow_mut().pending_flush_cb.take();
            if let Some(flush) = flush {
                flush(EncoderStatus::from_code(
                    EncoderStatusCodes::EncoderFailedFlush,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;
    use media_base_s4::video_types::VideoPixelFormat;
    use media_base_s5::encoder_status::EncoderStatusCodes as Codes;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    const FRAME_COUNT: i64 = 10;

    /// The posted tasks of a test. The callbacks that C++ posts run here, in
    /// order.
    type Loop = Rc<RefCell<VecDeque<Box<dyn FnOnce()>>>>;

    fn new_loop() -> Loop {
        Rc::new(RefCell::new(VecDeque::new()))
    }

    fn post(lp: &Loop, task: impl FnOnce() + 'static) {
        lp.borrow_mut().push_back(Box::new(task));
    }

    fn run_loop(lp: &Loop) {
        loop {
            let task = lp.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }

    fn status(code: Codes) -> EncoderStatus {
        EncoderStatus::from_code(code)
    }

    /// `RunStatusCallbackAync`: runs `done` with `s` as a posted task.
    fn run_status_async(lp: &Loop, done: EncoderStatusCb, s: EncoderStatus) {
        post(lp, move || done(s));
    }

    /// `ValidatingStatusCB`: a posted callback that checks the code, and counts
    /// the calls in `count`.
    fn validating(lp: &Loop, code: Codes, count: &Rc<Cell<u32>>) -> EncoderStatusCb {
        let lp = Rc::clone(lp);
        let count = Rc::clone(count);
        Box::new(move |s: EncoderStatus| {
            post(&lp, move || {
                assert_eq!(s.code(), Some(code));
                count.set(count.get() + 1);
            });
        })
    }

    fn frame(seconds: i64) -> Rc<VideoFrame> {
        let size = Size::new(320, 200);
        VideoFrame::create_frame(
            VideoPixelFormat::I420,
            &size,
            &Rect::new(320, 200),
            &size,
            TimeDelta::from_secs(seconds),
        )
        .expect("test frame")
    }

    fn output_at(seconds: i64) -> VideoEncoderOutput {
        VideoEncoderOutput {
            timestamp: TimeDelta::from_secs(seconds),
            ..Default::default()
        }
    }

    fn counting_output(count: &Rc<Cell<u32>>) -> OutputCb {
        let count = Rc::clone(count);
        Rc::new(move |_output, _desc| count.set(count.get() + 1))
    }

    fn counting_info(count: &Rc<Cell<u32>>) -> EncoderInfoCb<VideoEncoderInfo> {
        let count = Rc::clone(count);
        Rc::new(move |_info: &VideoEncoderInfo| count.set(count.get() + 1))
    }

    fn do_nothing_info() -> EncoderInfoCb<VideoEncoderInfo> {
        Rc::new(|_info: &VideoEncoderInfo| {})
    }

    fn do_nothing_output() -> OutputCb {
        Rc::new(|_output, _desc| {})
    }

    type InitHook = Box<dyn FnMut(EncoderInfoCb<VideoEncoderInfo>, OutputCb, EncoderStatusCb)>;
    type EncodeHook = Box<dyn FnMut(Rc<VideoFrame>, EncoderStatusCb)>;
    type ChangeHook = Box<dyn FnMut(OutputCb, EncoderStatusCb)>;
    type FlushHook = Box<dyn FnMut(EncoderStatusCb)>;

    /// A scripted encoder. Each method runs its hook. A method without a hook
    /// panics, as an unexpected call does in gmock.
    struct FakeEncoder {
        base: VideoEncoderBase,
        init: InitHook,
        encode: EncodeHook,
        change: ChangeHook,
        flush: FlushHook,
    }

    impl VideoEncoder for FakeEncoder {
        type EncoderInfo = VideoEncoderInfo;

        fn base(&self) -> &VideoEncoderBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut VideoEncoderBase {
            &mut self.base
        }

        fn initialize(
            &mut self,
            _profile: VideoCodecProfile,
            _options: &Options,
            info_cb: EncoderInfoCb<VideoEncoderInfo>,
            output_cb: OutputCb,
            done_cb: EncoderStatusCb,
        ) {
            (self.init)(info_cb, output_cb, done_cb);
        }

        fn encode(
            &mut self,
            frame: Rc<VideoFrame>,
            _options: &EncodeOptions,
            done_cb: EncoderStatusCb,
        ) {
            (self.encode)(frame, done_cb);
        }

        fn change_options(
            &mut self,
            _options: &Options,
            output_cb: OutputCb,
            done_cb: EncoderStatusCb,
        ) {
            (self.change)(output_cb, done_cb);
        }

        fn flush(&mut self, done_cb: EncoderStatusCb) {
            (self.flush)(done_cb);
        }
    }

    fn unexpected_init() -> InitHook {
        Box::new(|_, _, _| panic!("unexpected Initialize()"))
    }

    fn unexpected_encode() -> EncodeHook {
        Box::new(|_, _| panic!("unexpected Encode()"))
    }

    fn unexpected_change() -> ChangeHook {
        Box::new(|_, _| panic!("unexpected ChangeOptions()"))
    }

    fn unexpected_flush() -> FlushHook {
        Box::new(|_| panic!("unexpected Flush()"))
    }

    fn fake(init: InitHook, encode: EncodeHook) -> Box<FakeEncoder> {
        Box::new(FakeEncoder {
            base: VideoEncoderBase::new(),
            init,
            encode,
            change: unexpected_change(),
            flush: unexpected_flush(),
        })
    }

    /// The fallback under test. `created` tells whether the fallback encoder
    /// was created.
    struct Setup {
        created: Rc<Cell<bool>>,
        fallback: VideoEncoderFallback,
    }

    /// Builds the fallback with `main`, and `secondary` as the fallback encoder.
    /// `None` makes the creation fail.
    fn setup(main: Box<FakeEncoder>, secondary: Option<Box<FakeEncoder>>) -> Setup {
        let created = Rc::new(Cell::new(false));
        let created_in_cb = Rc::clone(&created);
        let create: CreateFallbackCb = Box::new(move || {
            created_in_cb.set(true);
            match secondary {
                Some(encoder) => Ok(encoder as Box<Encoder>),
                None => Err(status(Codes::EncoderInitializationError)),
            }
        });
        Setup {
            created,
            fallback: VideoEncoderFallback::new(main as Box<Encoder>, create),
        }
    }

    fn profile() -> VideoCodecProfile {
        VideoCodecProfile::default()
    }

    /// The saved output callback of a scripted encoder.
    fn saved_cb() -> Rc<RefCell<Option<OutputCb>>> {
        Rc::new(RefCell::new(None))
    }

    fn run_saved_output(saved: &Rc<RefCell<Option<OutputCb>>>, seconds: i64) {
        let output_cb = saved.borrow().clone().expect("saved output callback");
        output_cb(output_at(seconds), None);
    }

    #[test]
    fn no_fallback_encoding() {
        let lp = new_loop();
        let info_count = Rc::new(Cell::new(0));
        let output_count = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let saved = saved_cb();

        let (lp_init, saved_init) = (Rc::clone(&lp), Rc::clone(&saved));
        let init: InitHook = Box::new(move |info_cb, output_cb, done_cb| {
            info_cb(&VideoEncoderInfo::default());
            *saved_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_init, done_cb, status(Codes::Ok));
        });
        let (lp_encode, saved_encode) = (Rc::clone(&lp), Rc::clone(&saved));
        let encode: EncodeHook = Box::new(move |frame, done_cb| {
            run_saved_output(&saved_encode, frame.timestamp().in_secs());
            run_status_async(&lp_encode, done_cb, status(Codes::Ok));
        });
        let mut s = setup(
            fake(init, encode),
            Some(fake(unexpected_init(), unexpected_encode())),
        );

        s.fallback.initialize(
            profile(),
            &Options::default(),
            counting_info(&info_count),
            counting_output(&output_count),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for i in 0..FRAME_COUNT {
            s.fallback.encode(
                frame(i),
                &EncodeOptions::new(true),
                validating(&lp, Codes::Ok, &done),
            );
        }
        run_loop(&lp);

        assert!(!s.created.get());
        assert_eq!(info_count.get(), 1);
        assert_eq!(output_count.get(), FRAME_COUNT as u32);
        assert_eq!(done.get(), 1 + FRAME_COUNT as u32);
    }

    // Test that VideoEncoderFallback can switch to a secondary encoder if the
    // main encoder fails to initialize.
    #[test]
    fn fallback_on_initialize() {
        let lp = new_loop();
        let info_count = Rc::new(Cell::new(0));
        let output_count = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let saved = saved_cb();

        let lp_main = Rc::clone(&lp);
        let main_init: InitHook = Box::new(move |_info_cb, _output_cb, done_cb| {
            run_status_async(&lp_main, done_cb, status(Codes::EncoderInitializationError));
        });
        let (lp_sec_init, saved_init) = (Rc::clone(&lp), Rc::clone(&saved));
        let secondary_init: InitHook = Box::new(move |info_cb, output_cb, done_cb| {
            info_cb(&VideoEncoderInfo::default());
            *saved_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let (lp_sec_encode, saved_encode) = (Rc::clone(&lp), Rc::clone(&saved));
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            run_saved_output(&saved_encode, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let mut s = setup(
            fake(main_init, unexpected_encode()),
            Some(fake(secondary_init, secondary_encode)),
        );

        s.fallback.initialize(
            profile(),
            &Options::default(),
            counting_info(&info_count),
            counting_output(&output_count),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for i in 0..FRAME_COUNT {
            s.fallback.encode(
                frame(i),
                &EncodeOptions::new(true),
                validating(&lp, Codes::Ok, &done),
            );
        }
        run_loop(&lp);

        assert!(s.created.get());
        assert_eq!(info_count.get(), 1);
        assert_eq!(output_count.get(), FRAME_COUNT as u32);
        assert_eq!(done.get(), 1 + FRAME_COUNT as u32);
    }

    // Test that VideoEncoderFallback can switch to a secondary encoder if the
    // main encoder fails on encode.
    #[test]
    fn fallback_on_encode() {
        let lp = new_loop();
        let info_count = Rc::new(Cell::new(0));
        let output_count = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let primary = saved_cb();
        let secondary = saved_cb();
        let switch_time = TimeDelta::from_secs(FRAME_COUNT / 2);

        let (lp_main_init, primary_init) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_init: InitHook = Box::new(move |info_cb, output_cb, done_cb| {
            info_cb(&VideoEncoderInfo::default());
            *primary_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_main_init, done_cb, status(Codes::Ok));
        });
        let (lp_main_encode, primary_encode) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_encode: EncodeHook = Box::new(move |frame, done_cb| {
            // Start failing encodes after half of the frames.
            if frame.timestamp() > switch_time {
                done_cb(status(Codes::EncoderFailedEncode));
                return;
            }
            run_saved_output(&primary_encode, frame.timestamp().in_secs());
            run_status_async(&lp_main_encode, done_cb, status(Codes::Ok));
        });
        let (lp_sec_init, secondary_init_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_init: InitHook = Box::new(move |info_cb, output_cb, done_cb| {
            info_cb(&VideoEncoderInfo::default());
            *secondary_init_saved.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let (lp_sec_encode, secondary_encode_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            assert!(frame.timestamp() > switch_time);
            run_saved_output(&secondary_encode_saved, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let mut s = setup(
            fake(main_init, main_encode),
            Some(fake(secondary_init, secondary_encode)),
        );

        s.fallback.initialize(
            profile(),
            &Options::default(),
            counting_info(&info_count),
            counting_output(&output_count),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for i in 0..FRAME_COUNT {
            s.fallback.encode(
                frame(i),
                &EncodeOptions::new(true),
                validating(&lp, Codes::Ok, &done),
            );
        }
        run_loop(&lp);

        assert!(s.created.get());
        assert_eq!(info_count.get(), 2);
        assert_eq!(output_count.get(), FRAME_COUNT as u32);
        assert_eq!(done.get(), 1 + FRAME_COUNT as u32);
    }

    /// A fake whose change and flush hooks are set too.
    fn fake_full(
        init: InitHook,
        encode: EncodeHook,
        change: ChangeHook,
        flush: FlushHook,
    ) -> Box<FakeEncoder> {
        Box::new(FakeEncoder {
            base: VideoEncoderBase::new(),
            init,
            encode,
            change,
            flush,
        })
    }

    /// Builds the fallback without the `Setup` wrapper, so that a test can drop it.
    fn make_fallback(
        main: Box<FakeEncoder>,
        secondary: Option<Box<FakeEncoder>>,
    ) -> (VideoEncoderFallback, Rc<Cell<bool>>) {
        let s = setup(main, secondary);
        (s.fallback, s.created)
    }

    // Test how VideoEncoderFallback reports errors in initialization of the
    // secondary encoder.
    #[test]
    fn secondary_failure_on_initialize() {
        let lp = new_loop();
        let done = Rc::new(Cell::new(0));
        let fb_cell: Rc<RefCell<Option<VideoEncoderFallback>>> = Rc::new(RefCell::new(None));

        let lp_main = Rc::clone(&lp);
        let main_init: InitHook = Box::new(move |_, _, done_cb| {
            run_status_async(&lp_main, done_cb, status(Codes::EncoderUnsupportedProfile));
        });
        let lp_sec = Rc::clone(&lp);
        let secondary_init: InitHook = Box::new(move |_, _, done_cb| {
            run_status_async(&lp_sec, done_cb, status(Codes::EncoderUnsupportedCodec));
        });
        let lp_enc = Rc::clone(&lp);
        let secondary_encode: EncodeHook = Box::new(move |_frame, done_cb| {
            run_status_async(&lp_enc, done_cb, status(Codes::EncoderUnsupportedCodec));
        });
        let (fallback, created) = make_fallback(
            fake(main_init, unexpected_encode()),
            Some(fake(secondary_init, secondary_encode)),
        );
        *fb_cell.borrow_mut() = Some(fallback);

        fb_cell.borrow_mut().as_mut().expect("fallback").initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            do_nothing_output(),
            validating(&lp, Codes::EncoderUnsupportedCodec, &done),
        );
        run_loop(&lp);
        for i in 0..FRAME_COUNT {
            // The client destroys the fallback encoder in its first callback.
            let fb_in_cb = Rc::clone(&fb_cell);
            let lp_cb = Rc::clone(&lp);
            let count = Rc::clone(&done);
            let done_cb: EncoderStatusCb = Box::new(move |s: EncoderStatus| {
                let fb_in_cb = Rc::clone(&fb_in_cb);
                let count = Rc::clone(&count);
                post(&lp_cb, move || {
                    assert_eq!(s.code(), Some(Codes::EncoderUnsupportedCodec));
                    count.set(count.get() + 1);
                    // Deleting the fallback encoder is posted in C++.
                    let old = fb_in_cb.borrow_mut().take();
                    drop(old);
                });
            });
            fb_cell.borrow_mut().as_mut().expect("fallback").encode(
                frame(i),
                &EncodeOptions::new(true),
                done_cb,
            );
        }
        run_loop(&lp);

        assert!(created.get());
        // The Initialize() callback, and one callback for each encode.
        assert_eq!(done.get(), FRAME_COUNT as u32 + 1);
    }

    // Test how VideoEncoderFallback reports errors when encoding with the
    // secondary encoder.
    #[test]
    fn secondary_failure_on_encode() {
        let lp = new_loop();
        let outputs = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let primary = saved_cb();
        let secondary = saved_cb();
        let switch_time = TimeDelta::from_secs(FRAME_COUNT / 2);
        // The C++ test uses `base::Seconds(3 * kFrameCount / 4)`, an integer
        // division, so this is 7 seconds.
        let second_fail_time = TimeDelta::from_secs(3 * FRAME_COUNT / 4);

        let (lp_main_init, primary_init) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *primary_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_main_init, done_cb, status(Codes::Ok));
        });
        let (lp_main_encode, primary_encode) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_encode: EncodeHook = Box::new(move |frame, done_cb| {
            if frame.timestamp() > switch_time {
                done_cb(status(Codes::EncoderFailedEncode));
                return;
            }
            run_saved_output(&primary_encode, frame.timestamp().in_secs());
            run_status_async(&lp_main_encode, done_cb, status(Codes::Ok));
        });
        let (lp_sec_init, secondary_init_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *secondary_init_saved.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let (lp_sec_encode, secondary_encode_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            assert!(frame.timestamp() > switch_time);
            if frame.timestamp() > second_fail_time {
                done_cb(status(Codes::EncoderFailedEncode));
                return;
            }
            run_saved_output(&secondary_encode_saved, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let (mut fallback, created) = make_fallback(
            fake(main_init, main_encode),
            Some(fake(secondary_init, secondary_encode)),
        );

        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            counting_output(&outputs),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for i in 1..=FRAME_COUNT {
            let expected = if TimeDelta::from_secs(i) <= second_fail_time {
                Codes::Ok
            } else {
                Codes::EncoderFailedEncode
            };
            fallback.encode(
                frame(i),
                &EncodeOptions::new(true),
                validating(&lp, expected, &done),
            );
        }
        run_loop(&lp);

        assert!(created.get());
        assert_eq!(outputs.get(), (3 * FRAME_COUNT / 4) as u32);
        assert_eq!(done.get(), FRAME_COUNT as u32 + 1);
    }

    // Test how VideoEncoderFallback reports errors in creation of the secondary
    // encoder.
    #[test]
    fn secondary_failure_on_creation() {
        let lp = new_loop();
        let outputs = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let primary = saved_cb();
        let switch_time = TimeDelta::from_secs(FRAME_COUNT / 2);

        let (lp_main_init, primary_init) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *primary_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_main_init, done_cb, status(Codes::Ok));
        });
        let (lp_main_encode, primary_encode) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_encode: EncodeHook = Box::new(move |frame, done_cb| {
            if frame.timestamp() > switch_time {
                run_status_async(&lp_main_encode, done_cb, status(Codes::EncoderFailedEncode));
                return;
            }
            run_saved_output(&primary_encode, frame.timestamp().in_secs());
            run_status_async(&lp_main_encode, done_cb, status(Codes::Ok));
        });
        // The secondary encoder is not available.
        let (mut fallback, _created) = make_fallback(fake(main_init, main_encode), None);

        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            counting_output(&outputs),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for i in 1..=FRAME_COUNT {
            let expected = if TimeDelta::from_secs(i) <= switch_time {
                Codes::Ok
            } else {
                Codes::EncoderFailedEncode
            };
            fallback.encode(
                frame(i),
                &EncodeOptions::new(true),
                validating(&lp, expected, &done),
            );
            // The last frame is encoded after the callbacks of the previous
            // frames have run.
            if i == FRAME_COUNT - 1 {
                run_loop(&lp);
            }
        }
        run_loop(&lp);

        assert_eq!(outputs.get(), (FRAME_COUNT / 2) as u32);
        assert_eq!(done.get(), FRAME_COUNT as u32 + 1);
    }

    #[test]
    fn flush_during_fallback_on_encode() {
        let lp = new_loop();
        let done = Rc::new(Cell::new(0));
        let secondary = saved_cb();

        let lp_main_init = Rc::clone(&lp);
        let main_init: InitHook = Box::new(move |_, _, done_cb| {
            run_status_async(&lp_main_init, done_cb, status(Codes::Ok));
        });
        // The main encoder fails asynchronously on encode.
        let lp_main_encode = Rc::clone(&lp);
        let main_encode: EncodeHook = Box::new(move |_frame, done_cb| {
            run_status_async(&lp_main_encode, done_cb, status(Codes::EncoderFailedEncode));
        });
        // The main encoder flush returns kOk, as the VEA adapter does when it
        // has no active encodes.
        let lp_main_flush = Rc::clone(&lp);
        let main_flush: FlushHook = Box::new(move |done_cb| {
            run_status_async(&lp_main_flush, done_cb, status(Codes::Ok));
        });
        let lp_sec_init = Rc::clone(&lp);
        let secondary_init_saved = Rc::clone(&secondary);
        let secondary_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *secondary_init_saved.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let lp_sec_encode = Rc::clone(&lp);
        let secondary_encode_saved = Rc::clone(&secondary);
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            run_saved_output(&secondary_encode_saved, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let lp_sec_flush = Rc::clone(&lp);
        let secondary_flush: FlushHook = Box::new(move |done_cb| {
            run_status_async(&lp_sec_flush, done_cb, status(Codes::Ok));
        });
        let mut main = fake_full(main_init, main_encode, unexpected_change(), main_flush);
        let secondary = fake_full(
            secondary_init,
            secondary_encode,
            unexpected_change(),
            secondary_flush,
        );
        let (mut fallback, created) = make_fallback(
            std::mem::replace(&mut main, fake(unexpected_init(), unexpected_encode())),
            Some(secondary),
        );

        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            do_nothing_output(),
            validating(&lp, Codes::Ok, &done),
        );
        fallback.encode(
            frame(1),
            &EncodeOptions::new(true),
            validating(&lp, Codes::Ok, &done),
        );
        fallback.flush(validating(&lp, Codes::Ok, &done));
        run_loop(&lp);

        assert!(created.get());
        assert_eq!(done.get(), 3);
    }

    #[test]
    fn flush_during_main_initialize() {
        let lp = new_loop();
        let done = Rc::new(Cell::new(0));
        let saved_init: Rc<RefCell<Option<EncoderStatusCb>>> = Rc::new(RefCell::new(None));

        let saved_init_in_cb = Rc::clone(&saved_init);
        let main_init: InitHook = Box::new(move |_, _, done_cb| {
            *saved_init_in_cb.borrow_mut() = Some(done_cb);
        });
        let lp_flush = Rc::clone(&lp);
        let main_flush: FlushHook = Box::new(move |done_cb| {
            run_status_async(&lp_flush, done_cb, status(Codes::Ok));
        });
        let main = fake_full(
            main_init,
            unexpected_encode(),
            unexpected_change(),
            main_flush,
        );
        let (mut fallback, created) = make_fallback(main, None);

        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            do_nothing_output(),
            validating(&lp, Codes::Ok, &done),
        );
        fallback.flush(validating(&lp, Codes::Ok, &done));
        // Complete the initialization after Flush() was called.
        let init_done = saved_init.borrow_mut().take().expect("saved init callback");
        run_status_async(&lp, init_done, status(Codes::Ok));
        run_loop(&lp);

        assert!(!created.get());
        assert_eq!(done.get(), 2);
    }

    // Test that destroying the fallback encoder while the secondary encoder is
    // initializing does not crash when the secondary initialization completes.
    #[test]
    fn destroy_during_fallback_initialize() {
        let lp = new_loop();
        let init_done_called = Rc::new(Cell::new(false));
        let saved_secondary_init: Rc<RefCell<Option<EncoderStatusCb>>> =
            Rc::new(RefCell::new(None));

        let lp_main = Rc::clone(&lp);
        let main_init: InitHook = Box::new(move |_, _, done_cb| {
            run_status_async(&lp_main, done_cb, status(Codes::EncoderInitializationError));
        });
        let saved_in_cb = Rc::clone(&saved_secondary_init);
        let secondary_init: InitHook = Box::new(move |_, _, done_cb| {
            *saved_in_cb.borrow_mut() = Some(done_cb);
        });
        let (mut fallback, created) = make_fallback(
            fake(main_init, unexpected_encode()),
            Some(fake(secondary_init, unexpected_encode())),
        );

        let called = Rc::clone(&init_done_called);
        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            do_nothing_output(),
            Box::new(move |_status| called.set(true)),
        );
        run_loop(&lp);

        assert!(created.get());
        let secondary_done = saved_secondary_init
            .borrow_mut()
            .take()
            .expect("saved secondary init callback");
        // Destroy the fallback encoder before the secondary initialization
        // completes.
        drop(fallback);
        secondary_done(status(Codes::Ok));
        run_loop(&lp);

        assert!(!init_done_called.get());
    }

    // Test that Encode() and Flush() called synchronously from the client's
    // initialization callback are forwarded to the fallback encoder.
    #[test]
    fn encode_and_flush_from_fallback_init_done_callback() {
        let lp = new_loop();
        let outputs = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let init_done_called = Rc::new(Cell::new(false));
        let secondary = saved_cb();
        let fb_cell: Rc<RefCell<Option<VideoEncoderFallback>>> = Rc::new(RefCell::new(None));

        let lp_main = Rc::clone(&lp);
        let main_init: InitHook = Box::new(move |_, _, done_cb| {
            run_status_async(&lp_main, done_cb, status(Codes::EncoderInitializationError));
        });
        let (lp_sec_init, secondary_init_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *secondary_init_saved.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let (lp_sec_encode, secondary_encode_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            run_saved_output(&secondary_encode_saved, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let lp_sec_flush = Rc::clone(&lp);
        let secondary_flush: FlushHook = Box::new(move |done_cb| {
            run_status_async(&lp_sec_flush, done_cb, status(Codes::Ok));
        });
        let (fallback, created) = make_fallback(
            fake(main_init, unexpected_encode()),
            Some(fake_full(
                secondary_init,
                secondary_encode,
                unexpected_change(),
                secondary_flush,
            )),
        );
        *fb_cell.borrow_mut() = Some(fallback);

        let init_done_flag = Rc::clone(&init_done_called);
        let fb_in_cb = Rc::clone(&fb_cell);
        let lp_in_cb = Rc::clone(&lp);
        let done_in_cb = Rc::clone(&done);
        let init_done: EncoderStatusCb = Box::new(move |s: EncoderStatus| {
            assert!(s.is_ok());
            init_done_flag.set(true);
            // Encode() and Flush() from within the init callback.
            let mut fb = fb_in_cb.borrow_mut();
            let fb = fb.as_mut().expect("fallback");
            fb.encode(
                frame(1),
                &EncodeOptions::new(true),
                validating(&lp_in_cb, Codes::Ok, &done_in_cb),
            );
            fb.flush(validating(&lp_in_cb, Codes::Ok, &done_in_cb));
        });
        fb_cell.borrow_mut().as_mut().expect("fallback").initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            counting_output(&outputs),
            init_done,
        );
        run_loop(&lp);

        assert!(init_done_called.get());
        assert!(created.get());
        assert_eq!(outputs.get(), 1);
        assert_eq!(done.get(), 2);
    }

    // Test that ChangeOptions() updates the output callback for both the active
    // encoder and any fallback encoder created afterwards.
    #[test]
    fn change_options_updates_output_callback() {
        let lp = new_loop();
        let old_outputs = Rc::new(Cell::new(0));
        let new_outputs = Rc::new(Cell::new(0));
        let done = Rc::new(Cell::new(0));
        let primary = saved_cb();
        let secondary = saved_cb();
        let main_calls = Rc::new(Cell::new(0));

        let (lp_init, primary_init) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *primary_init.borrow_mut() = Some(output_cb);
            run_status_async(&lp_init, done_cb, status(Codes::Ok));
        });
        let (lp_change, primary_change) = (Rc::clone(&lp), Rc::clone(&primary));
        let main_change: ChangeHook = Box::new(move |output_cb, done_cb| {
            *primary_change.borrow_mut() = Some(output_cb);
            run_status_async(&lp_change, done_cb, status(Codes::Ok));
        });
        // First frame succeeds on the main encoder. The second one fails.
        let (lp_encode, primary_encode) = (Rc::clone(&lp), Rc::clone(&primary));
        let calls = Rc::clone(&main_calls);
        let main_encode: EncodeHook = Box::new(move |frame, done_cb| {
            let n = calls.get();
            calls.set(n + 1);
            if n == 0 {
                run_saved_output(&primary_encode, frame.timestamp().in_secs());
                run_status_async(&lp_encode, done_cb, status(Codes::Ok));
            } else {
                run_status_async(&lp_encode, done_cb, status(Codes::EncoderFailedEncode));
            }
        });
        let (lp_sec_init, secondary_init_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_init: InitHook = Box::new(move |_, output_cb, done_cb| {
            *secondary_init_saved.borrow_mut() = Some(output_cb);
            run_status_async(&lp_sec_init, done_cb, status(Codes::Ok));
        });
        let (lp_sec_encode, secondary_encode_saved) = (Rc::clone(&lp), Rc::clone(&secondary));
        let secondary_encode: EncodeHook = Box::new(move |frame, done_cb| {
            run_saved_output(&secondary_encode_saved, frame.timestamp().in_secs());
            run_status_async(&lp_sec_encode, done_cb, status(Codes::Ok));
        });
        let main = fake_full(main_init, main_encode, main_change, unexpected_flush());
        let (mut fallback, created) =
            make_fallback(main, Some(fake(secondary_init, secondary_encode)));

        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            counting_output(&old_outputs),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        fallback.change_options(
            &Options::default(),
            counting_output(&new_outputs),
            validating(&lp, Codes::Ok, &done),
        );
        run_loop(&lp);
        for _ in 0..2 {
            fallback.encode(
                frame(1),
                &EncodeOptions::new(true),
                validating(&lp, Codes::Ok, &done),
            );
        }
        run_loop(&lp);

        assert!(created.get());
        assert_eq!(old_outputs.get(), 0);
        assert_eq!(new_outputs.get(), 2);
        assert_eq!(done.get(), 4);
    }

    // When the fallback cannot be created, the failed encode gets only the code
    // of the main encoder's status, as `main_encoder_status.code()` gives in C++.
    #[test]
    fn fallback_creation_failure_keeps_only_the_status_code() {
        let main_init: InitHook = Box::new(move |_, _, done_cb| done_cb(status(Codes::Ok)));
        let main_encode: EncodeHook = Box::new(|_frame, done_cb| {
            done_cb(EncoderStatus::from_code_with_message(
                Codes::EncoderFailedEncode,
                "main encoder failed",
            ));
        });
        let (mut fallback, created) = make_fallback(fake(main_init, main_encode), None);
        fallback.initialize(
            profile(),
            &Options::default(),
            do_nothing_info(),
            do_nothing_output(),
            Box::new(|_status| {}),
        );

        let seen: Rc<RefCell<Option<EncoderStatus>>> = Rc::new(RefCell::new(None));
        let seen_in_cb = Rc::clone(&seen);
        fallback.encode(
            frame(1),
            &EncodeOptions::new(true),
            Box::new(move |s| *seen_in_cb.borrow_mut() = Some(s)),
        );

        assert!(created.get());
        let s = seen.borrow_mut().take().expect("done callback ran");
        assert_eq!(s.code(), Some(Codes::EncoderFailedEncode));
        assert_eq!(s.message(), "");
    }
}
