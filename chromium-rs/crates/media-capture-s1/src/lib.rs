// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/capture/video`, `media/webrtc`
//! and `media/capabilities`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/capabilities/bucket_utility.cc`: [`bucket_utility`].
//! - `media/capture/video/video_capture_buffer_handle.cc`:
//!   [`video_capture_buffer_handle`].
//! - `media/capture/video/video_capture_feedback.cc`:
//!   [`video_capture_feedback`].
//! - `media/webrtc/audio_delay_stats_reporter.cc`:
//!   [`audio_delay_stats_reporter`].
//! - `media/capture/video/chromeos/video_capture_features_chromeos.cc`:
//!   [`video_capture_features_chromeos`].
//! - `media/capture/video/chromeos/token_manager.cc`: [`token_manager`].
//!
//! - `media/capture/video/chromeos/mojo_service_manager_observer.h` and `.cc`:
//!   [`mojo_service_manager_observer`].
//! - `media/capture/video/chromeos/camera_hal_dispatcher_impl.h` and `.cc`:
//!   [`camera_hal_dispatcher_impl`]. The C++ unit test
//!   `camera_hal_dispatcher_impl_unittest.cc` is ported in its `tests` module,
//!   with fakes for the Mojo services.
//! - `media/audio/agc_audio_stream.h`: [`agc_audio_stream`].
//! - Mojom types that are not in the chromium-mojom crate (the cros-camera
//!   service, the camera client, the effects pipeline and the video capture
//!   device info monitor) are written as traits and types in [`camera_mojo`] and
//!   [`effects_pipeline`].
//!
//! ## Not ported
//!
//! - `SetInitialCameraEffectsOnProxyThread` and
//!   `SetCameraEffectsControllerCallback` are declared in
//!   `camera_hal_dispatcher_impl.h`, but have no definition in the `.cc`, so
//!   there is nothing to port.
//!
//! ## Differences from the C++
//!
//! - `base::CommandLine::ForCurrentProcess()` has no Rust counterpart here. The
//!   command line is a parameter of [`video_capture_features_chromeos::should_enable_auto_framing`].
//! - Histograms are recorded through a [`chromium_base::metrics::Histograms`]
//!   value passed to the constructor. Bucket ranges are not applied.
//! - `base::span` is a Rust slice. `VideoCaptureFeedbackCB` is an `Rc` of a
//!   `Fn`, not a `base::RepeatingCallback`.
//! - `TokenManager` takes the randomness and the system calls (group lookup,
//!   directories, `chown`, file creation) as a [`token_manager::TokenSystem`].
//!   An empty `UnguessableToken` is `None`. The C++ lock is not needed, since
//!   the methods take `&mut self`; share the manager with a `Mutex` if needed.
//!   The group lookup is repeated on each call, where the C++ caches it.
//!   Log messages are left out.
//! - `CameraClientType` is defined in [`token_manager`], since the mojom file
//!   is not in the crate set.
//! - Every accessor of [`video_capture_buffer_handle::NullHandle`] panics, as
//!   the C++ `NOTREACHED()` ends the process.
//! - `CameraHalDispatcherImpl` has a public constructor, and the singleton is
//!   [`camera_hal_dispatcher_impl::CameraHalDispatcherImpl::get_instance`],
//!   which takes the dependencies. The service names are supplied by the
//!   caller in [`camera_hal_dispatcher_impl::CameraServiceNames`], since the
//!   constants are in a header that is not in the source tree.
//! - The dispatcher thread is a `std::thread` running a `TaskQueue`. Replies to
//!   the callers are posted to the caller's `RemotePoster` when one is given.
//!   The Mojo calls are traits, so the dispatcher needs no Mojo runtime.
//! - `ObserverListThreadSafe` notifications are synchronous: the observers are
//!   called on the thread that makes the change, after every lock of the
//!   dispatcher is released, so an observer may call back into the dispatcher.
//!   The C++ class posts them to the sequence of each observer.
//!   `AddActiveClientObserver` adds the observer under the lock of the opened
//!   cameras, and tells it the active clients after that lock is released, so a
//!   change made in between can reach the observer before that list.
//! - The `CameraHalDispatcher` pipe. `ServiceProvider::Request` gives a handle
//!   from the handle table of the calling thread, so the pipe is taken and bound
//!   on that thread, not on the proxy thread. Its calls are delivered on the
//!   queue of the client's pipe, and they reach the dispatcher through a target
//!   that holds a `Weak` handle. `RegisterClientWithToken` replies on the proxy
//!   thread, since the pipe has no queue of its own here. `StopOnProxyThread`
//!   clears the pipes with a generation counter: a pipe bound before a stop
//!   serves no calls after it, and its ends are released when the thread ends.
//! - When the authentication fails, `AddClientObserverOnProxyThread` signals
//!   `added` too, so that a waiting `AddClientObserver` returns. The callback
//!   gets `-EPERM`.
//! - `AgcAudioStream` is a wrapper over an `AudioInputStream`. It does not
//!   implement that trait: the platform audio class calls
//!   [`agc_audio_stream::AgcAudioStream::start_agc`] and
//!   [`agc_audio_stream::AgcAudioStream::stop_agc`] itself. The volume timer is
//!   a delayed task on the `TaskQueue` passed to the constructor.
//! - `MojoServiceManagerObserver` holds its callbacks as `Fn` closures, and
//!   they run on the thread of the service manager events.

pub mod agc_audio_stream;
pub mod audio_delay_stats_reporter;
pub mod bucket_utility;
pub mod camera_hal_dispatcher_impl;
pub mod camera_mojo;
pub mod effects_pipeline;
pub mod mojo_service_manager_observer;
pub mod token_manager;
pub mod video_capture_buffer_handle;
pub mod video_capture_features_chromeos;
pub mod video_capture_feedback;
