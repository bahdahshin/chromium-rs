// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_video_track_source.h` and
//! `remoting/protocol/webrtc_video_track_source.cc`.
//!
//! The C++ class is a `webrtc::Notifier<webrtc::VideoTrackSourceInterface>`.
//! WebRTC is not in the workspace, so both bases are traits here:
//! [`VideoTrackSourceInterface`] is the interface that the class implements, and
//! [`VideoSinkInterface`] is the sink. The observer list of WebRTC's `Notifier`
//! is not kept: this class never registers an observer and never fires one.
//!
//! The frame type [`WebrtcVideoTrackSource`] sends is a parameter, see
//! [`WebrtcVideoFrame`]. The sink wants are a parameter too, so the class passes
//! them on as they are.
//!
//! The C++ `base::SequencedTaskRunner` is replaced by a [`TaskQueue`], which the
//! caller runs. The C++ `add_sink_callback_` is called on that queue.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use remoting_codec_s1::desktop_frame::DesktopFrame;
use remoting_codec_s1::webrtc_video_encoder::FrameStats;
use remoting_protocol_s2::webrtc_video_frame_adapter::UpdateRect;

/// `webrtc::VideoSinkInterface<T>`, which a sink implements.
pub trait VideoSinkInterface<F> {
    /// `OnFrame()`.
    fn on_frame(&self, frame: &F);
}

/// `webrtc::VideoFrame`, as far as the track source uses it.
pub trait WebrtcVideoFrame: Sized {
    /// `WebrtcVideoFrameAdapter::CreateVideoFrame()`: a frame that wraps
    /// `desktop_frame`, with `frame_stats` attached.
    fn create_video_frame(
        desktop_frame: Box<dyn DesktopFrame>,
        frame_stats: Option<Box<FrameStats>>,
    ) -> Self;

    /// `set_id()`. The id is the counter that the encoder uses to see dropped
    /// frames. `remoting-protocol-s2`'s `VideoFrame` has no setter for it, so the
    /// implementation for that type is missing.
    fn set_id(&mut self, id: u16);

    /// `set_update_rect()`. `remoting-protocol-s2`'s `VideoFrame` has no setter
    /// for the update rectangle either.
    fn set_update_rect(&mut self, update_rect: UpdateRect);

    /// `width()`.
    fn width(&self) -> i32;

    /// `height()`.
    fn height(&self) -> i32;
}

/// `webrtc::MediaSourceInterface::SourceState`. The WebRTC header is not in the
/// source tree, so these values were not compared with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceState {
    Initializing,
    Live,
    Ended,
    Muted,
}

/// `webrtc::VideoTrackSourceInterface::Stats`. The WebRTC struct is not in the
/// workspace. This class never fills it, so a unit struct stands in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats;

/// `webrtc::RecordableEncodedFrame`. The encoded sinks of this class are never
/// given a frame, so the type has no values.
#[derive(Debug)]
pub enum RecordableEncodedFrame {}

/// `webrtc::VideoTrackSourceInterface`, as `webrtc::Notifier` implements it for
/// this class. `W` is the sink wants, `webrtc::VideoSinkWants`.
pub trait VideoTrackSourceInterface<F, W> {
    /// `state()`.
    fn state(&self) -> SourceState;
    /// `remote()`.
    fn remote(&self) -> bool;
    /// `is_screencast()`.
    fn is_screencast(&self) -> bool;
    /// `needs_denoising()`: `None` is `std::nullopt`.
    fn needs_denoising(&self) -> Option<bool>;
    /// `GetStats()`.
    fn get_stats(&self, stats: &mut Stats) -> bool;
    /// `AddOrUpdateSink()`.
    fn add_or_update_sink(&self, sink: &Rc<dyn VideoSinkInterface<F>>, wants: &W);
    /// `RemoveSink()`.
    fn remove_sink(&self, sink: &Rc<dyn VideoSinkInterface<F>>);
    /// `SupportsEncodedOutput()`.
    fn supports_encoded_output(&self) -> bool;
    /// `GenerateKeyFrame()`.
    fn generate_key_frame(&self);
    /// `AddEncodedSink()`.
    fn add_encoded_sink(&self, sink: &Rc<dyn VideoSinkInterface<RecordableEncodedFrame>>);
    /// `RemoveEncodedSink()`.
    fn remove_encoded_sink(&self, sink: &Rc<dyn VideoSinkInterface<RecordableEncodedFrame>>);
}

