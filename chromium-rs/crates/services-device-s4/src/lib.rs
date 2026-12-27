// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/device`, `services/network`,
//! `services/tracing`, `services/webnn` and `media/formats/hls`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `services/device/serial/serial_port_impl.h` and `.cc`:
//!   [`serial_port_impl`]. Its traits are the watcher and the data pipe ends,
//!   and the mojo runtime that supplies them.
//! - Not a C++ file of the slice: `orientation_util`, the linear acceleration
//!   and the absolute orientation fusion algorithms. They are the classes that
//!   `platform_sensor_fusion_unittest.cc` uses, and no crate has their `.cc`
//!   files, so they are ported here from the source tree.
//!
//! ## Not ported
//!
//! - The mojo runtime of `serial_port_impl`: the watcher (`mojo::SimpleWatcher`)
//!   and the task queue of the receiver's pipes are the trait
//!   [`serial_port_impl::PortRuntime`]. No runtime is in this crate, so no
//!   production watcher exists here, and a port can only be opened with one
//!   that the caller supplies. The pipe ends of `chromium-mojom` are adapted by
//!   [`serial_port_impl::ConsumerPipe`] and [`serial_port_impl::ProducerPipe`].
//! - The Windows part of the `SerialPortImpl` destructor, which keeps the
//!   pipes alive until the overlapped I/O completes (`KeepAliveUntil...`).
//! - The `TRACE_EVENT`, `DCHECK_IS_ON()` and `DCHECK_CALLED_ON_VALID_SEQUENCE`
//!   code of the C++ is not ported. The sequence checkers are replaced by the
//!   single-thread types of Rust.
//! - The Android branch of `tracing::ShouldSetupSystemTracing` (the debug
//!   Android build check). The Windows, Apple and Fuchsia sides are not ported.
//!
//! ## Tests not ported
//!
//! All ten tests of `serial_port_impl_unittest.cc` (`SerialPortImplTest`) are
//! ported as `watcher_closed_when_port_closed`, `port_closed_when_watcher_closed`,
//! `flush_read`, `open_failure`, `get_control_signals_failure`,
//! `set_control_signals_failure`, `flush_write`, `drain`, `close` and
//! `handler_destroyed_on_thread_pool_worker`. They use the `chromium-mojom`
//! data pipes, and fake watchers that the test fires where the C++ watcher
//! would run its callback. Two points differ:
//! - `handler_destroyed_on_thread_pool_worker` does not run the handler's
//!   destruction on a pool worker. This is a documented necessity: the
//!   `SerialIoHandler` of `services-on-device-model-s2` is built as an `Rc`
//!   and holds `Rc`s, so it is not `Send`, and the compiler does not allow it
//!   to move to a worker. The test checks, on the test thread, that the
//!   handler is released when the port closes and that its file is handed to
//!   the operating system to close. The thread part is not checked.
//! - The fake handler does not override `Open`, as the C++ fake does. The
//!   base-class `Open` runs `ConfigurePortImpl` after the file opens, and the
//!   fake answers that it succeeded, where the C++ fake fails the test if that
//!   method is reached.
//!
//! All tests of `media_segment_unittest.cc`, `shared_http_cache_util_unittest.cc`,
//! `pending_trust_token_store_unittest.cc` and `platform_sensor_fusion_unittest.cc`
//! are ported, with the same names in snake case and the same expected values.
//! The 16 `TEST_P` tests of the fusion are functions with an `over_mojo`
//! parameter, and each runs with both of its values. `tracing_features` has no
//! unit test file in the C++ source tree. `gpu_task_scheduler` has none either,
//! so its six tests were written from the C++ `.cc` file: they check the
//! creation of the sequence, the skipped task after `destroy_sequence`, the
//! `destroy_sequence` in `Drop`, the no-op `destroy_sequence` without a
//! sequence, and the `CHECK` that a task needs a sequence.
//!
//! ## Differences from the C++
//!
//! - `pending_trust_token_store`: `TrustTokenStore` operations take `&mut self`,
//!   so the store cannot be shared with an operation that is running. An
//!   operation that is passed to `execute_or_enqueue` while another one runs
//!   is queued, and it runs when the running operation returns, before the
//!   outermost call returns. The C++ runs it at once, in the middle of the
//!   running operation.
//! - `tracing_features`: the C++ chooses the default of
//!   `kEnablePerfettoSystemTracing` at build time, enabled on ChromeOS and
//!   Fuchsia. Rust has no such build condition, so the caller gives the build
//!   to [`tracing_features::enable_perfetto_system_tracing`]. The
//!   `FeatureList` is passed as an `Option`: `None` is the C++ state where
//!   `base::FeatureList::GetInstance()` is null. The Android and CastOS
//!   default of `kTracingServiceInProcess` and of the browser shared memory is
//!   not used, since those are other systems.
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
//! - `serial_port_impl`: the port holds a strong reference to itself, which
//!   `delete this` stands for. The reference is cleared on close, on a failed
//!   open, on a bad message and on the disconnect of the receiver or the
//!   watcher. The receiver's target holds the port weakly, so that there is no
//!   cycle. The handler is `SerialIoHandler` from `services-on-device-model-s2`,
//!   and its callbacks hold the port weakly, as the C++ `WeakPtr`s do. The
//!   optional remotes are `Option`s (see the module). The data pipe ends are
//!   two-phase through the traits [`serial_port_impl::DataPipeReader`] and
//!   [`serial_port_impl::DataPipeWriter`]. `ProducerPipe` keeps the bytes that
//!   the pipe did not take, and writes them before the next buffer.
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
pub mod serial_port_impl;
pub mod shared_http_cache_util;
pub mod tracing_features;
