// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/pipewire_desktop_capturer.{h,cc}`.
//!
//! The capturer wraps a [`CaptureStream`]. The stream holds a weak reference
//! to a callback, and the capturer gives it a weak reference to its own
//! frame sink, which forwards each frame to the callback that the caller
//! gave to `start()`. Dropping the capturer drops that sink, so the stream
//! stops calling it, as the C++ `WeakPtrFactory` does.
//!
//! Differences from the C++:
//! - The C++ `base::WeakPtr<CaptureStream>` is a `Weak<RefCell<S>>`. The
//!   stream is borrowed mutably for each call, so a frame callback that runs
//!   inside a call to the stream and calls back into this capturer panics on
//!   the borrow.
//! - The C++ destructor passes `nullptr` as the shared memory factory. The
//!   trait takes a `Box`, so the port passes a [`NoSharedMemoryFactory`].
//! - `NOTIMPLEMENTED()` in `BoostCaptureRate()` is not logged. The method does
//!   nothing.
//! - The trace events are left out. The frame trace ID comes from
//!   `next_perfetto_frame_trace_id()` of `remoting-codec-s1`, which is a
//!   process-wide counter in place of `NextPerfettoFrameTraceId()`.
//! - The C++ `SEQUENCE_CHECKER` is not checked. The capturer is used on one
//!   thread, as the stream is.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use remoting_base_s2::protocol::desktop_capturer::DesktopCapturer;
use remoting_codec_s1::webrtc_video_encoder::next_perfetto_frame_trace_id;
use remoting_host_s5::linux::capture_stream::CaptureStream;
use remoting_host_s8::pipewire_capture_stream::{
    CaptureResult, DesktopCapturerCallback, DesktopFrame, SharedMemoryFactory,
};

/// The callback that the stream never calls. A `Weak` to it has no value, so
/// it is the `nullptr` of the C++ `SetCallback()`.
struct NullCallback;

impl DesktopCapturerCallback for NullCallback {
    fn on_frame_capture_start(&self) {}

    fn on_capture_result(&self, _result: CaptureResult, _frame: Option<Box<DesktopFrame>>) {}
}

/// The shared memory factory that the destructor passes to the stream, in
/// place of the `nullptr` of the C++ code.
pub struct NoSharedMemoryFactory;

impl SharedMemoryFactory for NoSharedMemoryFactory {}

/// The state that the stream reaches through its weak callback. It is the
/// `PipewireDesktopCapturer` side of the C++ object that the stream calls.
struct FrameSink {
    /// `callback_`: the callback that `Start()` received. The C++ pointer is
    /// owned by the caller, and the port owns it through an `Rc`.
    callback: RefCell<Option<Rc<dyn DesktopCapturerCallback>>>,
    last_frame_trace_id: Cell<u64>,
    has_in_flight_trace_id: Cell<bool>,
}

impl DesktopCapturerCallback for FrameSink {
    fn on_frame_capture_start(&self) {
        self.last_frame_trace_id.set(next_perfetto_frame_trace_id());
        self.has_in_flight_trace_id.set(true);
        // The callback is cloned out of the cell, so no borrow is held while
        // it runs.
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback.on_frame_capture_start();
        }
    }

    fn on_capture_result(&self, result: CaptureResult, frame: Option<Box<DesktopFrame>>) {
        // A frame without a preceding start gets a new ID, so it does not reuse
        // the previous one.
        if !self.has_in_flight_trace_id.get() {
            self.last_frame_trace_id.set(next_perfetto_frame_trace_id());
        }
        self.has_in_flight_trace_id.set(false);
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback.on_capture_result(result, frame);
        }
    }
}

/// The weak callback that is given to the stream while frames are wanted.
fn frame_sink_weak(sink: &Rc<FrameSink>) -> Weak<dyn DesktopCapturerCallback> {
    let weak: Weak<FrameSink> = Rc::downgrade(sink);
    weak
}

/// The weak callback with no value, which the stream never calls.
fn null_weak() -> Weak<dyn DesktopCapturerCallback> {
    Weak::<NullCallback>::new()
}

