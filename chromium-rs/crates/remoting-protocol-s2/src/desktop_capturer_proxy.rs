// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/desktop_capturer_proxy.{h,cc}`.
//!
//! The proxy is a desktop capturer that runs the real capturer on the capture
//! task runner, and delivers its frames to the caller's runner. The C++ proxy
//! and its `Core` run on two threads. Here the two runners are
//! [`SequencedTaskRunner`]s, and a runner that posts to the same thread gives
//! the same order of work. The `Core` is shared with `Rc`, which is why every
//! state is kept on one thread.
//!
//! The trace ID of a frame is read when the capturer's call returns, not inside
//! the callback. The capturer is mutably borrowed while it calls back, so the
//! callback cannot read its trace ID. See the crate documentation.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopCaptureResult;
use remoting_base_s2::protocol::desktop_capturer::DesktopCapturer;
use remoting_codec_s1::desktop_frame::DesktopFrame;
use remoting_protocol_s1::clipboard_thread_proxy::SequencedTaskRunner;

/// A frame that a capturer delivered, with its result.
type Delivered = (DesktopCaptureResult, Box<dyn DesktopFrame>);

/// A call on a capturer. It runs on the capture runner.
type CapturerTask<S, F> = Box<dyn FnOnce(&mut Capturer<S, F>)>;

/// Creates a capturer on the capture runner. `None` is a failed creation.
type CapturerCreator<S, F> = Box<dyn FnOnce() -> Option<Box<Capturer<S, F>>>>;

/// Sets the capturer from any thread, as `GetSetCapturerCallback` returns it.
type SetCapturerCallback<S, F> = Box<dyn FnOnce(Option<Box<Capturer<S, F>>>)>;

/// `webrtc::DesktopCapturer::Callback`: receives the frames of a capturer.
pub trait CapturerCallback {
    /// `OnFrameCaptureStart()`: the capturer has started a capture.
    fn on_frame_capture_start(&mut self);

    /// `OnCaptureResult()`: the capture has finished with `result`, and `frame`.
    fn on_capture_result(&mut self, result: DesktopCaptureResult, frame: Box<dyn DesktopFrame>);
}

/// A `webrtc::DesktopCapturer` that delivers to a [`CapturerCallback`], with
/// the source ID `S` and the shared memory factory `F`.
pub type Capturer<S, F> =
    dyn DesktopCapturer<Callback = dyn CapturerCallback, SourceId = S, SharedMemoryFactory = F>;

/// The state that the caller and the callbacks of the capturer share: the
/// callback of the caller, and the trace ID of the last frame.
#[derive(Default)]
pub struct ProxyShared {
    /// `callback_`. It is taken out while the callback runs, so that the
    /// callback can call the proxy. `None` is the null pointer.
    callback: Option<Box<dyn CapturerCallback>>,
    /// `Start()` has been called, which `CaptureFrame()` requires.
    started: bool,
    last_frame_trace_id: u64,
}

/// Results that the capturer delivers during a call to it. The trace ID is read
/// when that call returns.
#[derive(Default)]
struct CaptureSync {
    in_capturer_call: Cell<bool>,
    delivered: RefCell<VecDeque<Delivered>>,
}

/// Calls `callback` on the caller's side with the frame. The callback is taken
/// out of the shared state while it runs, and put back afterwards.
fn on_frame_captured(
    proxy: &Weak<RefCell<ProxyShared>>,
    result: DesktopCaptureResult,
    frame: Box<dyn DesktopFrame>,
    trace_id: u64,
) {
    let Some(shared) = proxy.upgrade() else {
        return;
    };
    shared.borrow_mut().last_frame_trace_id = trace_id;
    let callback = shared.borrow_mut().callback.take();
    if let Some(mut callback) = callback {
        callback.on_capture_result(result, frame);
        restore_callback(&shared, callback);
    }
}

