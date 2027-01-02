// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of Chromium's `media/audio`, `cc` and `media/mojo` files.
//!
//! ## State
//!
//! This crate has not been accepted, because the decrypting renderer is not
//! ported, and many files have not been compared with the C++.
//!
//! ## Ported
//!
//! - `cc/tiles/mipmap_util.h` and `cc/tiles/mipmap_util.cc`: module `mipmap_util`.
//! - `cc/paint/clear_for_opaque_raster.h` and `.cc`: module `clear_for_opaque_raster`.
//! - `cc/slim/damage_data.h` and `.cc`: module `damage_data`.
//! - `cc/slim/filter.h` and `.cc`: module `filter`.
//! - `cc/metrics/shared_metrics_buffer.h`: module `shared_metrics_buffer`.
//! - `cc/mojom/browser_controls_state_mojom_traits.h`: module
//!   `browser_controls_state_mojom_traits`.
//! - `media/audio/alive_checker.h` and `.cc`: module `alive_checker`.
//! - `media/audio/audio_input_stream_data_interceptor.h` and `.cc`: module
//!   `audio_input_stream_data_interceptor`.
//! - `media/audio/reconfigurable_audio_bus_pool.h` and `.cc`: module
//!   `reconfigurable_audio_bus_pool`.
//! - `media/mojo/mojom/overlay_info_mojom_traits.h` and `.cc`: module
//!   `overlay_info_mojom_traits`.
//! - `media/mojo/mojom/video_color_space_mojom_traits.h`: module
//!   `video_color_space_mojom_traits`.
//! - `media/mojo/services/mojo_video_encoder_metrics_provider_service.h` and
//!   `.cc`: module `mojo_video_encoder_metrics_provider_service`.
//! - `media/video/alpha_video_encoder_wrapper.h` and `.cc`: module
//!   `alpha_video_encoder_wrapper`.
//!
//! ## Not ported
//!
//! - `media/renderers/decrypting_renderer.h` and `.cc`. The Rust `Renderer`
//!   trait takes a `MediaResource` with an associated `Stream` type, and
//!   `DecryptingMediaResource` in `media-filters-s7` is a different struct
//!   built on `SharedStreams` and `DecryptorSource`. It does not implement
//!   `MediaResource`, so the renderer cannot hand it to the wrapped renderer.
//! - `media/mojo/mojom/video_aspect_ratio_mojom_traits.h`: `VideoAspectRatio`
//!   in `media-base-s3` has private fields, and no accessors or constructor
//!   from its parts. The traits need them, and that crate is outside this
//!   slice.
//!
//! ## Tests not ported
//!
//! - `media/video/alpha_video_encoder_wrapper_unittest.cc`, `EncodeAndDecode`:
//!   it needs the real VP8/VP9 encoders and decoders, which this port does
//!   not have. The other tests use fake encoders.
//! - `media/audio/alive_checker_unittest.cc`,
//!   `NotifyAliveWhileTaskRunnerBlockedPreventsDeadDetection`: it blocks the
//!   checker's thread with a real sleep. The checks run on a single-threaded
//!   `TaskQueue` here, which cannot block its own timer.
//! - `media/mojo/mojom/overlay_info_mojom_traits_unittest.cc`: the two
//!   serialization tests are round trips through `to_mojom` and `from_mojom`.
//!   The mojo pipe itself is not exercised.
//! - `cc/metrics/shared_metrics_buffer.h` has no C++ unit test. The port has
//!   its own two tests.
//!
//! ## Differences from the C++
//!
//! - `MipMapUtil` is a unit struct whose functions are associated functions.
//! - `ScaleAxisToMipLevel` limits the shift to 31 bits when the mip level is
//!   32 or more. The C++ `DCHECK_LT(mip_level, 32)` is a `debug_assert!`.
//! - `Filter::tile_mode` panics when the filter has no tile mode, as the C++
//!   `std::optional::value` does.
//! - `AliveChecker` runs its timer as a chain of delayed tasks on the
//!   `TaskQueue` it is given, and it cancels them on drop. The power monitor
//!   is passed in, because this port has no global `PowerMonitor`.
//! - `AudioInputStreamDataInterceptor` owns its stream and holds its client as
//!   `Rc<RefCell<dyn AudioInputCallback>>`. `close` drops the stream, where the
//!   C++ `Close` deletes the object.
//! - `ReconfigurableAudioBusPoolImpl` with a zero buffer duration allocates one
//!   bus, where the C++ has a `CHECK`.
//! - `AlphaVideoEncoderWrapper::new` takes the task queue. The C++ uses the
//!   current sequence. A frame that cannot be wrapped returns
//!   `kEncoderFailedEncode`.
//! - `SharedMetricsBuffer` takes its seqlock through the `OneWriterSeqLock`
//!   trait, because no crate has the `device/base/synchronization` seqlock.
//! - `MojoVideoEncoderMetricsProviderService::create` returns a `Receiver`
//!   instead of binding a `mojo::Receiver`. Bad messages return
//!   `Err(BadMessage)` instead of calling `ReportBadMessage`. The metrics
//!   histograms are passed in as `Histograms`.
//! - The browser controls mojom enum is a local `MojomBrowserControlsState`,
//!   because `chromium-mojom` does not generate `cc::mojom::BrowserControlsState`.
//!   Its values are those of `cc/mojom/browser_controls_state.mojom`.

pub mod alive_checker;
pub mod alpha_video_encoder_wrapper;
pub mod audio_input_stream_data_interceptor;
pub mod browser_controls_state_mojom_traits;
pub mod clear_for_opaque_raster;
pub mod damage_data;
pub mod filter;
pub mod mipmap_util;
pub mod mojo_video_encoder_metrics_provider_service;
pub mod overlay_info_mojom_traits;
pub mod reconfigurable_audio_bus_pool;
pub mod shared_metrics_buffer;
pub mod video_color_space_mojom_traits;
