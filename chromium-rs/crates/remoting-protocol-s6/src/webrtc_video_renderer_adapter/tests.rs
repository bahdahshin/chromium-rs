// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use chromium_base::task::TaskQueue;
use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
use remoting_codec_s1::desktop_frame::{DesktopFrame, FourCc, BYTES_PER_PIXEL, FOURCC_ARGB};
use remoting_codec_s1::desktop_region::{rect_make_wh, DesktopRegion};
use remoting_codec_s1::libyuv::{I420Mut, Libyuv, Nv12Mut, PlaneMut, PlaneRef, YuvRef};
use remoting_codec_s1::utils::ScopedParallelConversionCpuCapForTesting;
use remoting_protocol_s1::frame_consumer::{FrameConsumer, PixelFormat};
use remoting_protocol_s2::frame_stats::{FrameStats, FrameStatsConsumer};
use remoting_protocol_s2::video_renderer::VideoRenderer;
use remoting_protocol_s3::webrtc_audio_fifo_sink_adapter::AudioTrack;
use remoting_protocol_s3::webrtc_video_track_source::VideoSinkInterface;

use super::*;

/// The planes of a test I420 or I444 frame, one byte per sample.
struct TestPlanes {
    width: i32,
    height: i32,
    chroma_width: i32,
    chroma_height: i32,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    stride_y: i32,
    stride_uv: i32,
}

impl PlanarYuv8Buffer for TestPlanes {
    fn width(&self) -> i32 {
        self.width
    }
    fn height(&self) -> i32 {
        self.height
    }
    fn chroma_width(&self) -> i32 {
        self.chroma_width
    }
    fn chroma_height(&self) -> i32 {
        self.chroma_height
    }
    fn data_y(&self) -> &[u8] {
        &self.y
    }
    fn stride_y(&self) -> i32 {
        self.stride_y
    }
    fn data_u(&self) -> &[u8] {
        &self.u
    }
    fn stride_u(&self) -> i32 {
        self.stride_uv
    }
    fn data_v(&self) -> &[u8] {
        &self.v
    }
    fn stride_v(&self) -> i32 {
        self.stride_uv
    }
}

/// `webrtc::I420Buffer`. The chroma planes are half the size.
struct TestI420 {
    planes: Arc<TestPlanes>,
}

impl VideoFrameBuffer for TestI420 {
    fn buffer_type(&self) -> VideoFrameBufferType {
        VideoFrameBufferType::I420
    }
    fn width(&self) -> i32 {
        self.planes.width
    }
    fn height(&self) -> i32 {
        self.planes.height
    }
    fn get_i444(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        None
    }
    fn to_i420(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        Some(self.planes.clone())
    }
}

/// `webrtc::I444Buffer`.
struct TestI444 {
    planes: Arc<TestPlanes>,
}

impl VideoFrameBuffer for TestI444 {
    fn buffer_type(&self) -> VideoFrameBufferType {
        VideoFrameBufferType::I444
    }
    fn width(&self) -> i32 {
        self.planes.width
    }
    fn height(&self) -> i32 {
        self.planes.height
    }
    fn get_i444(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        Some(self.planes.clone())
    }
    fn to_i420(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        Some(downsample_to_i420(&self.planes))
    }
}

/// `libyuv`'s 2x2 box filter for the chroma of an I444 frame, as `ToI420()`
/// does it.
fn downsample_to_i420(i444: &TestPlanes) -> Arc<dyn PlanarYuv8Buffer> {
    let (w, h) = (i444.width as usize, i444.height as usize);
    let (uv_w, uv_h) = (w.div_ceil(2), h.div_ceil(2));
    let stride = i444.stride_uv as usize;
    let mut u = vec![0u8; uv_w * uv_h];
    let mut v = vec![0u8; uv_w * uv_h];
    for row in 0..uv_h {
        for col in 0..uv_w {
            let mut sum_u = 0u32;
            let mut sum_v = 0u32;
            let mut count = 0u32;
            for y in (row * 2)..((row * 2) + 2).min(h) {
                for x in (col * 2)..((col * 2) + 2).min(w) {
                    sum_u += u32::from(i444.u[y * stride + x]);
                    sum_v += u32::from(i444.v[y * stride + x]);
                    count += 1;
                }
            }
            u[row * uv_w + col] = u8::try_from((sum_u + count / 2) / count).unwrap_or(0);
            v[row * uv_w + col] = u8::try_from((sum_v + count / 2) / count).unwrap_or(0);
        }
    }
    Arc::new(TestPlanes {
        width: i444.width,
        height: i444.height,
        chroma_width: uv_w as i32,
        chroma_height: uv_h as i32,
        y: i444.y.clone(),
        u,
        v,
        stride_y: i444.stride_y,
        stride_uv: uv_w as i32,
    })
}