/// `OnFrameCaptureStarting()`: tells the caller's callback that a capture has
/// started.
fn on_frame_capture_starting(proxy: &Weak<RefCell<ProxyShared>>) {
    let Some(shared) = proxy.upgrade() else {
        return;
    };
    let callback = shared.borrow_mut().callback.take();
    if let Some(mut callback) = callback {
        callback.on_frame_capture_start();
        restore_callback(&shared, callback);
    }
}

/// Puts a callback back after it has run. If the callback was replaced while
/// it ran, the new one stays.
fn restore_callback(shared: &RefCell<ProxyShared>, callback: Box<dyn CapturerCallback>) {
    let mut state = shared.borrow_mut();
    if state.callback.is_none() {
        state.callback = Some(callback);
    }
}

/// Posts the frame to the caller's runner, which calls the callback with it.
fn post_frame_captured(
    caller_task_runner: Option<&Rc<dyn SequencedTaskRunner>>,
    proxy: &Weak<RefCell<ProxyShared>>,
    result: DesktopCaptureResult,
    frame: Box<dyn DesktopFrame>,
    trace_id: u64,
) {
    let Some(caller) = caller_task_runner else {
        return;
    };
    let proxy = proxy.clone();
    caller.post_task(Box::new(move || {
        on_frame_captured(&proxy, result, frame, trace_id);
    }));
}

/// Runs `task` on the capturer, and then delivers the frames that the capturer
/// delivered during the call. Their trace ID is the one the capturer has when
/// the call returns.
fn run_capture_call<S, F>(
    sync: &CaptureSync,
    proxy: &Weak<RefCell<ProxyShared>>,
    caller_task_runner: Option<&Rc<dyn SequencedTaskRunner>>,
    capturer: &mut Capturer<S, F>,
    task: CapturerTask<S, F>,
) where
    S: Copy + 'static,
    F: ?Sized + 'static,
{
    sync.in_capturer_call.set(true);
    task(capturer);
    sync.in_capturer_call.set(false);

    let delivered = std::mem::take(&mut *sync.delivered.borrow_mut());
    if delivered.is_empty() {
        return;
    }
    let trace_id = capturer.get_last_frame_trace_id();
    for (result, frame) in delivered {
        post_frame_captured(caller_task_runner, proxy, result, frame, trace_id);
    }
}

/// `DesktopCapturerProxy::Core`: the capturer, which lives on the capture
/// runner.
struct Core<S: Copy + 'static, F: ?Sized + 'static> {
    self_ref: Weak<RefCell<Core<S, F>>>,
    proxy: Weak<RefCell<ProxyShared>>,
    capture_task_runner: Rc<dyn SequencedTaskRunner>,
    /// `caller_task_runner_`. It is set by `start`.
    caller_task_runner: Option<Rc<dyn SequencedTaskRunner>>,
    /// The capturer. It is `None` until it is set, and tasks wait for it.
    capturer: Option<Box<Capturer<S, F>>>,
    /// `pending_tasks_`: the calls that were made before the capturer was set.
    pending_tasks: VecDeque<CapturerTask<S, F>>,
    sync: Rc<CaptureSync>,
}

