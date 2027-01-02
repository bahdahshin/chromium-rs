// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of the `components-download-s2` slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/download/database/download_namespace.{h,cc}`
//! - `components/download/internal/background_service/scheduler/device_status.{h,cc}`
//! - `components/download/internal/background_service/startup_status.{h,cc}`
//! - `components/download/network/network_status_listener.{h,cc}`
//! - `components/download/public/background_service/download_metadata.{h,cc}`
//! - `components/download/public/common/download_save_info.{h,cc}`
//! - `components/download/public/common/rate_estimator.h` and
//!   `components/download/internal/common/rate_estimator.cc`
//! - `components/download/public/common/download_task_runner.h`, with the
//!   bodies of `components/download/internal/common/download_task_runner.cc`:
//!   [`download_task_runner`]
//! - `components/image_fetcher/core/cache/image_store_types.h`
//! - `components/image_fetcher/core/image_fetcher_metrics_reporter.{h,cc}`
//! - `components/language_detection/core/background_file.{h,cc}`:
//!   [`background_file`], on the stand-in [`base_file`]
//! - `components/language_detection/core/browser/language_detection_model_provider.{h,cc}`:
//!   [`language_detection_model_provider`]
//! - `components/pwg_encoder/bitmap_image.{h,cc}`, `pwg_encoder.{h,cc}`
//! - `components/exo/wayland/wayland_positioner.{h,cc}`
//! - `components/security_state/core/security_state.{h,cc}`: [`security_state`]
//!
//! ## Not ported
//!
//! - The Windows side of `download_task_runner.cc`, which runs the download
//!   code on a COM single-threaded apartment. The Linux side is ported: its
//!   runner is a [`download_task_runner::WorkerSequence`].
//! - The `LOG` calls of `background_file.cc` and
//!   `language_detection_model_provider.cc`, and the sequence checks
//!   (`DCHECK_CALLED_ON_VALID_SEQUENCE`). The owner is enforced by the types:
//!   the owner queue is not `Send`.
//!
//! ## Tests not ported
//!
//! - `components/pwg_encoder/pwg_encoder_unittest.cc`, `PwgEncoderFuzzTest.EncodeDoesNotCrash`:
//!   ported as `encode_does_not_crash`, with a fixed sequence of inputs in place
//!   of the fuzzer's random ones.
//! - `components/exo/wayland/wayland_positioner_unittest.cc`,
//!   `components/image_fetcher/core/image_fetcher_metrics_reporter_unittest.cc`,
//!   `components/language_detection/core/background_file_unittest.cc`,
//!   `components/language_detection/core/browser/language_detection_model_provider_unittest.cc`,
//!   `components/security_state/core/security_state_unittest.cc`: all tests are
//!   ported. The sequence checks of the background file tests are not (see
//!   above).
//! - The language detection tests need a valid model file, which the C++ takes
//!   from `components/test/data/translate/valid_model.tflite`. That file is not
//!   in the source tree. The loader checks only that the file opens and is a
//!   regular file, so the tests write a file with some bytes in its place.
//! - The security state tests load the certificate `sha1_2016.pem`, which is
//!   not in the source tree. A fake certificate stands in for it: no check of
//!   the security level reads the certificate's contents.
//!
//! ## Constants that were not compared with a header
//!
//! - The `XDG_POSITIONER_*` constants of `wayland_positioner` are typed from the
//!   xdg-shell protocol. The protocol XML is not in the source tree, so they
//!   were not compared.
//!
//! ## Differences from the C++
//!
//! - `ImageFetcherMetricsReporter` takes the `Histograms` to record into as its
//!   first argument. The bucket layout of the C++ histograms is not recorded:
//!   `Histograms` keeps the raw samples.
//! - Time that the C++ reads from the clock (`TimeTicks::Now()`,
//!   `Time::Now()`) comes from `system_clock`, which reads the standard library.
//! - `RateEstimator::get_count_per_second` takes `&mut self`, because the C++
//!   const method clears the old buckets.
//! - `RateEstimator::with_buckets` panics on a bucket time under one second or
//!   zero buckets, where the C++ divides by them.
//! - `BitmapImage` zero-fills its pixels, where the C++ leaves them
//!   uninitialized.
//! - `NetworkStatusListenerBase` holds its observer weakly.
//! - Binary data is `Vec<u8>`: the PWG output, digests, image bytes, cache keys
//!   and header values.
//! - `background_file`: the owner of the file is a `RemotePoster` of a
//!   `TaskQueue`, given to the constructor, where the C++ uses the current
//!   default sequence. The background sequence is a
//!   [`download_task_runner::SequencedTaskRunner`], and the callbacks that pass
//!   between the two are `Send`. A file is read with `is_valid` and
//!   `duplicate`, not through a reference to it.
//! - `language_detection_model_provider`: the UMA boolean is recorded through
//!   the closure given to `new`, with the name [`language_detection_model_provider::WAS_LOADED_HISTOGRAM`].
//! - `base_file::File` holds a standard file. `FLAG_NO_FOLLOW` is `O_NOFOLLOW`
//!   on Linux only.
//! - `download_task_runner`: the lazily created download runner is a worker
//!   thread. `set_io_task_runner` takes a runner that is never null, so the
//!   `DCHECK` of the C++ is the type. `ScopedIOTaskRunnerForTesting` takes an
//!   `Option`, since the C++ accepts a null runner there.
//! - `security_state`: `SecurityLevel`, `ContentStatus`, `MaliciousContentStatus`
//!   and `SafetyTipStatus` are Rust enums with the C++ values. `get_security_level` takes the
//!   [`net_base_s6::is_potentially_trustworthy::TrustworthyDeps`] that the
//!   trustworthiness check needs, where the C++ reads the process allowlist.
//!   The Android side of the reader mode check is not compiled.
//!   `certificate` and `two_qwac` are `Option<Arc<dyn X509Certificate>>`.
//!   The DCHECKs of the C++ are `debug_assert!`.

pub mod background_file;
pub mod base_file;
pub mod bitmap_image;
pub mod device_status;
pub mod download_metadata;
pub mod download_namespace;
pub mod download_save_info;
pub mod download_task_runner;
pub mod image_fetcher_metrics_reporter;
pub mod image_store_types;
pub mod language_detection_model_provider;
pub mod network_status_listener;
pub mod pwg_encoder;
pub mod rate_estimator;
pub mod security_state;
pub mod startup_status;
pub mod system_clock;
pub mod wayland_positioner;