/// `WebrtcVideoTrackSource::AddSinkCallback`: notified on the main queue
/// whenever a sink is added or updated.
pub type AddSinkCallback<W> = Rc<dyn Fn(&W)>;

/// `remoting::protocol::WebrtcVideoTrackSource`.
pub struct WebrtcVideoTrackSource<F: WebrtcVideoFrame + 'static, W: Clone + 'static> {
    /// `sink_`: held weakly, so the source does not keep the sink alive. The C++
    /// class holds a raw pointer.
    sink: RefCell<Option<Weak<dyn VideoSinkInterface<F>>>>,
    add_sink_callback: AddSinkCallback<W>,
    /// `main_task_runner_`.
    main_task_runner: TaskQueue,
    /// `pending_frame_`: the last frame that was received before the sink was set.
    pending_frame: RefCell<Option<F>>,
    /// `frame_id_`: the id of the next frame. It wraps around, as a `uint16_t`.
    frame_id: Cell<u16>,
    /// `weak_ptr_factory_`.
    weak_self: Weak<Self>,
}

impl<F: WebrtcVideoFrame + 'static, W: Clone + 'static> WebrtcVideoTrackSource<F, W> {
    /// `WebrtcVideoTrackSource(AddSinkCallback)`. The source is shared with
    /// `Rc`, as `webrtc::RefCountedObject` holds it in C++. The callback is
    /// notified on `main_task_runner`.
    pub fn new(add_sink_callback: AddSinkCallback<W>, main_task_runner: TaskQueue) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            sink: RefCell::new(None),
            add_sink_callback,
            main_task_runner,
            pending_frame: RefCell::new(None),
            frame_id: Cell::new(0),
            weak_self: weak_self.clone(),
        })
    }

    /// `SendCapturedFrame()`: sends a captured frame to the sink, if there is one.
    /// Otherwise the frame is kept, and sent when the sink is added. `frame_stats`
    /// is attached to the frame.
    pub fn send_captured_frame(
        &self,
        desktop_frame: Box<dyn DesktopFrame>,
        frame_stats: Option<Box<FrameStats>>,
    ) {
        let mut video_frame = F::create_video_frame(desktop_frame, frame_stats);

        // Wrap-around behavior of `++` is defined for unsigned types. The id is a
        // 16-bit number which wraps back to 0 many times during a connection.
        let id = self.frame_id.get();
        self.frame_id.set(id.wrapping_add(1));
        video_frame.set_id(id);

        let sink = self.sink.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(sink) = sink {
            sink.on_frame(&video_frame);
            return;
        }

        // Make the entire frame dirty.
        video_frame.set_update_rect(UpdateRect {
            offset_x: 0,
            offset_y: 0,
            width: video_frame.width(),
            height: video_frame.height(),
        });
        *self.pending_frame.borrow_mut() = Some(video_frame);
    }

    /// `SendPendingFrame()`: sends the frame that was kept, if any, to the sink.
    /// Runs on the main queue, after the sink was added.
    fn send_pending_frame(&self) {
        let Some(pending) = self.pending_frame.borrow_mut().take() else {
            return;
        };
        let sink = self.sink.borrow().as_ref().and_then(Weak::upgrade);
        // If the sink was removed before this runs, the frame has no sink, and it is
        // dropped here.
        if let Some(sink) = sink {
            sink.on_frame(&pending);
        }
    }
}