/// A buffer whose `ToI420()` reports that it was called and returns nothing.
struct NullI420Buffer {
    width: i32,
    height: i32,
    to_i420_called: Mutex<Option<mpsc::Sender<()>>>,
}

impl VideoFrameBuffer for NullI420Buffer {
    fn buffer_type(&self) -> VideoFrameBufferType {
        VideoFrameBufferType::Native
    }
    fn width(&self) -> i32 {
        self.width
    }
    fn height(&self) -> i32 {
        self.height
    }
    fn get_i444(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        None
    }
    fn to_i420(&self) -> Option<Arc<dyn PlanarYuv8Buffer>> {
        let sender = self
            .to_i420_called
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(sender) = sender {
            // The receiver is waited on by the test.
            let _ = sender.send(());
        }
        None
    }
}

/// `CreatePatternI420Buffer()`.
fn create_pattern_i420_buffer(width: i32, height: i32) -> Arc<TestI420> {
    let uv_width = (width + 1) / 2;
    let uv_height = (height + 1) / 2;
    let (w, h) = (width as usize, height as usize);
    let (uw, uh) = (uv_width as usize, uv_height as usize);
    let mut y = vec![0u8; w * h];
    let mut u = vec![0u8; uw * uh];
    let mut v = vec![0u8; uw * uh];
    for row in 0..h {
        for col in 0..w {
            y[row * w + col] = 16 + u8::try_from((col * 5 + row * 9) % 210).unwrap_or(0);
        }
    }
    for row in 0..uh {
        for col in 0..uw {
            u[row * uw + col] = 32 + u8::try_from((col * 11 + row * 7) % 192).unwrap_or(0);
            v[row * uw + col] = 32 + u8::try_from((col * 13 + row * 3) % 192).unwrap_or(0);
        }
    }
    Arc::new(TestI420 {
        planes: Arc::new(TestPlanes {
            width,
            height,
            chroma_width: uv_width,
            chroma_height: uv_height,
            y,
            u,
            v,
            stride_y: width,
            stride_uv: uv_width,
        }),
    })
}

/// A `webrtc::DesktopFrame` that owns its pixels.
struct TestDesktopFrame {
    size: DesktopSize,
    pixel_format: FourCc,
    data: Vec<u8>,
    updated_region: DesktopRegion,
}

impl TestDesktopFrame {
    fn new_argb(width: i32, height: i32) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        Self {
            size: DesktopSize { width, height },
            pixel_format: FOURCC_ARGB,
            data: vec![0; len],
            updated_region: DesktopRegion::new(),
        }
    }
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
        self.pixel_format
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

/// `webrtc::DesktopFrame`'s row comparison of `AreDesktopFramesEqual()`.
fn desktop_frames_equal(a: &dyn DesktopFrame, b: &dyn DesktopFrame) -> bool {
    if a.size().width != b.size().width || a.size().height != b.size().height {
        return false;
    }
    let row_bytes = (a.size().width as usize) * 4;
    let (Some(data_a), Some(data_b)) = (a.data(), b.data()) else {
        return false;
    };
    let stride = a.stride() as usize;
    (0..a.size().height as usize).all(|row| {
        let start = row * stride;
        data_a.get(start..start + row_bytes) == data_b.get(start..start + row_bytes)
    })
}

/// The Libyuv of these tests. Its results are the expected values of the
/// tests, so the adapter is compared with the same conversion that it calls.
/// The arithmetic is the BT.601 conversion of `remoting-codec-s1`'s tests.
struct ReferenceLibyuv;

fn clamp_u8(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(0)
}