/// `PipewireDesktopCapturer`: a [`DesktopCapturer`] over a [`CaptureStream`]
/// that the caller owns.
///
/// The stream type is constrained to the webrtc types of the trait:
/// the shared memory factory and the callback.
pub struct PipewireDesktopCapturer<
    S: CaptureStream<
            SharedMemoryFactory = dyn SharedMemoryFactory,
            Callback = dyn DesktopCapturerCallback,
        > + ?Sized,
> {
    stream: Weak<RefCell<S>>,
    paused: bool,
    sink: Rc<FrameSink>,
}

impl<S> PipewireDesktopCapturer<S>
where
    S: CaptureStream<
            SharedMemoryFactory = dyn SharedMemoryFactory,
            Callback = dyn DesktopCapturerCallback,
        > + ?Sized,
{
    /// Creates a capturer over `stream`. The capturer does not own the stream.
    pub fn new(stream: Weak<RefCell<S>>) -> Self {
        Self {
            stream,
            paused: false,
            sink: Rc::new(FrameSink {
                callback: RefCell::new(None),
                last_frame_trace_id: Cell::new(0),
                has_in_flight_trace_id: Cell::new(false),
            }),
        }
    }

    /// Runs `f` on the stream if it still exists. Returns `None` otherwise.
    fn with_stream<R>(&self, f: impl FnOnce(&mut S) -> R) -> Option<R> {
        let stream = self.stream.upgrade()?;
        let mut stream = stream.borrow_mut();
        Some(f(&mut stream))
    }
}

impl<S> DesktopCapturer for PipewireDesktopCapturer<S>
where
    S: CaptureStream<
            SharedMemoryFactory = dyn SharedMemoryFactory,
            Callback = dyn DesktopCapturerCallback,
        > + ?Sized,
{
    type Callback = dyn DesktopCapturerCallback;
    type SourceId = ();
    type SharedMemoryFactory = dyn SharedMemoryFactory;

    fn start(&mut self, callback: Box<dyn DesktopCapturerCallback>) {
        *self.sink.callback.borrow_mut() = Some(Rc::from(callback));
        let paused = self.paused;
        let weak = frame_sink_weak(&self.sink);
        self.with_stream(|stream| {
            if !paused {
                stream.set_callback(weak);
            }
            stream.start_video_capture();
        });
    }

    fn set_max_frame_rate(&mut self, max_frame_rate: u32) {
        self.with_stream(|stream| stream.set_max_frame_rate(max_frame_rate));
    }

    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<dyn SharedMemoryFactory>) {
        self.with_stream(|stream| stream.set_shared_memory_factory(shared_memory_factory));
    }

    fn pause(&mut self, pause: bool) {
        if self.paused == pause {
            return;
        }
        self.paused = pause;
        if self.sink.callback.borrow().is_none() {
            return;
        }
        let weak = if pause {
            null_weak()
        } else {
            frame_sink_weak(&self.sink)
        };
        let sink = Rc::clone(&self.sink);
        self.with_stream(|stream| {
            if pause {
                sink.has_in_flight_trace_id.set(false);
            }
            stream.set_callback(weak);
        });
    }

    fn boost_capture_rate(&mut self, _capture_interval: TimeDelta, _duration: TimeDelta) {
        // Not supported for Wayland. The C++ code logs NOTIMPLEMENTED.
    }

    fn get_last_frame_trace_id(&self) -> u64 {
        self.sink.last_frame_trace_id.get()
    }
}

impl<S> Drop for PipewireDesktopCapturer<S>
where
    S: CaptureStream<
            SharedMemoryFactory = dyn SharedMemoryFactory,
            Callback = dyn DesktopCapturerCallback,
        > + ?Sized,
{
    fn drop(&mut self) {
        self.with_stream(|stream| {
            stream.set_callback(null_weak());
            stream.stop_video_capture();
            stream.set_shared_memory_factory(Box::new(NoSharedMemoryFactory));
        });
    }
}

#[cfg(test)]
mod tests;