impl<S: Copy + 'static, F: ?Sized + 'static> Core<S, F> {
    /// `Core::Core()`.
    fn new(
        proxy: Weak<RefCell<ProxyShared>>,
        capture_task_runner: Rc<dyn SequencedTaskRunner>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|self_ref| {
            RefCell::new(Self {
                self_ref: self_ref.clone(),
                proxy,
                capture_task_runner,
                caller_task_runner: None,
                capturer: None,
                pending_tasks: VecDeque::new(),
                sync: Rc::new(CaptureSync::default()),
            })
        })
    }

    /// `Core::GetWeakPtr()`.
    fn get_weak_ptr(&self) -> Weak<RefCell<Self>> {
        self.self_ref.clone()
    }

    /// `Core::SetCapturer()`: sets the capturer, and then runs the calls that
    /// were waiting for it, in order. A null capturer is ignored.
    fn set_capturer(&mut self, capturer: Option<Box<Capturer<S, F>>>) {
        debug_assert!(self.capturer.is_none());
        let Some(capturer) = capturer else {
            return;
        };
        self.capturer = Some(capturer);
        while let Some(task) = self.pending_tasks.pop_front() {
            if let Some(capturer) = self.capturer.as_mut() {
                run_capture_call(
                    &self.sync,
                    &self.proxy,
                    self.caller_task_runner.as_ref(),
                    &mut **capturer,
                    task,
                );
            }
        }
    }

    /// `Core::CreateCapturer()`: runs `creator` on the capture runner, and sets
    /// the capturer that it returns. The log of a failed creation is not ported.
    fn create_capturer(core: &Rc<RefCell<Self>>, creator: CapturerCreator<S, F>) {
        let capturer = creator();
        core.borrow_mut().set_capturer(capturer);
    }

    /// Runs `task` on the capturer now, or when the capturer is set.
    fn run_capturer_task(&mut self, task: CapturerTask<S, F>) {
        if let Some(capturer) = self.capturer.as_mut() {
            run_capture_call(
                &self.sync,
                &self.proxy,
                self.caller_task_runner.as_ref(),
                &mut **capturer,
                task,
            );
        } else {
            self.pending_tasks.push_back(task);
        }
    }

    /// `Core::Start()`: sets the caller's runner, and starts the capturer with
    /// this core as its callback.
    fn start(&mut self, caller_task_runner: Rc<dyn SequencedTaskRunner>) {
        debug_assert!(self.caller_task_runner.is_none());
        self.caller_task_runner = Some(Rc::clone(&caller_task_runner));

        let callback: Box<dyn CapturerCallback> = Box::new(CoreCallback {
            core: self.self_ref.clone(),
            proxy: self.proxy.clone(),
            capture_task_runner: Rc::clone(&self.capture_task_runner),
            caller_task_runner,
            sync: Rc::clone(&self.sync),
        });
        self.run_capturer_task(Box::new(move |capturer| capturer.start(callback)));
    }

    /// `Core::SetSharedMemoryFactory()`.
    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<F>) {
        self.run_capturer_task(Box::new(move |capturer| {
            capturer.set_shared_memory_factory(shared_memory_factory);
        }));
    }

    /// `Core::SelectSource()`.
    fn select_source(&mut self, id: S) {
        self.run_capturer_task(Box::new(move |capturer| capturer.select_source(id)));
    }

    /// `Core::CaptureFrame()`.
    fn capture_frame(&mut self) {
        self.run_capturer_task(Box::new(|capturer| capturer.capture_frame()));
    }

    /// `Core::SetMaxFrameRate()`.
    fn set_max_frame_rate(&mut self, max_frame_rate: u32) {
        self.run_capturer_task(Box::new(move |capturer| {
            capturer.set_max_frame_rate(max_frame_rate);
        }));
    }

    /// `Core::Pause()`.
    fn pause(&mut self, pause: bool) {
        self.run_capturer_task(Box::new(move |capturer| capturer.pause(pause)));
    }

    /// `Core::BoostCaptureRate()`.
    fn boost_capture_rate(&mut self, capture_interval: TimeDelta, duration: TimeDelta) {
        self.run_capturer_task(Box::new(move |capturer| {
            capturer.boost_capture_rate(capture_interval, duration);
        }));
    }
}

/// `DesktopCapturerProxy::Core`'s `webrtc::DesktopCapturer::Callback` side. It
/// is the callback that the capturer calls.
struct CoreCallback<S: Copy + 'static, F: ?Sized + 'static> {
    core: Weak<RefCell<Core<S, F>>>,
    proxy: Weak<RefCell<ProxyShared>>,
    capture_task_runner: Rc<dyn SequencedTaskRunner>,
    caller_task_runner: Rc<dyn SequencedTaskRunner>,
    sync: Rc<CaptureSync>,
}

