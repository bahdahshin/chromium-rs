// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files in `media/base` and other parts of `media` (slice
//! `media-base-s11`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `media/base/audio_processing.h` and `.cc`: [`audio_processing`], with
//!   `AudioProcessingSettings`.
//! - `media/base/cdm_key_information.h` and `.cc`: [`cdm_key_information`],
//!   with `CdmKeyInformation` and `KeyStatus`.
//! - `media/base/cdm_promise.h` and `.cc`: [`cdm_promise`], with the traits
//!   `CdmPromise` and `CdmPromiseTemplate`, `CdmPromiseState` and
//!   `DoNothingCdmPromise`.
//! - `media/base/cdm_promise_adapter.h` and `.cc`: [`cdm_promise_adapter`],
//!   with `CdmPromiseAdapter`.
//! - `media/base/content_decryption_module.h` and `.cc`:
//!   [`content_decryption_module`], with the trait `ContentDecryptionModule`.
//! - `media/base/sample_rates.h` and `.cc`: [`sample_rates`], with
//!   `AudioSampleRate` and `to_audio_sample_rate`.
//! - `media/base/scoped_async_trace.h` and `.cc`: [`scoped_async_trace`], with
//!   `TypedScopedAsyncTrace` and `ScopedAsyncTrace`.
//! - `media/base/watch_time_keys.h` and `.cc`: [`watch_time_keys`], with
//!   `WatchTimeKey` and the UMA names.
//! - `media/mojo/services/playback_events_recorder.h` and `.cc`:
//!   [`playback_events_recorder`], with `PlaybackEventsRecorder`.
//! - `media/gpu/chromeos/fourcc.h` and `.cc`: [`fourcc`], with `Fourcc`,
//!   `compose_fourcc` and the V4L2 and VA-API conversions.
//!
//! ## Not ported
//!
//! - The `TRACE_EVENT` output itself. The trace calls go to a [`trace::TraceSink`]
//!   that the caller may set; without one every category is disabled.
//! - `DVLOG` and `LOG` messages of these files are not written.
//! - The thread of `ContentDecryptionModule::DeleteOnCorrectThread`: the CDM is
//!   freed on the thread that releases its last `Rc`.
//! - `CdmPromiseAdapter`'s thread checker: the adapter is not `Send`, so it
//!   stays on one thread by the type system.
//! - `base::RecordAction`, `RecordComputedActionSince` and the task runner of
//!   `base/metrics/user_metrics`: only what the files call is in
//!   [`user_metrics`].
//! - The `operator<<` for logging of `CdmKeyInformation` and `KeyStatus` is the
//!   `Display` implementation.
//!
//! ## Tests not ported
//!
//! - `fourcc_unittest.cc`: all tests are ported. The VA-API tests use the codes
//!   of `va/va.h`, which is not in the source tree. The codes are the `VA_FOURCC`
//!   macro of the names of the formats, and they are not compared with the
//!   header.
//! - `playback_events_recorder_test.cc`: all tests are ported. The test uses the
//!   mock clock of [`chromium_base::time::TestClock`] in place of
//!   `TaskEnvironment`.
//!
//! The other files of the slice have no unit tests in the source tree. Their
//! tests are written here from the C++ code, with expected values derived by
//! reading it.
//!
//! ## Differences from the C++
//!
//! - `base::TimeTicks::Now()` is the clock of the recorder. The default recorder
//!   reads a process-wide origin; tests pass a clock with [`PlaybackEventsRecorder::with_clock`].
//! - The user action callbacks are kept per thread, and an action is delivered
//!   on the thread that records it. The C++ posts it to the task runner.
//! - The `CHECK` on the buffering state in `OnBuffering` has
//!   `NotFatalUntil::M163`, so it does not stop the process. The port does not
//!   check it either, and handles the call as the C++ code does.
//! - `OnError` of the recorder records the code of the status only when the
//!   status has one of the known codes. The status does not give the raw number
//!   of an unknown code, so such an error is not recorded.
//! - `CdmPromiseAdapter` ids are counted per thread, not per process. The map is
//!   a `BTreeMap`, so `clear` rejects the promises in id order.
//! - `ContentDecryptionModule` methods take `&self`, and `get_cdm_context`
//!   returns `Rc<RefCell<dyn CdmContext>>`, since the CDM is shared by `Rc`.
//! - `MaybeHdcpVersionFromString` takes bytes, which need not be UTF-8.
//! - `ToAudioSampleRate` returns an `Option`. The C++ output parameter is not
//!   written when the rate is unexpected.
//! - The V4L2 and VA-API conversions of `Fourcc` are both ported, whatever the
//!   build flags. The VA-API codes are a parameter, as noted above.
//! - `Fourcc::ToVideoPixelFormat` and `FromVideoPixelFormat` with the values that
//!   the C++ code reaches with `NOTREACHED()` panic, with a `# Panics` note.
//! - `AudioProcessingSettings::voice_isolation` is a field in every build. It is
//!   compared and printed only when `CHROME_WIDE_ECHO_CANCELLATION` is on, which
//!   is read from `media-base-s2`.

pub mod audio_processing;
pub mod cdm_key_information;
pub mod cdm_promise;
pub mod cdm_promise_adapter;
pub mod content_decryption_module;
pub mod fourcc;
pub mod playback_events_recorder;
pub mod sample_rates;
pub mod scoped_async_trace;
pub mod self_owned;
pub mod trace;
pub mod user_metrics;
pub mod watch_time_keys;
