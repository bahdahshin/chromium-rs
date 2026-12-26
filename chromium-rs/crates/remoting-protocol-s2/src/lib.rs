// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the second slice of Chromium's `remoting/protocol`: the files
//! that are not in `remoting-protocol-s1`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Covered C++ files
//!
//! - `remoting/protocol/audio_stub.h`: [`audio_stub`].
//! - `remoting/protocol/webrtc_event_log_data.{h,cc}`: [`webrtc_event_log_data`].
//! - `remoting/protocol/client_authentication_config.{h,cc}`:
//!   [`client_authentication_config`].
//! - `remoting/protocol/connection_to_host.{h,cc}`: [`connection_to_host`].
//! - `remoting/protocol/desktop_capturer_proxy.{h,cc}`: [`desktop_capturer_proxy`].
//! - `remoting/protocol/frame_stats.{h,cc}`: [`frame_stats`].
//! - `remoting/protocol/sdp_message.{h,cc}`: [`sdp_message`].
//! - `remoting/protocol/session_plugin.h`: [`session_plugin`].
//! - `remoting/protocol/video_channel_state_observer.h`:
//!   [`video_channel_state_observer`].
//! - `remoting/protocol/video_renderer.h`: [`video_renderer`].
//! - `remoting/protocol/video_stats_stub.h`: [`video_stats_stub`].
//! - `remoting/protocol/video_stream_event_router.{h,cc}`:
//!   [`video_stream_event_router`].
//! - `remoting/protocol/webrtc_audio_module.{h,cc}`: [`webrtc_audio_module`].
//! - `remoting/protocol/webrtc_video_frame_adapter.{h,cc}`:
//!   [`webrtc_video_frame_adapter`].
//!
//! ## Not ported
//!
//! - WebRTC itself. `webrtc::AudioDeviceModule`, `webrtc::AudioTransport`,
//!   `webrtc::VideoFrame`, `webrtc::VideoFrameBuffer`,
//!   `webrtc::EncodedImageCallback::Result`, `webrtc::SdpVideoFormat`,
//!   `webrtc::DesktopCapturer::Callback` and the `webrtc::DesktopCapturerId`
//!   constant are local traits or stand-ins. The stand-ins use the fields and
//!   methods that these files use, and their values were typed from memory of
//!   the WebRTC sources, because WebRTC headers are not in the source tree.
//! - `remoting/protocol/webrtc_audio_module.h`, the `WEBRTC_IOS` methods
//!   `GetPlayoutAudioParameters` and `GetRecordAudioParameters`: other system
//!   (Apple) only.
//! - `remoting/protocol/webrtc_video_frame_adapter.cc`, `ToI420()`: the C++
//!   calls `NOTIMPLEMENTED()` and returns null. The port returns `None`, and
//!   the log is not ported.
//! - The `LOG`, `DCHECK` and `NOTIMPLEMENTED` statements of all files, which
//!   are not ported. A `DCHECK` is a `debug_assert!`, and a `CHECK` is an
//!   `assert!` with a `# Panics` section.
//! - `remoting/protocol/connection_to_host.h`: the threads. The C++ `Connect`
//!   and the stubs are called on the main thread.
//! - `remoting/protocol/client_authentication_config.h`: the callbacks are
//!   `Rc<dyn Fn>` and are not `Send`.
//! - `remoting/protocol/session_plugin.h`: `remoting::Attachment`
//!   (not in the source tree), which is the associated type `Attachment`.
//! - `remoting/protocol/video_renderer.h`: `ClientContext`, `VideoStub` and
//!   `FrameConsumer` (their own files are not ported here). They are associated
//!   types of [`video_renderer::VideoRenderer`].
//! - `remoting/protocol/connection_to_host.h`: `TransportContext` (not in the
//!   source tree) is an associated type of [`connection_to_host::ConnectionToHost`].
//!
//! ## Tests not ported
//!
//! All 24 `TEST` and `TEST_F` cases of the five unit test files are ported:
//! `desktop_capturer_proxy_unittest.cc` (1), `frame_stats_unittest.cc` (1),
//! `sdp_message_unittest.cc` (13), `webrtc_event_log_data_unittest.cc` (5) and
//! `webrtc_video_frame_adapter_unittest.cc` (4). Some are changed as follows.
//!
//! - `DesktopCapturerProxyTest.PropagatesLastFrameTraceIdAcrossThreads` runs
//!   on one thread with two task queues that are pumped by the test. The
//!   runners are not threads, since the ported callbacks are not `Send`. The
//!   test checks the same trace IDs in the same order.
//! - `WebrtcEventLogDataTest.MultiThreadedAccess` uses `std::thread` in place of
//!   the thread pool, with the same ten writers.
//! - `WebrtcVideoFrameAdapter` tests use a local frame in place of
//!   `webrtc::BasicDesktopFrame`, and compare the frame by address.
//!
//! ## Differences from the C++
//!
//! - Shared objects are `Rc<RefCell<_>>` and `Weak`, and the callbacks are
//!   `Box<dyn FnOnce>` or `Rc<dyn Fn>`. Thread-affine pointers that the caller
//!   keeps alive become `Weak` pointers, which are `None` when they are null.
//! - `DesktopCapturerProxy` takes the caller's task runner in its constructor.
//!   The C++ code takes the current default runner in `Start`. The proxy can
//!   be a plain value, and `get_weak_ptr` returns a `Weak` to the shared state.
//! - The trace ID of a frame delivered by the capturer during a call is read
//!   when that call returns, not inside the callback. The capturer is mutably
//!   borrowed during its call, so the callback cannot reach it. A frame
//!   delivered on the capturer's own schedule is read on the capture runner.
//!   The IDs agree for capturers that do not start another capture before the
//!   call returns, as the tests do. A capturer that does is not handled.
//! - `DesktopCapturerProxy::set_capturer` with a null capturer is ignored. The
//!   C++ code logs `DFATAL` and does the same.
//! - [`frame_stats::HostFrameStats::from_frame_stats_message`] does not read the
//!   codec, the profile and the encoded rectangle, as in C++.
//! - [`sdp_message::SdpMessage`] has `to_sdp_string` in place of `ToString`,
//!   since an inherent `to_string` is refused by Clippy.
//! - `WebrtcAudioModule` is shared with `Rc`. Its methods take `&self`, and
//!   its state is in a `Mutex` (the C++ `lock_`) or a `RefCell`. Each
//!   `NOTREACHED()` method returns -1 after a debug assertion, where the C++
//!   function has no return after `NOTREACHED()`.
//! - The time of `base::TimeTicks::Now()` comes from a monotonic clock that
//!   starts one second after the first call. The C++ clock is the system clock.
//! - `WebrtcVideoFrameAdapter::ToI420` returns `None`, and
//!   [`webrtc_video_frame_adapter::I420BufferInterface`] has no values.
//! - [`video_stream_event_router::VideoStreamEventRouter::get_weak_ptr`] takes
//!   the router inside an `Rc<RefCell<_>>`, since a weak pointer needs one.
//!   `on_encoded_frame_sent` calls the observer while the router is borrowed,
//!   so an observer that changes the router through its `RefCell` panics.

