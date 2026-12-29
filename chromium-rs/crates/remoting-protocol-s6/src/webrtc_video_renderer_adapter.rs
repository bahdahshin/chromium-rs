// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/webrtc_video_renderer_adapter.{h,cc}`.
//!
//! The adapter receives the frames of a WebRTC video track, converts each
//! frame from YUV to RGB on a worker thread, and hands the result to the
//! [`VideoRenderer`] of the client. It also pairs the client statistics of
//! each frame with the host statistics that arrive on the video-stats channel.
//!
//! WebRTC is not ported, so the calls that the adapter makes on a media stream,
//! a video track and a frame buffer are the traits [`MediaStream`],
//! [`VideoTrack`] and [`VideoFrameBuffer`] with the stand-in types
//! [`VideoFrame`] and [`PlanarYuv8Buffer`]. The libyuv calls are the trait
//! [`Libyuv`] of `remoting-codec-s1`, which the caller supplies.
//!
//! The C++ class is owned by its caller and is a sink of the track through a
//! raw pointer. In Rust the adapter is an `Rc` that the track holds a `Weak` to,
//! so [`WebrtcVideoRendererAdapter::new`] returns an `Rc`.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::time::{Clock, TimeTicks};
use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
use components_sync_s9::client_video_stats_dispatcher::ClientVideoStatsDispatcher;
use remoting_base_s2::protocol::message_pipe::MessagePipe;
use remoting_base_s4::compound_buffer::CompoundBuffer;
use remoting_codec_s1::desktop_frame::{DesktopFrame, FourCc, FOURCC_ABGR, FOURCC_ARGB};
use remoting_codec_s1::desktop_region::{rect_make_size, DesktopRegion};
use remoting_codec_s1::libyuv::{Libyuv, PlaneRef, YuvRef};
use remoting_codec_s1::utils::convert_yuv_to_desktop_frame;
use remoting_protocol_s1::frame_consumer::{FrameConsumer, PixelFormat};
use remoting_protocol_s2::frame_stats::{ClientFrameStats, FrameStats, HostFrameStats};
use remoting_protocol_s2::video_renderer::VideoRenderer;
use remoting_protocol_s2::video_stats_stub::VideoStatsStub;
use remoting_protocol_s3::webrtc_video_track_source::VideoSinkInterface;
use remoting_protocol_s4::channel_dispatcher_base::{
    ChannelDispatcherBase, ChannelDispatcherEventHandler,
};

use crate::system_clock::SystemClock;

/// `kMaxQueuedStats`: the most statistics that wait for their frame or their
/// message.
const MAX_QUEUED_STATS: usize = 200;

/// `NextAdapterTraceFlowPrefix()`: a prefix that is unique to each adapter, in
/// the upper 32 bits, so that the trace flows of two adapters do not collide.
pub fn next_adapter_trace_flow_prefix() -> u64 {
    static NEXT_ADAPTER_ID: AtomicU32 = AtomicU32::new(1);
    u64::from(NEXT_ADAPTER_ID.fetch_add(1, Ordering::Relaxed)) << 32
}

/// The key of an adapter in the table of [`REPLY_TARGETS`]. It is never reused.
static NEXT_ADAPTER_KEY: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The adapters of this thread, by key. A conversion that has finished is
    /// delivered by looking its adapter up here, on the thread of the adapter,
    /// because the adapter is not `Send`.
    static REPLY_TARGETS: RefCell<HashMap<u64, Weak<dyn ConvertedFrameSink>>> =
        RefCell::new(HashMap::new());
}

/// `webrtc::VideoTrackInterface`: the calls that the adapter makes on a track.
pub trait VideoTrack {
    /// `AddOrUpdateSink(sink, VideoSinkWants())`. The wants are the defaults.
    fn add_or_update_sink(&self, sink: Weak<dyn VideoSinkInterface<VideoFrame>>);

    /// `RemoveSink(sink)`. The sink is the one that was added, which the track
    /// compares by identity.
    fn remove_sink(&self, sink: &Weak<dyn VideoSinkInterface<VideoFrame>>);
}

/// `webrtc::MediaStreamInterface`: the calls that the adapter makes on a stream.
pub trait MediaStream {
    /// `id()`.
    fn id(&self) -> String;

    /// `GetVideoTracks()`.
    fn get_video_tracks(&self) -> Vec<Rc<dyn VideoTrack>>;
}

