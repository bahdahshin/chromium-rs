// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/offloading_audio_encoder.h` and `.cc`: an audio encoder
//! that runs the wrapped encoder on a work runner, and runs the callbacks on a
//! callback runner.
//!
//! Both runners are `TaskQueue`s. The C++ constructor that creates a thread
//! pool runner is not ported: `chromium-base` has no thread pool, and the
//! encoder is not `Send`, so the caller gives the work runner.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use media_base_s1::audio_bus::AudioBus;
use media_base_s12::audio_encoder::{
    AudioEncoder, AudioEncoderBase, EncoderStatusCb, Options, OutputCb,
};

/// The wrapped encoder. It is shared with the tasks that run on the work
/// runner, and it is taken out to be dropped there.
type SharedEncoder = Rc<RefCell<Box<dyn AudioEncoder>>>;

/// Runs an `AudioEncoder` on a work runner. Its callbacks run on the callback
/// runner.
pub struct OffloadingAudioEncoder {
    // `None` once the encoder is handed to the work runner to be dropped.
    wrapped_encoder: Option<SharedEncoder>,
    work_runner: TaskQueue,
    callback_runner: TaskQueue,
    base: AudioEncoderBase,
}

impl OffloadingAudioEncoder {
    /// Creates the encoder. `wrapped_encoder` runs on `work_runner`, and its
    /// callbacks run on `callback_runner`.
    pub fn new(
        mut wrapped_encoder: Box<dyn AudioEncoder>,
        work_runner: TaskQueue,
        callback_runner: TaskQueue,
    ) -> Self {
        // The wrapped encoder calls its callbacks directly, since they are
        // posted to the callback runner here.
        wrapped_encoder.disable_posted_callbacks();
        let base = AudioEncoderBase::new(callback_runner.clone());
        Self {
            wrapped_encoder: Some(Rc::new(RefCell::new(wrapped_encoder))),
            work_runner,
            callback_runner,
            base,
        }
    }

    /// `WrapCallback` for an output callback: it posts each call to the
    /// callback runner.
    fn wrap_output_cb(&self, cb: OutputCb) -> OutputCb {
        let callback_runner = self.callback_runner.clone();
        Rc::new(move |buffer, codec_description| {
            let cb = Rc::clone(&cb);
            callback_runner.post(move || cb(buffer, codec_description));
        })
    }

    /// `WrapCallback` for a status callback: it posts the call to the callback
    /// runner.
    fn wrap_status_cb(&self, cb: EncoderStatusCb) -> EncoderStatusCb {
        let callback_runner = self.callback_runner.clone();
        Box::new(move |status| {
            callback_runner.post(move || cb(status));
        })
    }

    /// The shared encoder. Only the work runner uses it.
    ///
    /// # Panics
    ///
    /// Panics when the encoder has been handed over to be dropped, which
    /// happens only in `drop`.
    fn encoder(&self) -> SharedEncoder {
        match &self.wrapped_encoder {
            Some(encoder) => Rc::clone(encoder),
            None => panic!("the encoder is dropped"),
        }
    }
}

impl Drop for OffloadingAudioEncoder {
    /// The wrapped encoder is dropped on the work runner, as the C++
    /// `DeleteSoon` does.
    fn drop(&mut self) {
        if let Some(encoder) = self.wrapped_encoder.take() {
            self.work_runner.post(move || drop(encoder));
        }
    }
}

impl AudioEncoder for OffloadingAudioEncoder {
    fn base(&self) -> &AudioEncoderBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut AudioEncoderBase {
        &mut self.base
    }

