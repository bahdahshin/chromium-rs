// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/device`, `services/network`,
//! `services/tracing`, `services/webnn` and `media/formats/hls`.
//!
//! ## State
//!
//! This crate has not been accepted, because the serial port is not ported,
//! and ten files were not compared with the C++ by the second reviewer.
//!
//! ## Files covered
//!
//! - `services/network/trust_tokens/pending_trust_token_store.h` and `.cc`:
//!   [`pending_trust_token_store`].
//! - `services/network/public/cpp/shared_http_cache_util.h` and `.cc`:
//!   [`shared_http_cache_util`].
//! - `services/tracing/public/cpp/tracing_features.h` and `.cc`:
//!   [`tracing_features`].
//! - `services/webnn/gpu_task_scheduler.h` and `.cc`: [`gpu_task_scheduler`].
//! - `services/device/generic_sensor/platform_sensor_fusion.h` and `.cc`:
//!   [`platform_sensor_fusion`]. Its traits are in [`platform_sensor`].
//! - `media/formats/hls/media_segment.h` and `.cc`: [`media_segment`].
//! - Not a C++ file of the slice: `orientation_util`, the linear acceleration
//!   and the absolute orientation fusion algorithms. They are the classes that
//!   `platform_sensor_fusion_unittest.cc` uses, and no crate has their `.cc`
//!   files, so they are ported here from the source tree.
//!
//! ## Not ported
//!
//! - `services/device/serial/serial_port_impl.h` and `.cc`: still to be ported.
//!   This is not an exclusion. The class is a mojo service: it watches data
//!   pipes, and its calls on `SerialIoHandler` are to be taken as traits. Its
//!   ten tests in `serial_port_impl_unittest.cc` are to be ported with fakes.
//!   Their rows in `PORTED.tsv` are `missing`, so the files do not count.
//! - The `TRACE_EVENT`, `DCHECK_IS_ON()` and `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   code of the C++ is not ported. The sequence checkers are replaced by the
//!   single-thread types of Rust.
//! - The Android branch of `tracing::ShouldSetupSystemTracing` (the debug
//!   Android build check). The Windows, Apple and Fuchsia sides are not ported.
//!
//! ## Tests not ported
//!
//! The tests of `serial_port_impl_unittest.cc` (`SerialPortImplTest`:
//! `WatcherClosedWhenPortClosed`, `PortClosedWhenWatcherClosed`, `FlushRead`,
//! `OpenFailure`, `GetControlSignalsFailure`, `SetControlSignalsFailure`,
//! `FlushWrite`, `Drain`, `Close` and `HandlerDestroyedOnThreadPoolWorker`)
//! test `SerialPortImpl`, which is not ported.
//!
//! All tests of `media_segment_unittest.cc`, `shared_http_cache_util_unittest.cc`,
//! `pending_trust_token_store_unittest.cc` and `platform_sensor_fusion_unittest.cc`
//! are ported, with the same names in snake case and the same expected values.
//! The 16 `TEST_P` tests of the fusion are functions with an `over_mojo`
//! parameter, and each runs with both of its values. `tracing_features` has no
//! unit test file in the C++ source tree. `gpu_task_scheduler` has none either,
//! so its six tests were written from the C++ `.cc` file: they check the
//! creation of the sequence, the skipped task after `destroy_sequence`, the
//! `destroy_sequence` in `Drop`, and the two `CHECK`s.
//!
//! ## Differences from the C++
//!
//! - `pending_trust_token_store`: `TrustTokenStore` operations take `&mut self`,
//!   so the store cannot be shared with an operation that is running. An
//!   operation that is passed to `execute_or_enqueue` while another one runs
//!   is queued, and it runs when the running operation returns, before the
//!   outermost call returns. The C++ runs it at once, in the middle of the
//!   running operation.
//! - `tracing_features`: the defaults are those of Linux. On ChromeOS and
//!   Fuchsia the C++ enables `kEnablePerfettoSystemTracing` by default. The
//!   `FeatureList` is passed as an `Option`: `None` is the C++ state where
//!   `base::FeatureList::GetInstance()` is null.
//! - `gpu_task_scheduler`: `gpu::Scheduler` is the trait `Scheduler`, and the
//!   owning `base::SingleThreadTaskRunner` is the trait `SingleThreadTaskRunner`.
//!   The C++ sequence checker is not ported. `get_task_runner` returns a clone
//!   of the runner, where the C++ returns a reference. The `WeakPtr` of the
//!   wrapped tasks is a `Weak` of a reference-counted token, which is replaced
//!   by `destroy_sequence`.
//! - `media_segment`: the objects are `Rc`, not `scoped_refptr`. The mutable
//!   parts of `EncryptionData` (the key and the security metadata) are in
//!   `RefCell`s. The constructor of `MediaSegment` takes a `MediaSegmentArgs`
//!   struct. `get_iv_str` returns the 16 IV bytes as `[u8; 16]`, where the C++
//!   returns a `std::string`. `get_plaintext_stream_source` takes the crypto
//!   library as the `Primitives` trait of `crypto-s1`, and returns the result
//!   as a slice. The plaintext is kept in the `mem` argument, as in the C++.
//! - `platform_sensor_fusion`: `PlatformSensor` and `PlatformSensorProvider`
//!   are traits. The base-class part of a sensor (clients, listening
//!   configurations, shared readings) is the trait `PlatformSensorBase`, which
//!   the tests implement in `fakes`. The posted tasks of the C++ run at once,
//!   on the one thread of the tests. The timestamp is measured from the first
//!   call in the process, where the C++ uses `TimeTicks`. The source readings
//!   reach the algorithms through the trait `FusionSources`, since the trait
//!   `PlatformSensorFusionAlgorithm` has no parameter for the fused sensor. The
//!   fusion holds the provider weakly, as the C++ `WeakPtr`. The
//!   `PlatformSensor` pointers of the clients are weak, and the `Drop` of the
//!   fused sensor removes it from its sources, as the C++ destructor does.
//!   `FakeProvider` keeps the sensors it makes in a typed list, so that the
//!   tests can reach the methods of `FakeSensor`.
//! - `shared_http_cache_util`: reads `ResourceRequest` from `services-network-s6`,
//!   and its flags from `net-base-s2`.

pub mod absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer;
pub mod gpu_task_scheduler;
pub mod linear_acceleration_fusion_algorithm_using_accelerometer;
pub mod media_segment;
pub mod orientation_util;
pub mod pending_trust_token_store;
pub mod platform_sensor;
pub mod platform_sensor_fusion;
pub mod shared_http_cache_util;
pub mod tracing_features;