/// `webrtc::PlanarYuv8Buffer`: the planes of an I420 or an I444 frame. A plane
/// is a slice that holds its rows, each `stride` bytes after the last.
pub trait PlanarYuv8Buffer: Send + Sync {
    fn width(&self) -> i32;
    fn height(&self) -> i32;
    fn chroma_width(&self) -> i32;
    fn chroma_height(&self) -> i32;
    fn data_y(&self) -> &[u8];
    fn stride_y(&self) -> i32;
    fn data_u(&self) -> &[u8];
    fn stride_u(&self) -> i32;
    fn data_v(&self) -> &[u8];
    fn stride_v(&self) -> i32;
}

/// `webrtc::VideoFrameBuffer::Type`, for the types that the adapter reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoFrameBufferType {
    I420,
    I444,
    Native,
}

/// `webrtc::VideoFrameBuffer`. A buffer is read on the worker thread, so it is
/// `Send` and `Sync`.
pub trait VideoFrameBuffer: Send + Sync {
    fn buffer_type(&self) -> VideoFrameBufferType;
    fn width(&self) -> i32;
    fn height(&self) -> i32;

    /// `GetI444()`: the planes of an I444 buffer. Called only for those.
    fn get_i444(&self) -> Option<Arc<dyn PlanarYuv8Buffer>>;

    /// `ToI420()`: the planes of the buffer as I420, or `None` if the buffer
    /// cannot be converted.
    fn to_i420(&self) -> Option<Arc<dyn PlanarYuv8Buffer>>;
}

/// `webrtc::VideoFrame`, as far as the adapter reads it.
#[derive(Clone)]
pub struct VideoFrame {
    video_frame_buffer: Arc<dyn VideoFrameBuffer>,
    rtp_timestamp: u32,
    timestamp_us: i64,
}

impl VideoFrame {
    /// `VideoFrame::Builder()`.
    pub fn builder() -> VideoFrameBuilder {
        VideoFrameBuilder::default()
    }

    /// `video_frame_buffer()`.
    pub fn video_frame_buffer(&self) -> &Arc<dyn VideoFrameBuffer> {
        &self.video_frame_buffer
    }

    /// `rtp_timestamp()`.
    pub fn rtp_timestamp(&self) -> u32 {
        self.rtp_timestamp
    }

    /// `timestamp_us()`.
    pub fn timestamp_us(&self) -> i64 {
        self.timestamp_us
    }
}

/// `webrtc::VideoFrame::Builder`.
#[derive(Default)]
pub struct VideoFrameBuilder {
    video_frame_buffer: Option<Arc<dyn VideoFrameBuffer>>,
    rtp_timestamp: u32,
    timestamp_us: i64,
}

impl VideoFrameBuilder {
    /// `set_video_frame_buffer()`.
    pub fn set_video_frame_buffer(mut self, buffer: Arc<dyn VideoFrameBuffer>) -> Self {
        self.video_frame_buffer = Some(buffer);
        self
    }

    /// `set_rtp_timestamp()`.
    pub fn set_rtp_timestamp(mut self, rtp_timestamp: u32) -> Self {
        self.rtp_timestamp = rtp_timestamp;
        self
    }

    /// `set_timestamp_us()`.
    pub fn set_timestamp_us(mut self, timestamp_us: i64) -> Self {
        self.timestamp_us = timestamp_us;
        self
    }

    /// `build()`. Returns `None` if no buffer was set, which the C++ builder
    /// does not allow.
    pub fn build(self) -> Option<VideoFrame> {
        Some(VideoFrame {
            video_frame_buffer: self.video_frame_buffer?,
            rtp_timestamp: self.rtp_timestamp,
            timestamp_us: self.timestamp_us,
        })
    }
}

/// `DesktopSize::is_empty()`: true if the width or the height is not positive.
fn desktop_size_is_empty(width: i32, height: i32) -> bool {
    width <= 0 || height <= 0
}

/// `webrtc::TimeMicros()`: the current time in microseconds since the epoch.
fn webrtc_time_micros() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|since_epoch| i64::try_from(since_epoch.as_micros()).ok())
        .unwrap_or(0)
}