pub mod audio_stub;
pub mod client_authentication_config;
pub mod connection_to_host;
pub mod desktop_capturer_proxy;
pub mod frame_stats;
pub mod sdp_message;
pub mod session_plugin;
pub mod video_channel_state_observer;
pub mod video_renderer;
pub mod video_stats_stub;
pub mod video_stream_event_router;
pub mod webrtc_audio_module;
pub mod webrtc_event_log_data;
pub mod webrtc_video_frame_adapter;

use chromium_base::time::{TimeDelta, TimeTicks};

/// `base::TimeTicks::Now()`: a monotonic time. The origin is one second after
/// the first call, so that no time is null.
pub(crate) fn time_ticks_now() -> TimeTicks {
    use std::sync::OnceLock;
    use std::time::Instant;

    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = ORIGIN.get_or_init(Instant::now);
    let elapsed = i64::try_from(origin.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_secs(1) + TimeDelta::from_micros(elapsed))
}

/// Test helpers shared by the test modules of this crate.
#[cfg(test)]
pub(crate) mod test_support {
    use chromium_mojom::remoting::host::mojom::webrtc_types::DesktopSize;
    use remoting_codec_s1::desktop_frame::{DesktopFrame, FourCc, BYTES_PER_PIXEL, FOURCC_ARGB};
    use remoting_codec_s1::desktop_region::DesktopRegion;

    /// A frame that owns its pixels, as `webrtc::BasicDesktopFrame` does.
    pub struct BasicDesktopFrame {
        size: DesktopSize,
        stride: i32,
        data: Vec<u8>,
        updated_region: DesktopRegion,
    }

    impl BasicDesktopFrame {
        /// A black frame of `size`, with an empty updated region.
        pub fn new(size: DesktopSize) -> Self {
            let stride = size.width * BYTES_PER_PIXEL;
            let len =
                usize::try_from(stride).unwrap_or(0) * usize::try_from(size.height).unwrap_or(0);
            Self {
                size,
                stride,
                data: vec![0; len],
                updated_region: DesktopRegion::new(),
            }
        }

        /// `mutable_updated_region()`.
        pub fn mutable_updated_region(&mut self) -> &mut DesktopRegion {
            &mut self.updated_region
        }
    }

    impl DesktopFrame for BasicDesktopFrame {
        fn size(&self) -> DesktopSize {
            DesktopSize {
                width: self.size.width,
                height: self.size.height,
            }
        }

        fn stride(&self) -> i32 {
            self.stride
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

    /// The size of a frame in the tests.
    pub fn size(width: i32, height: i32) -> DesktopSize {
        DesktopSize { width, height }
    }
}