    fn initialize(&mut self, options: &Options, output_cb: OutputCb, done_cb: EncoderStatusCb) {
        let encoder = self.encoder();
        let options = options.clone();
        let output_cb = self.wrap_output_cb(output_cb);
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder
                .borrow_mut()
                .initialize(&options, output_cb, done_cb);
        });
    }

    fn encode(
        &mut self,
        audio_bus: Box<AudioBus<'static>>,
        capture_time: TimeTicks,
        done_cb: EncoderStatusCb,
    ) {
        let encoder = self.encoder();
        let done_cb = self.wrap_status_cb(done_cb);
        self.work_runner.post(move || {
            encoder
                .borrow_mut()
                .encode(audio_bus, capture_time, done_cb);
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

    use media_base_s1::audio_parameters::AudioParameters;
    use media_base_s12::audio_encoder::EncodedAudioBuffer;
    use media_base_s5::encoder_status::EncoderStatus;

    use super::*;

    /// A mock encoder. Each call completes at once, as the C++ test expects.
    struct MockAudioEncoder {
        base: AudioEncoderBase,
        log: Rc<RefCell<Vec<&'static str>>>,
        destructed: Rc<Cell<bool>>,
    }

    impl AudioEncoder for MockAudioEncoder {
        fn base(&self) -> &AudioEncoderBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut AudioEncoderBase {
            &mut self.base
        }

        fn initialize(
            &mut self,
            _options: &Options,
            output_cb: OutputCb,
            done_cb: EncoderStatusCb,
        ) {
            self.log.borrow_mut().push("initialize");
            done_cb(EncoderStatus::default());
            // The C++ test runs the output callback from here, too.
            let buffer = EncodedAudioBuffer::new(
                AudioParameters::default(),
                Vec::new(),
                TimeTicks::default(),
                chromium_base::time::TimeDelta::default(),
            );
            output_cb(buffer, None);
        }

        fn encode(
            &mut self,
            _audio_bus: Box<AudioBus<'static>>,
            _capture_time: TimeTicks,
            done_cb: EncoderStatusCb,
        ) {
            self.log.borrow_mut().push("encode");
            done_cb(EncoderStatus::default());
        }

        fn flush(&mut self, done_cb: EncoderStatusCb) {
            self.log.borrow_mut().push("flush");
            done_cb(EncoderStatus::default());
        }
    }

    impl Drop for MockAudioEncoder {
        fn drop(&mut self) {
            self.destructed.set(true);
        }
    }

    struct Fixture {
        work_runner: TaskQueue,
        callback_runner: TaskQueue,
        log: Rc<RefCell<Vec<&'static str>>>,
        destructed: Rc<Cell<bool>>,
        encoder: OffloadingAudioEncoder,
    }

    impl Fixture {
        fn new() -> Self {
            let work_runner = TaskQueue::default();
            let callback_runner = TaskQueue::default();
            let log = Rc::new(RefCell::new(Vec::new()));
            let destructed = Rc::new(Cell::new(false));
            let mock = MockAudioEncoder {
                base: AudioEncoderBase::new(callback_runner.clone()),
                log: Rc::clone(&log),
                destructed: Rc::clone(&destructed),
            };
            let encoder = OffloadingAudioEncoder::new(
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

        /// Runs both runners until neither has a task left. The work runner
        /// posts to the callback runner, and the other way round.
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

    #[test]
    fn initialize() {
        let mut f = Fixture::new();
        let called_done = Rc::new(Cell::new(false));
        let called_output = Rc::new(Cell::new(false));
        let output_cb: OutputCb = {
            let called_output = Rc::clone(&called_output);
            Rc::new(move |_buffer, _description| called_output.set(true))
        };
        let done_cb: EncoderStatusCb = {
            let called_done = Rc::clone(&called_done);
            Box::new(move |status| {
                assert!(status.is_ok());
                called_done.set(true);
            })
        };
        f.encoder
            .initialize(&Options::default(), output_cb, done_cb);
        f.run_loop();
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
        f.encoder.encode(
            Box::new(AudioBus::create(1, 1)),
            TimeTicks::default(),
            done_cb,
        );
        f.run_loop();
        assert!(called_done.get());
        assert_eq!(*f.log.borrow(), vec!["encode"]);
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
        let fixture_runner_loop = |w: &TaskQueue, c: &TaskQueue| loop {
            w.run_until_idle();
            c.run_until_idle();
            if w.pending_count() == 0 && c.pending_count() == 0 {
                break;
            }
        };
        fixture_runner_loop(&work_runner, &callback_runner);
        assert!(destructed.get());
    }
}