/// `GetYuvPlaneSpan()`: the bytes of a plane of `rows` rows of `width` bytes,
/// `stride` bytes apart. The span ends after the last byte of the last row.
///
/// # Panics
///
/// Panics if `width` or `rows` is not positive, if `stride` is less than
/// `width`, or if `data` is too short for the rows (the C++ `CHECK`s).
fn get_yuv_plane_span(data: &[u8], stride: i32, width: i32, rows: i32) -> &[u8] {
    assert!(width > 0, "width must be positive");
    assert!(rows > 0, "rows must be positive");
    assert!(stride >= width, "stride must not be less than the width");
    let stride = usize::try_from(stride).unwrap_or(0);
    let width = usize::try_from(width).unwrap_or(0);
    let rows = usize::try_from(rows).unwrap_or(0);
    let len = stride * (rows - 1) + width;
    assert!(data.len() >= len, "the plane is too short for its rows");
    &data[..len]
}

/// `ConvertYuvToRgb()`: converts `yuv_frame` into `rgb_frame`, which is ARGB,
/// and returns the frame that the renderer draws. It returns `None` if the
/// planes of the buffer cannot be read.
///
/// # Panics
///
/// Panics if `rgb_frame` is not ARGB, or if its size is not that of the
/// buffer, as the C++ `CHECK`s do.
fn convert_yuv_to_rgb(
    yuv_frame: &dyn VideoFrameBuffer,
    mut rgb_frame: Box<dyn DesktopFrame + Send>,
    pixel_format: PixelFormat,
    libyuv: &dyn Libyuv,
) -> Option<Box<dyn DesktopFrame + Send>> {
    assert!(
        rgb_frame.pixel_format() == FOURCC_ARGB,
        "the frame to convert into must be ARGB"
    );
    let size = rgb_frame.size();
    if desktop_size_is_empty(size.width, size.height) {
        return Some(rgb_frame);
    }

    let is_i444 = yuv_frame.buffer_type() == VideoFrameBufferType::I444;
    let planar = if is_i444 {
        yuv_frame.get_i444()
    } else {
        yuv_frame.to_i420()
    };
    let Some(planar) = planar else {
        eprintln!("Failed to obtain planar YUV buffer for video frame.");
        return None;
    };
    assert_eq!(planar.width(), size.width, "frame width differs");
    assert_eq!(planar.height(), size.height, "frame height differs");

    let width = planar.width();
    let height = planar.height();
    let uv_width = planar.chroma_width();
    let uv_height = planar.chroma_height();
    let y_span = get_yuv_plane_span(planar.data_y(), planar.stride_y(), width, height);
    let u_span = get_yuv_plane_span(planar.data_u(), planar.stride_u(), uv_width, uv_height);
    let v_span = get_yuv_plane_span(planar.data_v(), planar.stride_v(), uv_width, uv_height);

    let output_fourcc: FourCc = if pixel_format == PixelFormat::Bgra {
        FOURCC_ARGB
    } else {
        FOURCC_ABGR
    };
    let yuv = YuvRef {
        y: PlaneRef {
            data: y_span,
            stride: usize::try_from(planar.stride_y()).unwrap_or(0),
        },
        u: PlaneRef {
            data: u_span,
            stride: usize::try_from(planar.stride_u()).unwrap_or(0),
        },
        v: PlaneRef {
            data: v_span,
            stride: usize::try_from(planar.stride_v()).unwrap_or(0),
        },
    };
    convert_yuv_to_desktop_frame(libyuv, yuv, is_i444, output_fourcc, &mut *rgb_frame);

    // `mutable_updated_region()->AddRect(MakeSize(size))`. The frame that the
    // renderer draws reports the whole frame as updated.
    Some(Box::new(UpdatedRegionFrame::new(rgb_frame)))
}

/// A frame of the renderer whose updated region also holds the whole frame.
/// `webrtc::DesktopFrame` has no mutable region in the trait of
/// `remoting-codec-s1`, so the adapter wraps the frame and forwards the rest.
struct UpdatedRegionFrame {
    inner: Box<dyn DesktopFrame + Send>,
    updated_region: DesktopRegion,
}

impl UpdatedRegionFrame {
    fn new(inner: Box<dyn DesktopFrame + Send>) -> Self {
        let mut updated_region = inner.updated_region().clone();
        updated_region.add_rect(&rect_make_size(&inner.size()));
        Self {
            inner,
            updated_region,
        }
    }
}

impl DesktopFrame for UpdatedRegionFrame {
    fn size(&self) -> DesktopSize {
        self.inner.size()
    }

    fn stride(&self) -> i32 {
        self.inner.stride()
    }

