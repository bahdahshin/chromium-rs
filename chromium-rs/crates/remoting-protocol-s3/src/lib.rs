// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `remoting/protocol`, `remoting/base`,
//! `remoting/proto` and `services/audio`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `remoting/protocol/socket_util.h` and `remoting/protocol/socket_util.cc` as
//!   [`socket_util`]
//! - `remoting/protocol/stream_packet_processor.h` as
//!   [`stream_packet_processor`]
//! - `remoting/protocol/stun_tcp_packet_processor.h` and
//!   `remoting/protocol/stun_tcp_packet_processor.cc` as
//!   [`stun_tcp_packet_processor`]
//! - `remoting/protocol/webrtc_audio_fifo_sink_adapter.h` and
//!   `remoting/protocol/webrtc_audio_fifo_sink_adapter.cc` as
//!   [`webrtc_audio_fifo_sink_adapter`]
//! - `remoting/protocol/webrtc_video_track_source.h` and
//!   `remoting/protocol/webrtc_video_track_source.cc` as
//!   [`webrtc_video_track_source`]
//! - `remoting/base/async_file_util.h` and `remoting/base/async_file_util.cc` as
//!   [`async_file_util`]. The thread pool is the trait
//!   [`async_file_util::TaskRunner`], which [`chromium_base::task::TaskQueue`]
//!   implements as one thread.
//! - `remoting/base/scoped_protobuf_http_request.h` and
//!   `remoting/base/scoped_protobuf_http_request.cc` as
//!   [`scoped_protobuf_http_request`]
//! - `remoting/base/security_key_socket_name.h` and
//!   `remoting/base/security_key_socket_name.cc` as [`security_key_socket_name`]
//! - `remoting/base/ssl_private_key_wrapper.h` and
//!   `remoting/base/ssl_private_key_wrapper.cc` as [`ssl_private_key_wrapper`]
//! - `remoting/proto/service_common.h` as [`service_common`]
//! - `remoting/proto/messaging_service.h` and
//!   `remoting/proto/messaging_service.cc` as [`messaging_service`]
//! - `remoting/proto/network_traversal_service.h` and
//!   `remoting/proto/network_traversal_service.cc` as
//!   [`network_traversal_service`]
//! - `remoting/proto/remote_support_service.h` and
//!   `remoting/proto/remote_support_service.cc` as [`remote_support_service`]
//! - `services/audio/crossfader.h` and `services/audio/crossfader.cc` as
//!   [`crossfader`]
//! - `services/audio/input_glitch_counter.h` and
//!   `services/audio/input_glitch_counter.cc` as [`input_glitch_counter`]
//! - `services/audio/local_muter.h` and `services/audio/local_muter.cc` as
//!   [`local_muter`]. The loopback coordinator and its group observer are the
//!   types of `services-device-s1`.
//! - `services/audio/processing_audio_fifo.h` and
//!   `services/audio/processing_audio_fifo.cc` as [`processing_audio_fifo`]. The
//!   realtime thread, the waitable event and the thread creation are traits
//!   ([`processing_audio_fifo::ProcessingPlatform`]), so tests can supply them.
//!
//! ## Not ported
//!
//! - The Mojo interface `network::mojom::SSLPrivateKey` of
//!   `ssl_private_key_wrapper.cc` is not used. The method
//!   [`ssl_private_key_wrapper::SslPrivateKeyWrapper::sign`] takes its place.
//! - The WebRTC notifier base class of `webrtc_video_track_source`
//!   (`webrtc::Notifier<VideoTrackSourceInterface>`) is not ported as a base
//!   class. Its observer list is omitted, and the sink list is kept.
//!
//! ## Tests not ported
//!
//! - `remoting/base/ssl_private_key_wrapper_unittest.cc`: its three tests are
//!   ported in [`ssl_private_key_wrapper`], without the Mojo pipe. The callback
//!   is called directly.
//! - `remoting/protocol/webrtc_audio_fifo_sink_adapter_unittest.cc`: its four
//!   tests are ported in [`webrtc_audio_fifo_sink_adapter`]. They use an
//!   in-memory FIFO instead of the IPC data pipe.
//! - `remoting/protocol/webrtc_video_track_source_unittest.cc`: its three tests
//!   are ported in [`webrtc_video_track_source`], with a fourth test for pending
//!   frames.
//! - `services/audio/crossfader_unittest.cc`: all of its tests are ported in
//!   [`crossfader`]. The death test is a `#[should_panic]` test.
//! - `services/audio/input_glitch_counter_unittest.cc`: all four tests are ported
//!   in [`input_glitch_counter`]. The histogram tester is the `Histograms` of
//!   `chromium-base`.
//! - `services/audio/local_muter_unittest.cc`: its three tests are ported in
//!   [`local_muter`].
//! - `services/audio/processing_audio_fifo_unittest.cc`: its twelve `TEST_F`
//!   tests are ported in [`processing_audio_fifo`]. The sine wave source of the
//!   C++ test is replaced by a test tone source.
//!
//! ## Differences from the C++
//!
//! - Functions that the C++ code treats as "not reached" (`NOTREACHED()`) on
//!   malformed input return `None` in [`stun_tcp_packet_processor`].
//! - The buffers that the C++ `scoped_refptr<IOBufferWithSize>` holds are
//!   `Rc<IOBufferWithSize>` here.
//! - `remoting/base/async_file_util` returns `std::io::Result` where the C++ code
//!   returns `base::FileErrorOr`. The file contents are bytes, not text.
//! - `base::ThreadPool::PostTaskAndReplyWithResult` and
//!   `SequencedTaskRunner::PostTaskAndReplyWithResult` are the trait
//!   [`async_file_util::TaskRunner`], which takes the pool or runner as a
//!   parameter, since the C++ code uses the global thread pool. With
//!   [`chromium_base::task::TaskQueue`], the blocking work runs on the thread of
//!   that queue, so it blocks the queue while it runs. `base::TaskTraits` is
//!   [`async_file_util::TaskTraits`], with two priorities.
//!   `WriteFileWithPermissionsAsync` does not report a failure of the final
//!   `close()`, because the standard library closes the file without reporting it.
//! - `write_important_file_and_ensure_parent_dir` does the steps of
//!   `base::ImportantFileWriter::WriteFileAtomically`, but does not record its
//!   histograms, does not register the directory with
//!   `ImportantFileWriterCleaner`, and does not retry the removal of a failed
//!   temporary file. The temporary file is named `<file name>.<hex>.tmp` in the
//!   same directory, not with the `mkstemp` template of the C++ code.
//! - `security_key_socket_name` reads `XDG_RUNTIME_DIR` through a parameter, and
//!   the override is per thread.
//! - `InputGlitchCounter` takes the histograms and a random source as arguments,
//!   where the C++ code uses the global histogram functions and
//!   `UnguessableToken::Create()`.
//! - `Crossfader::crossfade` takes its destination as `&mut`, so the aliasing
//!   cases of the C++ function are the methods `crossfade_into_from` and
//!   `crossfade_into_to`.
//! - The WebRTC types of `webrtc_audio_fifo_sink_adapter` are the traits
//!   [`webrtc_audio_fifo_sink_adapter::AudioTrack`] and
//!   [`webrtc_audio_fifo_sink_adapter::AudioTrackSink`]. A track holds its sinks
//!   weakly, so the adapter and the track do not own each other.
//! - `webrtc_video_track_source` uses the traits `WebrtcVideoFrame`,
//!   `VideoSinkInterface` and `VideoTrackSourceInterface` in place of the WebRTC
//!   types. `VideoFrame` of `remoting-protocol-s2` has no setter for the frame id
//!   or for the update rectangle, so [`webrtc_video_track_source::WebrtcVideoFrame`]
//!   has `set_id` and `set_update_rect`, and the frame type must supply them.
//!   `SourceState` values are not compared with the WebRTC enum values. The
//!   `Stats` type is a placeholder. Log and trace calls are not recorded. A
//!   pending frame is dropped, not sent, when the sink has been removed before
//!   the frame is sent.
//! - `processing_audio_fifo` does not hold `AudioBus` in its slots, because the
//!   bus owns a non-`Send` deleter. The samples are kept as `Vec<f32>` and copied
//!   into a bus on the processing thread. The `DCHECK` sequence checks are not
//!   possible, and the histogram bucket bounds are not applied.
//! - `local_muter` binds its receivers to a unit struct, so that the receivers
//!   do not form a reference cycle with the muter. The associated receivers are
//!   not distinguished from the ordinary ones in `ReceiverSet`.
//! - The proto structs have the C++ defaults. The C++ `std::variant` and
//!   `std::monostate` are Rust enums.

pub mod async_file_util;
pub mod crossfader;
pub mod input_glitch_counter;
pub mod local_muter;
pub mod messaging_service;
pub mod network_traversal_service;
pub mod processing_audio_fifo;
pub mod remote_support_service;
pub mod scoped_protobuf_http_request;
pub mod security_key_socket_name;
pub mod service_common;
pub mod socket_util;
pub mod ssl_private_key_wrapper;
pub mod stream_packet_processor;
pub mod stun_tcp_packet_processor;
pub mod webrtc_audio_fifo_sink_adapter;
pub mod webrtc_video_track_source;