impl<S: Copy + 'static, F: ?Sized + 'static> CapturerCallback for CoreCallback<S, F> {
    /// `Core::OnFrameCaptureStart()`.
    fn on_frame_capture_start(&mut self) {
        let proxy = self.proxy.clone();
        self.caller_task_runner
            .post_task(Box::new(move || on_frame_capture_starting(&proxy)));
    }

    /// `Core::OnCaptureResult()`.
    fn on_capture_result(&mut self, result: DesktopCaptureResult, frame: Box<dyn DesktopFrame>) {
        // Inside a call to the capturer, the frame waits until the call returns,
        // because the trace ID can only be read then.
        if self.sync.in_capturer_call.get() {
            self.sync.delivered.borrow_mut().push_back((result, frame));
            return;
        }

        // Otherwise the capturer delivers the frame by itself, and the frame is
        // read on the capture runner, where the capturer is not borrowed.
        let core = self.core.clone();
        self.capture_task_runner.post_task(Box::new(move || {
            let Some(core) = core.upgrade() else {
                return;
            };
            let core = core.borrow();
            let trace_id = core
                .capturer
                .as_ref()
                .map_or(0, |capturer| capturer.get_last_frame_trace_id());
            post_frame_captured(
                core.caller_task_runner.as_ref(),
                &core.proxy,
                result,
                frame,
                trace_id,
            );
        }));
    }
}

/// `DesktopCapturerProxy`: a desktop capturer that runs on the capture runner.
pub struct DesktopCapturerProxy<S: Copy + 'static, F: ?Sized + 'static> {
    capture_task_runner: Rc<dyn SequencedTaskRunner>,
    caller_task_runner: Rc<dyn SequencedTaskRunner>,
    core: Rc<RefCell<Core<S, F>>>,
    shared: Rc<RefCell<ProxyShared>>,
}

impl<S: Copy + 'static, F: ?Sized + 'static> DesktopCapturerProxy<S, F> {
    /// `DesktopCapturerProxy(capture_task_runner)`. The C++ constructor takes the
    /// caller's runner from the current default runner when `Start` is called.
    /// Here it is passed in, since there is no current default runner.
    pub fn new(
        capture_task_runner: Rc<dyn SequencedTaskRunner>,
        caller_task_runner: Rc<dyn SequencedTaskRunner>,
    ) -> Self {
        let shared = Rc::new(RefCell::new(ProxyShared::default()));
        let core = Core::new(Rc::downgrade(&shared), Rc::clone(&capture_task_runner));
        Self {
            capture_task_runner,
            caller_task_runner,
            core,
            shared,
        }
    }

    /// `CreateCapturer()`: runs `creator` on the capture runner, and sets the
    /// capturer that it returns.
    pub fn create_capturer(&self, creator: CapturerCreator<S, F>) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner
            .post_task(Box::new(move || Core::create_capturer(&core, creator)));
    }

    /// `GetWeakPtr()`: a weak pointer to the state that the callbacks share.
    pub fn get_weak_ptr(&self) -> Weak<RefCell<ProxyShared>> {
        Rc::downgrade(&self.shared)
    }

    /// `set_capturer()`: sets the capturer from the capture runner's thread, or
    /// before the proxy is started.
    pub fn set_capturer(&self, capturer: Option<Box<Capturer<S, F>>>) {
        self.core.borrow_mut().set_capturer(capturer);
    }

    /// `GetSetCapturerCallback()`: a callback that sets the capturer from any
    /// thread. It posts to the capture runner, and does nothing if the proxy is
    /// gone by then.
    pub fn get_set_capturer_callback(&self) -> SetCapturerCallback<S, F> {
        let capture_task_runner = Rc::clone(&self.capture_task_runner);
        let core = self.core.borrow().get_weak_ptr();
        Box::new(move |capturer| {
            capture_task_runner.post_task(Box::new(move || {
                if let Some(core) = core.upgrade() {
                    core.borrow_mut().set_capturer(capturer);
                }
            }));
        })
    }
}