    fn pixel_format(&self) -> FourCc {
        self.inner.pixel_format()
    }

    fn updated_region(&self) -> &DesktopRegion {
        &self.updated_region
    }

    fn data(&self) -> Option<&[u8]> {
        self.inner.data()
    }

    fn data_mut(&mut self) -> Option<&mut [u8]> {
        self.inner.data_mut()
    }
}

/// A conversion job that the worker thread runs.
struct ConvertJob {
    rtp_timestamp: u32,
    buffer: Arc<dyn VideoFrameBuffer>,
    rgb_frame: Box<dyn DesktopFrame + Send>,
    pixel_format: PixelFormat,
    client_stats: ClientFrameStats,
}

/// The result of a conversion, which goes back to the thread of the adapter.
struct Converted {
    rtp_timestamp: u32,
    client_stats: ClientFrameStats,
    frame: Option<Box<dyn DesktopFrame + Send>>,
}

/// The adapter, as the thread of its queue sees it when a conversion is done.
trait ConvertedFrameSink {
    fn on_converted(&self, converted: Converted);
}

/// The worker thread. It runs the jobs one at a time, in order, as the C++
/// sequenced task runner does, and posts each result to the queue of the
/// adapter. The thread ends when the adapter is dropped.
fn run_converter(
    jobs: mpsc::Receiver<ConvertJob>,
    poster: RemotePoster,
    key: u64,
    libyuv: Arc<dyn Libyuv + Send + Sync>,
) {
    for job in jobs {
        let frame = convert_yuv_to_rgb(&*job.buffer, job.rgb_frame, job.pixel_format, &*libyuv);
        let converted = Converted {
            rtp_timestamp: job.rtp_timestamp,
            client_stats: job.client_stats,
            frame,
        };
        poster.post(move || deliver_converted(key, converted));
    }
}

/// Runs on the queue of the adapter. The adapter may already be gone, in which
/// case the frame is dropped.
fn deliver_converted(key: u64, converted: Converted) {
    let sink =
        REPLY_TARGETS.with(|targets| targets.borrow().get(&key).and_then(|sink| sink.upgrade()));
    if let Some(sink) = sink {
        sink.on_converted(converted);
    }
}

/// `webrtc::VideoRenderer`'s frame consumer, for an adapter of renderer `R`.
/// Its frames are the `DesktopFrame`s that are converted on the worker thread.
pub trait AdapterRenderer:
    VideoRenderer<FrameConsumer: FrameConsumer<Frame = Box<dyn DesktopFrame + Send>>> + 'static
{
}

impl<R> AdapterRenderer for R where
    R: VideoRenderer<FrameConsumer: FrameConsumer<Frame = Box<dyn DesktopFrame + Send>>> + 'static
{
}

/// The `VideoStatsStub` of the adapter. The statistics channel calls it, and
/// it passes them on to the adapter while the adapter is alive.
struct VideoStatsStubImpl<R: AdapterRenderer> {
    adapter: Weak<WebrtcVideoRendererAdapter<R>>,
}

impl<R: AdapterRenderer> VideoStatsStub for VideoStatsStubImpl<R> {
    fn on_video_frame_stats(&mut self, frame_id: u32, frame_stats: &HostFrameStats) {
        if let Some(adapter) = self.adapter.upgrade() {
            adapter.on_video_frame_stats(frame_id, frame_stats.clone());
        }
    }
}

/// `WebrtcVideoRendererAdapter`: a sink of a video track that renders the
/// frames on the renderer of the client.
pub struct WebrtcVideoRendererAdapter<R: AdapterRenderer> {
    /// The key of this adapter in [`REPLY_TARGETS`].
    key: u64,
    /// The adapter as a `Weak`, which the track and the queue hold.
    self_weak: Weak<Self>,
    label: RefCell<String>,
    /// The upper 32 bits of the trace flow ids of this adapter.
    trace_flow_id_prefix: u64,
    /// `video_track_`: the track that the adapter is a sink of, if any.
    video_track: RefCell<Option<Rc<dyn VideoTrack>>>,
    /// `video_renderer_`. The C++ raw pointer is kept by the caller, so this is
    /// a `Weak`, and a frame is dropped when the renderer is gone.
    video_renderer: Weak<RefCell<R>>,
    /// `video_stats_dispatcher_`.
    video_stats_dispatcher: RefCell<Option<ClientVideoStatsDispatcher>>,
    /// The stub that the statistics dispatcher calls. It is owned here.
    video_stats_stub: Rc<RefCell<VideoStatsStubImpl<R>>>,
    /// The queue of the adapter. It runs on the thread of the adapter.
    task_queue: TaskQueue,
    /// The worker thread's inbox.
    converter: mpsc::Sender<ConvertJob>,
    /// `client_stats_queue_`: client statistics that wait for their host
    /// statistics.
    client_stats_queue: RefCell<VecDeque<(u32, ClientFrameStats)>>,
    /// `host_stats_queue_`: host statistics that wait for their frame.
    host_stats_queue: RefCell<VecDeque<(u32, HostFrameStats)>>,
}