fn rgb_to_y(r: i32, g: i32, b: i32) -> u8 {
    clamp_u8(((66 * r + 129 * g + 25 * b + 128) >> 8) + 16)
}

fn rgb_to_u(r: i32, g: i32, b: i32) -> u8 {
    clamp_u8(((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128)
}

fn rgb_to_v(r: i32, g: i32, b: i32) -> u8 {
    clamp_u8(((112 * r - 94 * g - 18 * b + 128) >> 8) + 128)
}

fn yuv_to_rgb(y: i32, u: i32, v: i32) -> (u8, u8, u8) {
    let c = y - 16;
    let d = u - 128;
    let e = v - 128;
    (
        clamp_u8((298 * c + 409 * e + 128) >> 8),
        clamp_u8((298 * c - 100 * d - 208 * e + 128) >> 8),
        clamp_u8((298 * c + 516 * d + 128) >> 8),
    )
}

/// The red, green and blue of the ARGB pixel at (`x`, `y`) of `src`. The bytes
/// of an ARGB pixel are blue, green, red and alpha.
fn argb_rgb(src: &PlaneRef<'_>, x: usize, y: usize) -> (i32, i32, i32) {
    let offset = y * src.stride + 4 * x;
    let p = &src.data[offset..offset + 4];
    (i32::from(p[2]), i32::from(p[1]), i32::from(p[0]))
}

/// Writes the I420 or I444 planes of `src`, which is ARGB, with `sub` as the
/// chroma subsampling. Each chroma sample comes from the top left pixel of its
/// block.
fn argb_to_planes(
    src: PlaneRef<'_>,
    dst: &mut I420Mut<'_>,
    width: usize,
    height: usize,
    sub: usize,
) {
    for row in 0..height {
        for col in 0..width {
            let (r, g, b) = argb_rgb(&src, col, row);
            dst.y.data[row * dst.y.stride + col] = rgb_to_y(r, g, b);
        }
    }
    for row in (0..height).step_by(sub) {
        for col in (0..width).step_by(sub) {
            let (r, g, b) = argb_rgb(&src, col, row);
            let (cy, cx) = (row / sub, col / sub);
            dst.u.data[cy * dst.u.stride + cx] = rgb_to_u(r, g, b);
            dst.v.data[cy * dst.v.stride + cx] = rgb_to_v(r, g, b);
        }
    }
}

/// Writes ARGB or ABGR pixels from the I420 or I444 planes `src`.
fn yuv_to_rgb_planes(
    src: &YuvRef<'_>,
    dst: &mut PlaneMut<'_>,
    width: usize,
    height: usize,
    is_i444: bool,
    abgr: bool,
) {
    for row in 0..height {
        for col in 0..width {
            let (cy, cx) = if is_i444 {
                (row, col)
            } else {
                (row / 2, col / 2)
            };
            let y = i32::from(src.y.data[row * src.y.stride + col]);
            let u = i32::from(src.u.data[cy * src.u.stride + cx]);
            let v = i32::from(src.v.data[cy * src.v.stride + cx]);
            let (r, g, b) = yuv_to_rgb(y, u, v);
            let o = row * dst.stride + 4 * col;
            if abgr {
                dst.data[o..o + 4].copy_from_slice(&[r, g, b, 255]);
            } else {
                dst.data[o..o + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
    }
}

impl Libyuv for ReferenceLibyuv {
    fn argb_to_i420(&self, src: PlaneRef<'_>, mut dst: I420Mut<'_>, width: usize, height: usize) {
        argb_to_planes(src, &mut dst, width, height, 2);
    }

    fn argb_to_i444(&self, src: PlaneRef<'_>, mut dst: I420Mut<'_>, width: usize, height: usize) {
        argb_to_planes(src, &mut dst, width, height, 1);
    }

    fn argb_to_nv12(&self, src: PlaneRef<'_>, dst: Nv12Mut<'_>, width: usize, height: usize) {
        for row in 0..height {
            for col in 0..width {
                let (r, g, b) = argb_rgb(&src, col, row);
                dst.y.data[row * dst.y.stride + col] = rgb_to_y(r, g, b);
            }
        }
        for row in (0..height).step_by(2) {
            for col in (0..width).step_by(2) {
                let (r, g, b) = argb_rgb(&src, col, row);
                let offset = (row / 2) * dst.uv.stride + 2 * (col / 2);
                dst.uv.data[offset] = rgb_to_u(r, g, b);
                dst.uv.data[offset + 1] = rgb_to_v(r, g, b);
            }
        }
    }

    fn i420_to_argb(&self, src: YuvRef<'_>, mut dst: PlaneMut<'_>, width: usize, height: usize) {
        yuv_to_rgb_planes(&src, &mut dst, width, height, false, false);
    }

    fn i420_to_abgr(&self, src: YuvRef<'_>, mut dst: PlaneMut<'_>, width: usize, height: usize) {
        yuv_to_rgb_planes(&src, &mut dst, width, height, false, true);
    }

    fn i444_to_argb(&self, src: YuvRef<'_>, mut dst: PlaneMut<'_>, width: usize, height: usize) {
        yuv_to_rgb_planes(&src, &mut dst, width, height, true, false);
    }

    fn i444_to_abgr(&self, src: YuvRef<'_>, mut dst: PlaneMut<'_>, width: usize, height: usize) {
        yuv_to_rgb_planes(&src, &mut dst, width, height, true, true);
    }
}

/// The frame consumer of the fake renderer. It records each frame it draws.
struct FakeFrameConsumer {
    pixel_format: PixelFormat,
    received: Vec<Box<dyn DesktopFrame + Send>>,
}

impl FrameConsumer for FakeFrameConsumer {
    type Frame = Box<dyn DesktopFrame + Send>;

    fn allocate_frame(&mut self, size: (i32, i32)) -> Self::Frame {
        Box::new(TestDesktopFrame::new_argb(size.0, size.1))
    }

    fn draw_frame(&mut self, frame: Self::Frame, done: Box<dyn FnOnce()>) {
        self.received.push(frame);
        done();
    }

    fn get_pixel_format(&mut self) -> PixelFormat {
        self.pixel_format
    }
}

/// The statistics consumer of the fake renderer, which ignores the statistics.
struct FakeStatsConsumer;

impl FrameStatsConsumer for FakeStatsConsumer {
    fn on_video_frame_stats(&mut self, _stats: &FrameStats) {}
}

/// `FakeVideoRenderer`, which is written for these tests.
struct FakeVideoRenderer {
    video_stub: (),
    frame_consumer: FakeFrameConsumer,
    stats_consumer: FakeStatsConsumer,
}

impl FakeVideoRenderer {
    fn new() -> Self {
        Self {
            video_stub: (),
            frame_consumer: FakeFrameConsumer {
                pixel_format: PixelFormat::Bgra,
                received: Vec::new(),
            },
            stats_consumer: FakeStatsConsumer,
        }
    }
}

impl VideoRenderer for FakeVideoRenderer {
    type ClientContext = ();
    type VideoStub = ();
    type FrameConsumer = FakeFrameConsumer;

    fn initialize(
        &mut self,
        _client_context: &(),
        _stats_consumer: Weak<RefCell<dyn FrameStatsConsumer>>,
    ) -> bool {
        true
    }

    fn get_video_stub(&mut self) -> &mut () {
        &mut self.video_stub
    }

    fn get_frame_consumer(&mut self) -> &mut FakeFrameConsumer {
        &mut self.frame_consumer
    }

    fn get_frame_stats_consumer(&mut self) -> &mut dyn FrameStatsConsumer {
        &mut self.stats_consumer
    }
}

/// A track that records the sinks that are added to it and removed from it.
#[derive(Default)]
struct FakeVideoTrack {
    adds: RefCell<Vec<Weak<dyn VideoSinkInterface<VideoFrame>>>>,
    removes: RefCell<Vec<Weak<dyn VideoSinkInterface<VideoFrame>>>>,
}

impl VideoTrack for FakeVideoTrack {
    fn add_or_update_sink(&self, sink: Weak<dyn VideoSinkInterface<VideoFrame>>) {
        self.adds.borrow_mut().push(sink);
    }

    fn remove_sink(&self, sink: &Weak<dyn VideoSinkInterface<VideoFrame>>) {
        self.removes.borrow_mut().push(sink.clone());
    }
}

/// How many of `sinks` are `sink`, by identity.
fn count_sink(
    sinks: &RefCell<Vec<Weak<dyn VideoSinkInterface<VideoFrame>>>>,
    sink: &Weak<dyn VideoSinkInterface<VideoFrame>>,
) -> usize {
    sinks
        .borrow()
        .iter()
        .filter(|candidate| Weak::ptr_eq(candidate, sink))
        .count()
}

/// A stream whose tracks the test sets.
struct FakeMediaStream {
    id: String,
    tracks: RefCell<Vec<Rc<dyn VideoTrack>>>,
}

impl MediaStream for FakeMediaStream {
    fn id(&self) -> String {
        self.id.clone()
    }

    fn get_video_tracks(&self) -> Vec<Rc<dyn VideoTrack>> {
        self.tracks.borrow().clone()
    }

    fn get_audio_tracks(&self) -> Vec<Rc<dyn AudioTrack>> {
        Vec::new()
    }
}

type Adapter = WebrtcVideoRendererAdapter<FakeVideoRenderer>;

fn new_adapter(renderer: &Rc<RefCell<FakeVideoRenderer>>, queue: &TaskQueue) -> Rc<Adapter> {
    Adapter::new(
        "test_stream",
        Rc::downgrade(renderer),
        queue.clone(),
        Arc::new(ReferenceLibyuv),
    )
}

/// Runs the queue until `count` frames have been drawn. The conversions run on
/// the worker thread, and their results are tasks of the queue.
fn wait_for_frames(queue: &TaskQueue, renderer: &Rc<RefCell<FakeVideoRenderer>>, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while renderer.borrow().frame_consumer.received.len() < count {
        assert!(Instant::now() < deadline, "timed out waiting for frames");
        queue.run_until_remote_task(Duration::from_millis(50));
    }
}

fn video_frame(buffer: Arc<dyn VideoFrameBuffer>, rtp_timestamp: u32) -> VideoFrame {
    VideoFrame::builder()
        .set_video_frame_buffer(buffer)
        .set_timestamp_us(0)
        .set_rtp_timestamp(rtp_timestamp)
        .build()
        .expect("the test frames have a buffer")
}

#[test]
fn dangling_sink_after_track_swap() {
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);
    let sink = adapter.sink();

    let track0 = Rc::new(FakeVideoTrack::default());
    let track1 = Rc::new(FakeVideoTrack::default());
    let stream = Rc::new(FakeMediaStream {
        id: "test_stream".to_owned(),
        tracks: RefCell::new(vec![track0.clone()]),
    });

    // Initial tracks: [track0]. The adapter is added to track0.
    adapter.set_media_stream(stream.clone());
    assert_eq!(count_sink(&track0.adds, &sink), 1);

    // Swap tracks: [track1]. Nothing is changed on track1 by the swap.
    stream.tracks.replace(vec![track1.clone()]);

    // On destruction, the adapter is removed from the original track (track0).
    drop(adapter);
    assert_eq!(count_sink(&track1.removes, &sink), 0);
    assert_eq!(count_sink(&track0.removes, &sink), 1);
}

#[test]
fn dangling_sink_after_set_media_stream_replace() {
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);
    let sink = adapter.sink();

    let track0 = Rc::new(FakeVideoTrack::default());
    let stream0 = Rc::new(FakeMediaStream {
        id: "test_stream".to_owned(),
        tracks: RefCell::new(vec![track0.clone()]),
    });
    let track1 = Rc::new(FakeVideoTrack::default());
    let stream1 = Rc::new(FakeMediaStream {
        id: "test_stream".to_owned(),
        tracks: RefCell::new(vec![track1.clone()]),
    });

    // First SetMediaStream.
    adapter.set_media_stream(stream0);
    assert_eq!(count_sink(&track0.adds, &sink), 1);

    // Second SetMediaStream. The adapter is removed from track0 before it is
    // added to track1.
    adapter.set_media_stream(stream1);
    assert_eq!(count_sink(&track0.removes, &sink), 1);
    assert_eq!(count_sink(&track1.adds, &sink), 1);

    // On destruction, it is removed from track1.
    drop(adapter);
    assert_eq!(count_sink(&track1.removes, &sink), 1);
}

#[test]
fn on_frame_converts_below_threshold_i420_to_rgba() {
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);

    renderer.borrow_mut().frame_consumer.pixel_format = PixelFormat::Rgba;
    let small_i420 = create_pattern_i420_buffer(32, 24);
    adapter.on_frame(&video_frame(small_i420.clone(), 1000));
    wait_for_frames(&queue, &renderer, 1);

    let renderer_ref = renderer.borrow();
    let received = &renderer_ref.frame_consumer.received;
    assert_eq!(received.len(), 1);
    let rgba_frame = received.last().expect("one frame was received");

    let planes = small_i420.planes.clone();
    let mut expected = TestDesktopFrame::new_argb(32, 24);
    let y = YuvRef {
        y: PlaneRef {
            data: &planes.y,
            stride: planes.stride_y as usize,
        },
        u: PlaneRef {
            data: &planes.u,
            stride: planes.stride_uv as usize,
        },
        v: PlaneRef {
            data: &planes.v,
            stride: planes.stride_uv as usize,
        },
    };
    let stride = expected.stride() as usize;
    ReferenceLibyuv.i420_to_abgr(
        y,
        PlaneMut {
            data: &mut expected.data,
            stride,
        },
        32,
        24,
    );
    assert!(desktop_frames_equal(&**rgba_frame, &expected));
    assert!(rgba_frame
        .updated_region()
        .equals(&DesktopRegion::from_rect(&rect_make_wh(32, 24))));
}

#[test]
fn on_frame_converts_parallel_i420_to_bgra() {
    let _force_parallel = ScopedParallelConversionCpuCapForTesting::new(4);
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);

    renderer.borrow_mut().frame_consumer.pixel_format = PixelFormat::Bgra;
    let large_i420 = create_pattern_i420_buffer(1024, 542);
    adapter.on_frame(&video_frame(large_i420.clone(), 2000));
    wait_for_frames(&queue, &renderer, 1);

    let renderer_ref = renderer.borrow();
    let received = &renderer_ref.frame_consumer.received;
    assert_eq!(received.len(), 1);
    let bgra_frame = received.last().expect("one frame was received");

    let planes = large_i420.planes.clone();
    let mut expected = TestDesktopFrame::new_argb(1024, 542);
    let y = YuvRef {
        y: PlaneRef {
            data: &planes.y,
            stride: planes.stride_y as usize,
        },
        u: PlaneRef {
            data: &planes.u,
            stride: planes.stride_uv as usize,
        },
        v: PlaneRef {
            data: &planes.v,
            stride: planes.stride_uv as usize,
        },
    };
    let stride = expected.stride() as usize;
    ReferenceLibyuv.i420_to_argb(
        y,
        PlaneMut {
            data: &mut expected.data,
            stride,
        },
        1024,
        542,
    );
    assert!(desktop_frames_equal(&**bgra_frame, &expected));
    assert!(bgra_frame
        .updated_region()
        .equals(&DesktopRegion::from_rect(&rect_make_wh(1024, 542))));
}

#[test]
fn on_frame_preserves_order_when_large_frame_precedes_small_frame() {
    let _force_parallel = ScopedParallelConversionCpuCapForTesting::new(4);
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);

    let large_i420 = create_pattern_i420_buffer(1024, 542);
    let small_i420 = create_pattern_i420_buffer(32, 24);
    adapter.on_frame(&video_frame(large_i420, 2000));
    adapter.on_frame(&video_frame(small_i420, 2001));
    wait_for_frames(&queue, &renderer, 2);

    let renderer_ref = renderer.borrow();
    let received = &renderer_ref.frame_consumer.received;
    assert_eq!(received.len(), 2);
    assert!(received
        .first()
        .is_some_and(|frame| frame.size().width == 1024 && frame.size().height == 542));
    assert!(received
        .last()
        .is_some_and(|frame| frame.size().width == 32 && frame.size().height == 24));
}

