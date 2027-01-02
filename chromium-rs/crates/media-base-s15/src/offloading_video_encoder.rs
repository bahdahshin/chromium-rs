// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/video/offloading_video_encoder.h` and `.cc`: a video encoder
//! that runs the wrapped encoder on a work runner, and runs the callbacks on a
//! callback runner.
//!
//! Both runners are `TaskQueue`s. The C++ constructor that asks the thread
//! pool for a work runner is not ported: `chromium-base` has no thread pool,
//! and the encoder is not `Send`, so the caller gives the work runner.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use media_base_s3::video_codecs::VideoCodecProfile;
use media_base_s7::video_frame::VideoFrame;
use media_base_s8::video_encoder::{
    EncodeOptions, EncoderInfoCb, EncoderStatusCb, Options, OutputCb, VideoEncoder,
    VideoEncoderBase,
};

/// The wrapped encoder. It is shared with the tasks that run on the work
/// runner, and it is taken out to be dropped there.
type SharedEncoder<I> = Rc<RefCell<Box<dyn VideoEncoder<EncoderInfo = I>>>>;

/// Runs a `VideoEncoder` on a work runner. Its callbacks run on the callback
/// runner. `I` is the type of the encoder info, which is passed to the info
/// callback by copy, so that the copy can be posted.
pub struct OffloadingVideoEncoder<I: Clone + 'static> {
    // `None` once the encoder is handed to the work runner to be dropped.
    wrapped_encoder: Option<SharedEncoder<I>>,
    work_runner: TaskQueue,
    callback_runner: TaskQueue,
    base: VideoEncoderBase,
}

impl<I: Clone + 'static> OffloadingVideoEncoder<I> {
    /// Creates the encoder. `wrapped_encoder` runs on `work_runner`, and its
    /// callbacks run on `callback_runner`.
    pub fn new(
        mut wrapped_encoder: Box<dyn VideoEncoder<EncoderInfo = I>>,
        work_runner: TaskQueue,
        callback_runner: TaskQueue,
    ) -> Self {
        // The wrapped encoder calls its callbacks directly, since they are
        // posted to the callback runner here.
        wrapped_encoder.disable_posted_callbacks();
        Self {
            wrapped_encoder: Some(Rc::new(RefCell::new(wrapped_encoder))),
            work_runner,
            callback_runner,
            base: VideoEncoderBase::new(),
        }
    }

    /// `WrapCallback` for the info callback: each call posts a copy of the
    /// info to the callback runner.
    fn wrap_info_cb(&self, cb: EncoderInfoCb<I>) -> EncoderInfoCb<I> {
        let callback_runner = self.callback_runner.clone();
        Rc::new(move |info: &I| {
            let cb = Rc::clone(&cb);
            let info = info.clone();
            callback_runner.post(move || cb(&info));
        })
    }

    /// `WrapCallback` for an output callback.
    fn wrap_output_cb(&self, cb: OutputCb) -> OutputCb {
        let callback_runner = self.callback_runner.clone();
        Rc::new(move |output, codec_description| {
            let cb = Rc::clone(&cb);
            callback_runner.post(move || cb(output, codec_description));
        })
    }

    /// `WrapCallback` for a status callback.
    fn wrap_status_cb(&self, cb: EncoderStatusCb) -> EncoderStatusCb {
        let callback_runner = self.callback_runner.clone();
        Box::new(move |status| {
            callback_runner.post(move || cb(status));
        })
    }

    /// The shared encoder.
    ///
    /// # Panics
    ///
    /// Panics when the encoder has been handed over to be dropped, which
    /// happens only in `drop`.
    fn encoder(&self) -> SharedEncoder<I> {
        match &self.wrapped_encoder {
            Some(encoder) => Rc::clone(encoder),
            None => panic!("the encoder is dropped"),
        }
    }
}

impl<I: Clone + 'static> Drop for OffloadingVideoEncoder<I> {
    /// The wrapped encoder is dropped on the work runner, as the C++
    /// `DeleteSoon` does.
    fn drop(&mut self) {
        if let Some(encoder) = self.wrapped_encoder.take() {
            self.work_runner.post(move || drop(encoder));
        }
    }
}