impl<R: AdapterRenderer> WebrtcVideoRendererAdapter<R> {
    /// `WebrtcVideoRendererAdapter(label, video_renderer)`. The C++ constructor
    /// takes the current task runner and creates the converter thread pool; here
    /// those are `task_queue` and `libyuv`. The adapter must be made on the
    /// thread of `task_queue`.
    pub fn new(
        label: &str,
        video_renderer: Weak<RefCell<R>>,
        task_queue: TaskQueue,
        libyuv: Arc<dyn Libyuv + Send + Sync>,
    ) -> Rc<Self> {
        let key = NEXT_ADAPTER_KEY.fetch_add(1, Ordering::Relaxed);
        let (converter, jobs) = mpsc::channel();
        let poster = task_queue.remote_poster();
        // The thread is detached: it ends when `converter` is dropped.
        std::thread::spawn(move || run_converter(jobs, poster, key, libyuv));

        let adapter = Rc::new_cyclic(|weak| Self {
            key,
            self_weak: weak.clone(),
            label: RefCell::new(label.to_owned()),
            trace_flow_id_prefix: next_adapter_trace_flow_prefix(),
            video_track: RefCell::new(None),
            video_renderer,
            video_stats_dispatcher: RefCell::new(None),
            video_stats_stub: Rc::new(RefCell::new(VideoStatsStubImpl {
                adapter: weak.clone(),
            })),
            task_queue,
            converter,
            client_stats_queue: RefCell::new(VecDeque::new()),
            host_stats_queue: RefCell::new(VecDeque::new()),
        });
        let weak: Weak<Self> = Rc::downgrade(&adapter);
        let sink: Weak<dyn ConvertedFrameSink> = weak;
        REPLY_TARGETS.with(|targets| {
            targets.borrow_mut().insert(key, sink);
        });
        adapter
    }

    /// The label of the adapter. `set_media_stream` changes it.
    pub fn label(&self) -> String {
        self.label.borrow().clone()
    }

    /// `MakeTraceFlowId()`: the flow id of a frame, in this adapter's prefix.
    pub fn make_trace_flow_id(&self, rtp_timestamp: u32) -> u64 {
        self.trace_flow_id_prefix | u64::from(rtp_timestamp)
    }

    /// `SetMediaStream()`. The adapter removes itself from the track it was a
    /// sink of, and adds itself to the first video track of `media_stream`.
    ///
    /// # Panics
    ///
    /// Panics if `media_stream` has no video track, as the C++ `CHECK` does.
    pub fn set_media_stream(&self, media_stream: Rc<dyn MediaStream>) {
        *self.label.borrow_mut() = media_stream.id();

        let old_track = self.video_track.borrow_mut().take();
        if let Some(old_track) = old_track {
            old_track.remove_sink(&self.sink());
        }

        let video_tracks = media_stream.get_video_tracks();
        // The caller must verify that the media stream contains video tracks.
        let track = match video_tracks.first() {
            Some(track) => Rc::clone(track),
            None => panic!("Caller must verify that the media stream contains video tracks."),
        };
        if video_tracks.len() > 1 {
            eprintln!("Received media stream with multiple video tracks.");
        }

        *self.video_track.borrow_mut() = Some(Rc::clone(&track));
        track.add_or_update_sink(self.sink());
    }