#[test]
fn on_frame_preserves_i444_chroma_without_i420_downsampling() {
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);

    const WIDTH: i32 = 16;
    const HEIGHT: i32 = 16;
    // Alternating complementary chroma columns: (U=32, V=224) and (U=224, V=32).
    // Downsampling averages each 2x2 chroma block to neutral gray, while the
    // I444 conversion keeps the distinct colors of each pixel.
    let n = (WIDTH * HEIGHT) as usize;
    let mut u = vec![0u8; n];
    let mut v = vec![0u8; n];
    for row in 0..HEIGHT as usize {
        for col in 0..WIDTH as usize {
            let even_col = col % 2 == 0;
            u[row * WIDTH as usize + col] = if even_col { 32 } else { 224 };
            v[row * WIDTH as usize + col] = if even_col { 224 } else { 32 };
        }
    }
    let planes = Arc::new(TestPlanes {
        width: WIDTH,
        height: HEIGHT,
        chroma_width: WIDTH,
        chroma_height: HEIGHT,
        y: vec![128; n],
        u,
        v,
        stride_y: WIDTH,
        stride_uv: WIDTH,
    });
    let i444: Arc<dyn VideoFrameBuffer> = Arc::new(TestI444 {
        planes: planes.clone(),
    });
    adapter.on_frame(&video_frame(i444, 3000));
    wait_for_frames(&queue, &renderer, 1);

    let renderer_ref = renderer.borrow();
    let received = &renderer_ref.frame_consumer.received;
    assert_eq!(received.len(), 1);
    let actual = received.last().expect("one frame was received");

    let mut expected = TestDesktopFrame::new_argb(WIDTH, HEIGHT);
    let y = YuvRef {
        y: PlaneRef {
            data: &planes.y,
            stride: WIDTH as usize,
        },
        u: PlaneRef {
            data: &planes.u,
            stride: WIDTH as usize,
        },
        v: PlaneRef {
            data: &planes.v,
            stride: WIDTH as usize,
        },
    };
    let stride = expected.stride() as usize;
    ReferenceLibyuv.i444_to_argb(
        y,
        PlaneMut {
            data: &mut expected.data,
            stride,
        },
        WIDTH as usize,
        HEIGHT as usize,
    );
    assert!(desktop_frames_equal(&**actual, &expected));

    // The output keeps the full 4:4:4 chroma, so it differs from the frame that
    // is converted after downsampling to I420.
    let downsampled = downsample_to_i420(&planes);
    let mut lossy = TestDesktopFrame::new_argb(WIDTH, HEIGHT);
    let y = YuvRef {
        y: PlaneRef {
            data: downsampled.data_y(),
            stride: downsampled.stride_y() as usize,
        },
        u: PlaneRef {
            data: downsampled.data_u(),
            stride: downsampled.stride_u() as usize,
        },
        v: PlaneRef {
            data: downsampled.data_v(),
            stride: downsampled.stride_v() as usize,
        },
    };
    let stride = lossy.stride() as usize;
    ReferenceLibyuv.i420_to_argb(
        y,
        PlaneMut {
            data: &mut lossy.data,
            stride,
        },
        WIDTH as usize,
        HEIGHT as usize,
    );
    assert!(!desktop_frames_equal(&**actual, &lossy));
}

#[test]
fn on_frame_drops_frame_when_to_i420_returns_null() {
    let queue = TaskQueue::default();
    let renderer = Rc::new(RefCell::new(FakeVideoRenderer::new()));
    let adapter = new_adapter(&renderer, &queue);

    let (called_tx, called_rx) = mpsc::channel();
    let null_buffer = Arc::new(NullI420Buffer {
        width: 32,
        height: 24,
        to_i420_called: Mutex::new(Some(called_tx)),
    });
    adapter.on_frame(&video_frame(null_buffer, 4000));

    // The frame is posted to the queue, and ToI420() runs on the worker thread.
    // Run the queue until ToI420() has been called.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if called_rx.try_recv().is_ok() {
            break;
        }
        assert!(Instant::now() < deadline, "ToI420() was not called");
        queue.run_until_remote_task(Duration::from_millis(50));
    }
    // The worker posts its reply, which carries no frame, after ToI420(). Run
    // the queue so that the reply is delivered if it has not been yet.
    queue.run_until_remote_task(Duration::from_secs(1));

    assert!(renderer.borrow().frame_consumer.received.is_empty());
}