impl<S: Copy + 'static, F: ?Sized + 'static> Drop for DesktopCapturerProxy<S, F> {
    /// `~DesktopCapturerProxy()`: the core is deleted on the capture runner, after
    /// the tasks that are already queued there.
    fn drop(&mut self) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner
            .post_task(Box::new(move || drop(core)));
    }
}

impl<S: Copy + 'static, F: ?Sized + 'static> DesktopCapturer for DesktopCapturerProxy<S, F> {
    type Callback = dyn CapturerCallback;
    type SourceId = S;
    type SharedMemoryFactory = F;

    /// `Start()`: keeps `callback`, and starts the capturer on the capture runner.
    fn start(&mut self, callback: Box<dyn CapturerCallback>) {
        let previous = {
            let mut shared = self.shared.borrow_mut();
            shared.started = true;
            shared.callback.replace(callback)
        };
        // Dropping the old callback can run code, so it is dropped with no borrow.
        drop(previous);

        let core = Rc::clone(&self.core);
        let caller = Rc::clone(&self.caller_task_runner);
        self.capture_task_runner
            .post_task(Box::new(move || core.borrow_mut().start(caller)));
    }

    /// `SetSharedMemoryFactory()`.
    fn set_shared_memory_factory(&mut self, shared_memory_factory: Box<F>) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner.post_task(Box::new(move || {
            core.borrow_mut()
                .set_shared_memory_factory(shared_memory_factory);
        }));
    }

    /// `CaptureFrame()`. `Start()` must have been called.
    fn capture_frame(&mut self) {
        debug_assert!(self.shared.borrow().started);
        let core = Rc::clone(&self.core);
        self.capture_task_runner
            .post_task(Box::new(move || core.borrow_mut().capture_frame()));
    }

    /// `SelectSource()`.
    fn select_source(&mut self, id: S) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner
            .post_task(Box::new(move || core.borrow_mut().select_source(id)));
    }

    /// `SetMaxFrameRate()`.
    fn set_max_frame_rate(&mut self, max_frame_rate: u32) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner.post_task(Box::new(move || {
            core.borrow_mut().set_max_frame_rate(max_frame_rate);
        }));
    }

    /// `Pause()`.
    fn pause(&mut self, pause: bool) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner
            .post_task(Box::new(move || core.borrow_mut().pause(pause)));
    }

    /// `BoostCaptureRate()`.
    fn boost_capture_rate(&mut self, capture_interval: TimeDelta, duration: TimeDelta) {
        let core = Rc::clone(&self.core);
        self.capture_task_runner.post_task(Box::new(move || {
            core.borrow_mut()
                .boost_capture_rate(capture_interval, duration);
        }));
    }

    /// `GetLastFrameTraceId()`: the trace ID of the last frame that was delivered.
    fn get_last_frame_trace_id(&self) -> u64 {
        self.shared.borrow().last_frame_trace_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{size, BasicDesktopFrame};
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopCaptureResult as Result_;

    /// A task runner whose tasks run when the test pumps it.
    #[derive(Default)]
    struct FakeTaskRunner {
        tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    }

    impl SequencedTaskRunner for FakeTaskRunner {
        fn runs_tasks_in_current_sequence(&self) -> bool {
            true
        }

        fn post_task(&self, task: Box<dyn FnOnce()>) {
            self.tasks.borrow_mut().push_back(task);
        }
    }

    /// Runs the tasks of `runners` until none are left.
    fn pump(runners: &[&FakeTaskRunner]) {
        loop {
            let mut ran = false;
            for runner in runners {
                let task = runner.tasks.borrow_mut().pop_front();
                if let Some(task) = task {
                    task();
                    ran = true;
                }
            }
            if !ran {
                break;
            }
        }
    }

    /// A capturer that returns the trace IDs in order, as the C++ stub does.
    struct StubTraceIdCapturer {
        trace_ids: Vec<u64>,
        next_index: usize,
        last_frame_trace_id: u64,
        callback: Option<Box<dyn CapturerCallback>>,
    }

    impl DesktopCapturer for StubTraceIdCapturer {
        type Callback = dyn CapturerCallback;
        type SourceId = u32;
        type SharedMemoryFactory = ();

        fn start(&mut self, callback: Box<dyn CapturerCallback>) {
            self.callback = Some(callback);
        }

        fn capture_frame(&mut self) {
            if let Some(trace_id) = self.trace_ids.get(self.next_index) {
                self.last_frame_trace_id = *trace_id;
                self.next_index += 1;
            } else {
                self.last_frame_trace_id = 0;
            }
            let Some(callback) = self.callback.as_mut() else {
                return;
            };
            callback.on_frame_capture_start();
            callback.on_capture_result(
                DesktopCaptureResult::kSuccess,
                Box::new(BasicDesktopFrame::new(size(32, 32))),
            );
        }

        fn get_last_frame_trace_id(&self) -> u64 {
            self.last_frame_trace_id
        }
    }

    /// The caller's callback. It reads the trace ID of the proxy when a frame
    /// arrives, as the C++ test does.
    struct RecordingCapturerCallback {
        proxy: Weak<RefCell<ProxyShared>>,
        start_count: Rc<Cell<i32>>,
        observed_trace_ids: Rc<RefCell<Vec<u64>>>,
    }

    impl CapturerCallback for RecordingCapturerCallback {
        fn on_frame_capture_start(&mut self) {
            self.start_count.set(self.start_count.get() + 1);
        }

        fn on_capture_result(
            &mut self,
            result: DesktopCaptureResult,
            _frame: Box<dyn DesktopFrame>,
        ) {
            assert_eq!(result, Result_::kSuccess);
            let trace_id = self
                .proxy
                .upgrade()
                .map_or(0, |proxy| proxy.borrow().last_frame_trace_id);
            self.observed_trace_ids.borrow_mut().push(trace_id);
        }
    }

    #[test]
    fn propagates_last_frame_trace_id_across_threads() {
        let capture_task_runner = Rc::new(FakeTaskRunner::default());
        let caller_task_runner = Rc::new(FakeTaskRunner::default());
        let mut proxy = DesktopCapturerProxy::<u32, ()>::new(
            capture_task_runner.clone(),
            caller_task_runner.clone(),
        );
        assert_eq!(proxy.get_last_frame_trace_id(), 0);

        const FIRST_TRACE_ID: u64 = 0x1111_2222_3333_4444;
        const SECOND_TRACE_ID: u64 = 0x5555_6666_7777_8888;
        let trace_ids = vec![FIRST_TRACE_ID, SECOND_TRACE_ID];
        proxy.create_capturer(Box::new(move || {
            Some(Box::new(StubTraceIdCapturer {
                trace_ids,
                next_index: 0,
                last_frame_trace_id: 0,
                callback: None,
            }) as Box<Capturer<u32, ()>>)
        }));

        let start_count = Rc::new(Cell::new(0));
        let observed = Rc::new(RefCell::new(Vec::new()));
        proxy.start(Box::new(RecordingCapturerCallback {
            proxy: proxy.get_weak_ptr(),
            start_count: Rc::clone(&start_count),
            observed_trace_ids: Rc::clone(&observed),
        }));
        proxy.capture_frame();
        proxy.capture_frame();
        pump(&[&capture_task_runner, &caller_task_runner]);

        assert_eq!(start_count.get(), 2);
        assert_eq!(*observed.borrow(), vec![FIRST_TRACE_ID, SECOND_TRACE_ID]);
        assert_eq!(proxy.get_last_frame_trace_id(), SECOND_TRACE_ID);
    }
}