    /// `SetVideoStatsChannel()`. Replaces the statistics dispatcher of the
    /// adapter with one that reads `message_pipe`.
    pub fn set_video_stats_channel(
        &self,
        stream_name: &str,
        message_pipe: Box<dyn MessagePipe<CompoundBuffer>>,
    ) {
        let stub: Rc<RefCell<dyn VideoStatsStub>> = self.video_stats_stub.clone();
        let dispatcher = ClientVideoStatsDispatcher::new(stream_name, Rc::downgrade(&stub));
        // The C++ code assigns the dispatcher, then calls `Init`. Here the
        // channel is opened before it is stored, so no callback can see it
        // half set up.
        dispatcher.base().init(message_pipe, self.self_weak.clone());
        let old_dispatcher = self.video_stats_dispatcher.borrow_mut().replace(dispatcher);
        drop(old_dispatcher);
    }

    /// The adapter as the sink that the track calls.
    fn sink(&self) -> Weak<dyn VideoSinkInterface<VideoFrame>> {
        self.self_weak.clone()
    }

    /// `HandleFrameOnMainThread()`: allocates the frame that the conversion
    /// writes, and sends the conversion to the worker thread.
    fn handle_frame_on_main_thread(
        &self,
        rtp_timestamp: u32,
        time_received: TimeTicks,
        buffer: Arc<dyn VideoFrameBuffer>,
    ) {
        // The C++ code notes that the frame is already decoded here, so the
        // receive time is the time of the frame's arrival.
        let client_stats = ClientFrameStats {
            time_received,
            ..ClientFrameStats::default()
        };

        // The renderer is gone, so the frame has nowhere to go.
        let Some(renderer) = self.video_renderer.upgrade() else {
            return;
        };
        let (rgb_frame, pixel_format) = {
            let mut renderer = renderer.borrow_mut();
            let consumer = renderer.get_frame_consumer();
            let rgb_frame = consumer.allocate_frame((buffer.width(), buffer.height()));
            (rgb_frame, consumer.get_pixel_format())
        };

        // The worker thread is gone only if a conversion has panicked, in which
        // case this frame is dropped.
        let _ = self.converter.send(ConvertJob {
            rtp_timestamp,
            buffer,
            rgb_frame,
            pixel_format,
            client_stats,
        });
    }

    /// `DrawFrame()`: passes a converted frame to the renderer. A frame that
    /// failed to convert is dropped.
    fn draw_converted_frame(
        &self,
        rtp_timestamp: u32,
        mut client_stats: ClientFrameStats,
        frame: Option<Box<dyn DesktopFrame + Send>>,
    ) {
        let Some(frame) = frame else {
            return;
        };
        client_stats.time_decoded = SystemClock.now_ticks();

        let Some(renderer) = self.video_renderer.upgrade() else {
            return;
        };
        // The consumer may call `done` while it draws. `done` runs as a task of
        // the queue, so that no borrow of the renderer is held when the
        // adapter reads its state.
        let weak = self.self_weak.clone();
        let queue = self.task_queue.clone();
        let done: Box<dyn FnOnce()> = Box::new(move || {
            queue.post(move || {
                if let Some(adapter) = weak.upgrade() {
                    adapter.frame_rendered(rtp_timestamp, client_stats);
                }
            });
        });
        renderer
            .borrow_mut()
            .get_frame_consumer()
            .draw_frame(frame, done);
    }

    /// `FrameRendered()`: pairs the rendered frame with its host statistics.
    fn frame_rendered(&self, rtp_timestamp: u32, mut client_stats: ClientFrameStats) {
        let connected = self
            .video_stats_dispatcher
            .borrow()
            .as_ref()
            .is_some_and(|dispatcher| dispatcher.base().is_connected());
        if !connected {
            return;
        }

        client_stats.time_rendered = SystemClock.now_ticks();

        // Drop all the host statistics for the frames before this one. They
        // come with no frame, which the host is not expected to send.
        let mut host_queue = self.host_stats_queue.borrow_mut();
        while host_queue
            .front()
            .is_some_and(|(timestamp, _)| *timestamp != rtp_timestamp)
        {
            eprintln!("Host sent VideoStats message for a frame that was never received.");
            host_queue.pop_front();
        }

        // Without the host statistics for this frame, the client statistics wait.
        if host_queue.is_empty() {
            drop(host_queue);
            let mut client_queue = self.client_stats_queue.borrow_mut();
            if client_queue.len() > MAX_QUEUED_STATS {
                drop(client_queue);
                eprintln!(
                    "video_stats channel is out of sync with the video stream. \
                     Performance stats will not be reported."
                );
                self.reset_video_stats_dispatcher();
                return;
            }
            client_queue.push_back((rtp_timestamp, client_stats));
            return;
        }

        let Some((_, host_stats)) = host_queue.pop_front() else {
            return;
        };
        drop(host_queue);
        self.report_frame_stats(FrameStats {
            host_stats,
            client_stats,
        });
    }