impl<I: Clone + 'static> VideoEncoder for OffloadingVideoEncoder<I> {
    type EncoderInfo = I;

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
        info_cb: EncoderInfoCb<I>,
        output_cb: OutputCb,
        done_cb: EncoderStatusCb,
    ) {
        let encoder = self.encoder();
        let options = options.clone();
        let info_cb = self.wrap_info_cb(info_cb);
        let output_cb = self.wrap_output_cb(output_cb);
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder
                .borrow_mut()
                .initialize(profile, &options, info_cb, output_cb, done_cb);
        });
    }

    fn encode(&mut self, frame: Rc<VideoFrame>, options: &EncodeOptions, done_cb: EncoderStatusCb) {
        let encoder = self.encoder();
        let options = options.clone();
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder.borrow_mut().encode(frame, &options, done_cb);
        });
    }

    fn change_options(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb) {
        let encoder = self.encoder();
        let options = options.clone();
        let output_cb = self.wrap_output_cb(output_cb);
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder
                .borrow_mut()
                .change_options(&options, output_cb, done_cb);
        });
    }

    fn flush(&mut self, done_cb: EncoderStatusCb) {
        let encoder = self.encoder();
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder.borrow_mut().flush(done_cb);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use chromium_base::time::TimeDelta;
    use media_base_s4::video_types::VideoPixelFormat;
    use media_base_s5::encoder_status::EncoderStatus;
    use media_base_s8::video_encoder::{
        EncodeOptions as VideoEncodeOptions, VideoEncoderBase as Base, VideoEncoderOutput,
    };
    use ui_gfx_s1::geometry::size::Size;
    use ui_gfx_s2::geometry::rect::Rect;

    use super::*;

    /// A mock encoder. Each call completes at once, as the C++ test expects.
    struct MockVideoEncoder {
        base: Base,
        log: Rc<RefCell<Vec<&'static str>>>,
        destructed: Rc<Cell<bool>>,
    }

    impl VideoEncoder for MockVideoEncoder {
        type EncoderInfo = ();

        fn base(&self) -> &Base {
            &self.base
        }

        fn base_mut(&mut self) -> &mut Base {
            &mut self.base
        }

        fn initialize(
            &mut self,
            _profile: VideoCodecProfile,
            _options: &Options,
            info_cb: EncoderInfoCb<()>,
            output_cb: OutputCb,
            done_cb: EncoderStatusCb,
        ) {
            self.log.borrow_mut().push("initialize");
            info_cb(&());
            done_cb(EncoderStatus::default());
            // The C++ test runs the output callback from here, too.
            output_cb(VideoEncoderOutput::default(), None);
        }

        fn encode(
            &mut self,
            _frame: Rc<VideoFrame>,
            _options: &VideoEncodeOptions,
            done_cb: EncoderStatusCb,
        ) {
            self.log.borrow_mut().push("encode");
            done_cb(EncoderStatus::default());
        }

        fn change_options(
            &mut self,
            _options: &Options,
            _output_cb: OutputCb,
            done_cb: EncoderStatusCb,
        ) {
            self.log.borrow_mut().push("change_options");
            done_cb(EncoderStatus::default());
        }

        fn flush(&mut self, done_cb: EncoderStatusCb) {
            self.log.borrow_mut().push("flush");
            done_cb(EncoderStatus::default());
        }
    }

    impl Drop for MockVideoEncoder {
        fn drop(&mut self) {
            self.destructed.set(true);
        }
    }

    struct Fixture {
        work_runner: TaskQueue,
        callback_runner: TaskQueue,
        log: Rc<RefCell<Vec<&'static str>>>,
        destructed: Rc<Cell<bool>>,
        encoder: OffloadingVideoEncoder<()>,
    }

    impl Fixture {
        fn new() -> Self {
            let work_runner = TaskQueue::default();
            let callback_runner = TaskQueue::default();
            let log = Rc::new(RefCell::new(Vec::new()));
            let destructed = Rc::new(Cell::new(false));
            let mock = MockVideoEncoder {
                base: Base::new(),
                log: Rc::clone(&log),
                destructed: Rc::clone(&destructed),
            };
            let encoder = OffloadingVideoEncoder::new(
                Box::new(mock),
                work_runner.clone(),
                callback_runner.clone(),
            );
            Self {
                work_runner,
                callback_runner,
                log,
                destructed,
                encoder,
            }
        }

        /// Runs both runners until neither has a task left.
        fn run_loop(&self) {
            loop {
                self.work_runner.run_until_idle();
                self.callback_runner.run_until_idle();
                if self.work_runner.pending_count() == 0
                    && self.callback_runner.pending_count() == 0
                {
                    break;
                }
            }
        }
    }

    /// A small I420 frame, which the mock encoder does not read.
    fn test_frame() -> Rc<VideoFrame> {
        let size = Size::new(16, 16);
        let rect = Rect::from_xywh(0, 0, 16, 16);
        VideoFrame::create_frame(
            VideoPixelFormat::I420,
            &size,
            &rect,
            &size,
            TimeDelta::default(),
        )
        .expect("a small frame is valid")
    }

    fn output_cb() -> OutputCb {
        Rc::new(|_output, _description| {})
    }

    #[test]
    fn initialize() {
        let mut f = Fixture::new();
        let called_info = Rc::new(Cell::new(false));
        let called_done = Rc::new(Cell::new(false));
        let called_output = Rc::new(Cell::new(false));
        let info_cb: EncoderInfoCb<()> = {
            let called_info = Rc::clone(&called_info);
            Rc::new(move |_info| called_info.set(true))
        };
        let output_cb: OutputCb = {
            let called_output = Rc::clone(&called_output);
            Rc::new(move |_output, _description| called_output.set(true))
        };
        let done_cb: EncoderStatusCb = {
            let called_done = Rc::clone(&called_done);
            Box::new(move |_status| called_done.set(true))
        };
        f.encoder.initialize(
            VideoCodecProfile::default(),
            &Options::default(),
            info_cb,
            output_cb,
            done_cb,
        );
        f.run_loop();
        assert!(called_info.get());
        assert!(called_done.get());
        assert!(called_output.get());
        assert_eq!(*f.log.borrow(), vec!["initialize"]);
    }

    #[test]
    fn encode() {
        let mut f = Fixture::new();
        let called_done = Rc::new(Cell::new(false));
        let done_cb: EncoderStatusCb = {
            let called_done = Rc::clone(&called_done);
            Box::new(move |_status| called_done.set(true))
        };
        f.encoder
            .encode(test_frame(), &VideoEncodeOptions::new(false), done_cb);
        f.run_loop();
        assert!(called_done.get());
        assert_eq!(*f.log.borrow(), vec!["encode"]);
    }

    #[test]
    fn change_options() {
        let mut f = Fixture::new();
        let called_done = Rc::new(Cell::new(false));
        let done_cb: EncoderStatusCb = {
            let called_done = Rc::clone(&called_done);
            Box::new(move |_status| called_done.set(true))
        };
        f.encoder
            .change_options(&Options::default(), output_cb(), done_cb);
        f.run_loop();
        assert!(called_done.get());
        assert_eq!(*f.log.borrow(), vec!["change_options"]);
    }

    #[test]
    fn flush() {
        let mut f = Fixture::new();
        let called_done = Rc::new(Cell::new(false));
        let done_cb: EncoderStatusCb = {
            let called_done = Rc::clone(&called_done);
            Box::new(move |_status| called_done.set(true))
        };
        f.encoder.flush(done_cb);
        f.run_loop();
        assert!(called_done.get());
        assert_eq!(*f.log.borrow(), vec!["flush"]);
    }

    #[test]
    fn dropping_the_encoder_drops_the_wrapped_encoder_on_the_work_runner() {
        let f = Fixture::new();
        let destructed = Rc::clone(&f.destructed);
        let Fixture {
            work_runner,
            callback_runner,
            encoder,
            ..
        } = f;
        drop(encoder);
        assert!(!destructed.get());
        loop {
            work_runner.run_until_idle();
            callback_runner.run_until_idle();
            if work_runner.pending_count() == 0 && callback_runner.pending_count() == 0 {
                break;
            }
        }
        assert!(destructed.get());
    }
}