impl<F: WebrtcVideoFrame + 'static, W: Clone + 'static> VideoTrackSourceInterface<F, W>
    for WebrtcVideoTrackSource<F, W>
{
    fn state(&self) -> SourceState {
        SourceState::Live
    }

    fn remote(&self) -> bool {
        false
    }

    fn is_screencast(&self) -> bool {
        true
    }

    fn needs_denoising(&self) -> Option<bool> {
        None
    }

    fn get_stats(&self, _stats: &mut Stats) -> bool {
        false
    }

    /// `AddOrUpdateSink()`. The callback runs on the main queue, and then the
    /// pending frame, if any, is sent to the sink.
    fn add_or_update_sink(&self, sink: &Rc<dyn VideoSinkInterface<F>>, wants: &W) {
        let new_sink = Rc::downgrade(sink);
        // The same sink can be added more than once, but there should only be one in
        // total. When another sink replaces the current one, the C++ code logs a warning,
        // which this port does not record.
        *self.sink.borrow_mut() = Some(new_sink);

        let callback = Rc::clone(&self.add_sink_callback);
        let wants = wants.clone();
        let weak_self = self.weak_self.clone();
        self.main_task_runner.post(move || {
            callback(&wants);
            if let Some(source) = weak_self.upgrade() {
                source.send_pending_frame();
            }
        });
    }

    /// `RemoveSink()`. A sink that is not the current one does nothing. The C++
    /// code logs a warning in that case.
    fn remove_sink(&self, sink: &Rc<dyn VideoSinkInterface<F>>) {
        let mut current = self.sink.borrow_mut();
        let is_current = current
            .as_ref()
            .is_some_and(|existing| existing.ptr_eq(&Rc::downgrade(sink)));
        if is_current {
            *current = None;
        }
    }

    fn supports_encoded_output(&self) -> bool {
        false
    }

    fn generate_key_frame(&self) {}

    fn add_encoded_sink(&self, _sink: &Rc<dyn VideoSinkInterface<RecordableEncodedFrame>>) {}

    fn remove_encoded_sink(&self, _sink: &Rc<dyn VideoSinkInterface<RecordableEncodedFrame>>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
    use remoting_codec_s1::desktop_frame::{FourCc, BYTES_PER_PIXEL, FOURCC_ARGB};
    use remoting_codec_s1::desktop_region::DesktopRegion;
    use std::cell::RefCell;

    /// The sink wants of the tests. `webrtc::VideoSinkWants` has many fields, and
    /// the tests use only `max_framerate_fps`.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct VideoSinkWants {
        max_framerate_fps: i32,
    }

    /// A frame with the size of its desktop frame, and the id and update rectangle
    /// that the source sets.
    #[derive(Debug)]
    struct TestFrame {
        width: i32,
        height: i32,
        id: u16,
        update_rect: UpdateRect,
    }

    impl WebrtcVideoFrame for TestFrame {
        fn create_video_frame(
            desktop_frame: Box<dyn DesktopFrame>,
            _frame_stats: Option<Box<FrameStats>>,
        ) -> Self {
            let size = desktop_frame.size();
            Self {
                width: size.width,
                height: size.height,
                id: 0,
                update_rect: UpdateRect::default(),
            }
        }

        fn set_id(&mut self, id: u16) {
            self.id = id;
        }

        fn set_update_rect(&mut self, update_rect: UpdateRect) {
            self.update_rect = update_rect;
        }

        fn width(&self) -> i32 {
            self.width
        }

        fn height(&self) -> i32 {
            self.height
        }
    }

    /// `MockVideoSink`: records the width and the id of each frame.
    #[derive(Default)]
    struct MockVideoSink {
        frames: RefCell<Vec<(i32, u16)>>,
    }

    impl VideoSinkInterface<TestFrame> for MockVideoSink {
        fn on_frame(&self, frame: &TestFrame) {
            self.frames.borrow_mut().push((frame.width, frame.id));
        }
    }

    /// A desktop frame that owns its pixels, with an empty updated region.
    struct TestDesktopFrame {
        size: DesktopSize,
        updated_region: DesktopRegion,
        data: Vec<u8>,
    }

    impl DesktopFrame for TestDesktopFrame {
        fn size(&self) -> DesktopSize {
            DesktopSize {
                width: self.size.width,
                height: self.size.height,
            }
        }

        fn stride(&self) -> i32 {
            self.size.width * BYTES_PER_PIXEL
        }

        fn pixel_format(&self) -> FourCc {
            FOURCC_ARGB
        }

        fn updated_region(&self) -> &DesktopRegion {
            &self.updated_region
        }

        fn data(&self) -> Option<&[u8]> {
            Some(&self.data)
        }

        fn data_mut(&mut self) -> Option<&mut [u8]> {
            Some(&mut self.data)
        }
    }

    fn desktop_frame(width: i32, height: i32) -> Box<dyn DesktopFrame> {
        let len = usize::try_from(width * BYTES_PER_PIXEL * height).unwrap_or(0);
        Box::new(TestDesktopFrame {
            size: DesktopSize { width, height },
            updated_region: DesktopRegion::new(),
            data: vec![0; len],
        })
    }

    type Source = WebrtcVideoTrackSource<TestFrame, VideoSinkWants>;

    #[test]
    fn add_sink_triggers_callback() {
        let calls: Rc<RefCell<Vec<VideoSinkWants>>> = Rc::default();
        let recorded = Rc::clone(&calls);
        let queue = TaskQueue::default();
        let source = Source::new(
            Rc::new(move |wants: &VideoSinkWants| recorded.borrow_mut().push(*wants)),
            queue.clone(),
        );

        let sink: Rc<dyn VideoSinkInterface<TestFrame>> = Rc::new(MockVideoSink::default());
        let wants = VideoSinkWants {
            max_framerate_fps: 123,
        };
        source.add_or_update_sink(&sink, &wants);

        queue.run_until_idle();
        let calls = calls.borrow();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].max_framerate_fps, 123);
    }

    #[test]
    fn captured_frame_sent_to_added_sink() {
        let queue = TaskQueue::default();
        let source = Source::new(Rc::new(|_: &VideoSinkWants| {}), queue.clone());

        let mock = Rc::new(MockVideoSink::default());
        let sink: Rc<dyn VideoSinkInterface<TestFrame>> = mock.clone();
        source.add_or_update_sink(&sink, &VideoSinkWants::default());
        source.send_captured_frame(desktop_frame(123, 234), None);

        queue.run_until_idle();
        assert_eq!(*mock.frames.borrow(), [(123, 0)]);
    }

    #[test]
    fn frames_have_incrementing_ids() {
        let queue = TaskQueue::default();
        let source = Source::new(Rc::new(|_: &VideoSinkWants| {}), queue.clone());

        let mock = Rc::new(MockVideoSink::default());
        let sink: Rc<dyn VideoSinkInterface<TestFrame>> = mock.clone();
        source.add_or_update_sink(&sink, &VideoSinkWants::default());
        source.send_captured_frame(desktop_frame(100, 100), None);
        source.send_captured_frame(desktop_frame(100, 100), None);
        source.send_captured_frame(desktop_frame(100, 100), None);

        queue.run_until_idle();
        assert_eq!(*mock.frames.borrow(), [(100, 0), (100, 1), (100, 2)]);
    }

    /// `SendCapturedFrame()` before a sink is set keeps the frame, with its whole area
    /// dirty. `SendPendingFrame()` sends it once the sink is added.
    #[test]
    fn pending_frame_is_sent_when_sink_is_added() {
        let queue = TaskQueue::default();
        let source = Source::new(Rc::new(|_: &VideoSinkWants| {}), queue.clone());
        source.send_captured_frame(desktop_frame(50, 20), None);

        let mock = Rc::new(MockVideoSink::default());
        let sink: Rc<dyn VideoSinkInterface<TestFrame>> = mock.clone();
        source.add_or_update_sink(&sink, &VideoSinkWants::default());
        queue.run_until_idle();

        assert_eq!(*mock.frames.borrow(), [(50, 0)]);
        assert!(source.pending_frame.borrow().is_none());
    }
}