    /// `OnVideoFrameStats()`: pairs the host statistics with their frame.
    fn on_video_frame_stats(&self, rtp_timestamp: u32, host_stats: HostFrameStats) {
        let mut client_queue = self.client_stats_queue.borrow_mut();
        // Drop all the client statistics for the frames before this one.
        while client_queue
            .front()
            .is_some_and(|(timestamp, _)| *timestamp != rtp_timestamp)
        {
            client_queue.pop_front();
        }

        // Without the client statistics for this frame, the host statistics wait.
        if client_queue.is_empty() {
            drop(client_queue);
            let mut host_queue = self.host_stats_queue.borrow_mut();
            if host_queue.len() > MAX_QUEUED_STATS {
                drop(host_queue);
                eprintln!(
                    "video_stats channel is out of sync with the video stream. \
                     Performance stats will not be reported."
                );
                self.reset_video_stats_dispatcher();
                return;
            }
            host_queue.push_back((rtp_timestamp, host_stats));
            return;
        }

        let Some((_, client_stats)) = client_queue.pop_front() else {
            return;
        };
        drop(client_queue);
        self.report_frame_stats(FrameStats {
            host_stats,
            client_stats,
        });
    }

    /// Passes the statistics of a frame to the renderer's stats consumer.
    fn report_frame_stats(&self, frame_stats: FrameStats) {
        let Some(renderer) = self.video_renderer.upgrade() else {
            return;
        };
        renderer
            .borrow_mut()
            .get_frame_stats_consumer()
            .on_video_frame_stats(&frame_stats);
    }

    /// `video_stats_dispatcher_.reset()`. The dispatcher is dropped after the
    /// borrow ends.
    fn reset_video_stats_dispatcher(&self) {
        let dispatcher = self.video_stats_dispatcher.borrow_mut().take();
        drop(dispatcher);
    }
}

impl<R: AdapterRenderer> VideoSinkInterface<VideoFrame> for WebrtcVideoRendererAdapter<R> {
    /// `OnFrame()`. The C++ code posts the frame to its task runner. Here the
    /// frame is posted to the queue of the adapter, so `on_frame` must run on
    /// that queue's thread.
    fn on_frame(&self, frame: &VideoFrame) {
        // The host sets the playout delay to 0, so every frame is rendered as
        // soon as it is received.
        assert!(
            frame.timestamp_us() <= webrtc_time_micros(),
            "Received frame with playout delay greater than 0."
        );
        let rtp_timestamp = frame.rtp_timestamp();
        let time_received = SystemClock.now_ticks();
        let buffer = Arc::clone(frame.video_frame_buffer());
        let weak = self.self_weak.clone();
        self.task_queue.post(move || {
            if let Some(adapter) = weak.upgrade() {
                adapter.handle_frame_on_main_thread(rtp_timestamp, time_received, buffer);
            }
        });
    }
}

impl<R: AdapterRenderer> ChannelDispatcherEventHandler for WebrtcVideoRendererAdapter<R> {
    /// `OnChannelInitialized()`, which does nothing.
    fn on_channel_initialized(&self, _channel_dispatcher: &ChannelDispatcherBase) {}

    /// `OnChannelClosed()`.
    fn on_channel_closed(&self, _channel_dispatcher: &ChannelDispatcherBase) {
        eprintln!("video_stats channel was closed by the host.");
    }
}

impl<R: AdapterRenderer> ConvertedFrameSink for WebrtcVideoRendererAdapter<R> {
    fn on_converted(&self, converted: Converted) {
        self.draw_converted_frame(
            converted.rtp_timestamp,
            converted.client_stats,
            converted.frame,
        );
    }
}

impl<R: AdapterRenderer> Drop for WebrtcVideoRendererAdapter<R> {
    /// The destructor removes the adapter from the track it was a sink of. That
    /// is the track set by `set_media_stream`, even if the stream has changed
    /// since.
    fn drop(&mut self) {
        if let Some(track) = self.video_track.get_mut().take() {
            track.remove_sink(&self.sink());
        }
        let key = self.key;
        REPLY_TARGETS.with(|targets| {
            targets.borrow_mut().remove(&key);
        });
    }
}

#[cfg(test)]
mod tests;
