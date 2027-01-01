// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `media/capabilities`, `media/webrtc`,
//! `media/remoting`, `media/audio`, `media/capture`, `media/mojo` and
//! `media/base`, and `components/session_proto_db`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/capabilities/video_decode_stats_db_impl.h` and `.cc`:
//!   [`video_decode_stats_db_impl`]. The proto message is [`video_decode_stats_proto`].
//! - `media/webrtc/voice_isolation/passthrough_voice_isolation.h` and `.cc`:
//!   [`passthrough_voice_isolation`]. Its C++ tests are ported.
//! - `media/remoting/device_capability_checker.h` and `.cc`:
//!   [`device_capability_checker`]. Its C++ tests are ported.
//! - `media/audio/power_observer_helper.h` and `.cc`: [`power_observer_helper`].
//!   Its C++ tests are ported.
//! - `media/capture/mojom/image_capture_types.h` and `.cc`:
//!   [`image_capture_types`].
//! - `media/mojo/clients/mojo_media_log_service.h` and `.cc`:
//!   [`mojo_media_log_service`].
//! - `media/mojo/mojom/channel_layout_mojom_traits.h` and `.cc`:
//!   [`channel_layout_mojom_traits`]. Its C++ tests are ported.
//! - `media/mojo/mojom/speech_recognition_recognition_context_mojom_traits.h`
//!   and `.cc`: [`speech_recognition_recognition_context_mojom_traits`]. Its
//!   C++ tests are ported.
//! - `media/base/amplitude_peak_detector.h` and `.cc`:
//!   [`amplitude_peak_detector`]. Its C++ tests are ported.
//! - `media/base/serial_runner.h` and `.cc`: [`serial_runner`]. Its C++ tests
//!   are ported.
//! - `media/base/time_delta_interpolator.h` and `.cc`:
//!   [`time_delta_interpolator`]. Its C++ tests are ported.
//! - `media/capture/video/chromeos/jpeg_accelerator_provider.h` and `.cc`:
//!   [`jpeg_accelerator_provider`]. Its service manager and receiver set are
//!   traits, since no crate has the generated bindings of the JPEG encode
//!   accelerator interface. Its C++ class has no tests.
//! - `components/session_proto_db/session_proto_db.h`: [`session_proto_db`].
//!   Its C++ tests are ported.
//!
//! ## Not ported
//!
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` and the sequence checks are left out.
//!   The types are `Rc`-based and used on one thread.
//! - The `DVLOG`, `DLOG` and `LOG` messages are left out.
//! - The tracing category check of `AmplitudePeakDetector` is left out. Tracing
//!   is off unless a test turns it on.
//! - `PowerObserverHelper::TaskRunnerForTesting` is not ported: the helper keeps
//!   no task runner, since its notifications arrive on its own thread.
//!
//! ## Tests not ported
//!
//! The serialization round trips of the tests of
//! `media/mojo/mojom/channel_layout_mojom_traits_unittest.cc` (4 tests) and
//! `media/mojo/mojom/speech_recognition_recognition_context_mojom_traits_unittest.cc`
//! (6 tests) are not ported as round trips. They call the Mojo codec, which
//! `chromium-mojom` does not have. The reading rules that each test checks are
//! ported as functions of the two modules, with the same inputs and expected
//! values.
//!
//! All 14 `TEST_F` functions of
//! `media/capabilities/video_decode_stats_db_impl_unittest.cc` are ported in
//! [`video_decode_stats_db_impl`]'s `tests` module, and all 24 instances of the
//! tests of `media/base/amplitude_peak_detector_unittest.cc` are ported in
//! [`amplitude_peak_detector`]'s `tests` module. The 15 tests of
//! `components/session_proto_db/session_proto_db_unittest.cc` are ported in
//! [`session_proto_db`]'s `tests` module.
//!
//! ## Differences from the C++
//!
//! - The field trial parameters of `media::kMediaCapabilitiesWithParameters` are
//!   read from a [`chromium_base::feature::FeatureList`] that is passed to
//!   [`video_decode_stats_db_impl::VideoDecodeStatsDBImpl::create`]. The C++ reads
//!   the global field trials.
//! - `VideoDecodeStatsDBImpl::GetFieldTrialParams` returns the parameters that
//!   the class reads, since a `FeatureList` cannot list all of its parameters.
//! - The wall clock is passed in as a [`chromium_base::time::Clock`]. The C++ uses
//!   `base::DefaultClock`.
//! - The default write time of the stats, 2019-02-01 12:00, is parsed as UTC.
//!   The C++ parses it in the local time zone.
//! - The proto message `DecodeStatsProto` is written out in
//!   [`video_decode_stats_proto`], since no crate has the generated class.
//! - `PowerObserverHelper` runs its callbacks on the thread that receives the
//!   notification. The C++ posts them to its task runner when they come from
//!   another thread.
//! - [`channel_layout_mojom_traits`] and
//!   [`speech_recognition_recognition_context_mojom_traits`] are plain functions,
//!   and no bytes are serialized. The reading rules are tested.
//! - [`mojo_media_log_service::MojoMediaLogService`] drops a record whose native
//!   value is missing. The C++ never receives such a record.
//! - [`session_proto_db::SessionProtoDB`] is generic over a type that has a key,
//!   through the [`session_proto_db::ProtoKey`] trait, since the C++ calls
//!   `key()` on the proto. The `KeyedService` base class is not ported, and the
//!   `fill_cache` read option is not passed, since the proto database trait has
//!   no such option. A `None` list of updates means an empty list. The
//!   histograms are passed in instead of being taken from the global registry.
//! - [`jpeg_accelerator_provider::JpegAcceleratorProviderImpl`] takes the service
//!   name as a parameter, since the name's header is not in the source tree. Its
//!   sequence `CHECK`s are left out.
//! - [`serial_runner::SerialRunner`] is returned as a `Box`, and its bound
//!   functions are stored in a [`serial_runner::Queue`] of boxed closures.
//! - [`amplitude_peak_detector::AmplitudePeakDetector`] uses a `Mutex` for its
//!   lock, and the callback must be `Send`.

pub mod amplitude_peak_detector;
pub mod channel_layout_mojom_traits;
pub mod device_capability_checker;
pub mod image_capture_types;
pub mod jpeg_accelerator_provider;
pub mod mojo_media_log_service;
pub mod passthrough_voice_isolation;
pub mod power_observer_helper;
pub mod serial_runner;
pub mod session_proto_db;
pub mod speech_recognition_recognition_context_mojom_traits;
pub mod time_delta_interpolator;
pub mod video_decode_stats_db_impl;
pub mod video_decode_stats_proto;
