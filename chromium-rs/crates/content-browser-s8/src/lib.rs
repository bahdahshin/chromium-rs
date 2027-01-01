// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of slice `content-browser-s8`: parts of
//! `content/browser`, `content/child`, `content/renderer` and `cc`.
//!
//! ## State
//!
//! This crate has not been accepted, because the signing of web tokens and of
//! HTTP messages is not ported, and some of its files have not been compared
//! with the C++.
//!
//! ## C++ files covered
//!
//! - `content/browser/navigation_transitions/physics_model.h` and `.cc`
//! - `content/browser/sms/sms_queue.h` and `.cc`
//! - `content/browser/service_worker/service_worker_synthetic_response_data_pipe_connector.h`
//!   and `.cc`, with its unit test (in `service_worker_synthetic_response_data_pipe_connector`)
//! - `content/browser/web_contents/web_contents_view.h`: the interface. The
//!   Apple-only `CloseTabAfterEventTrackingIfNeeded` is not ported.
//! - `content/renderer/client_navigation_throttler.h` and `.cc`
//! - `content/child/host_receiver_batcher.h` and `.cc`
//! - `cc/input/browser_controls_offset_manager_client.h`, with the data type of
//!   `cc/input/browser_controls_snap_hint.h` (in [`browser_controls_snap_hint`])
//! - `cc/input/scroll_velocity_tracker.h` and `.cc`
//! - `cc/trees/layer_tree_frame_sink_client.h`, with the part of
//!   `cc/trees/managed_memory_policy.h` that it takes (in [`managed_memory_policy`])
//! - `cc/raster/synchronous_task_graph_runner.h` and `.cc`
//!
//! ## Not ported
//!
//! - `content/browser/webid/delegation/jwt_signer.h` and `.cc`. It needs the
//!   key types of `crypto::keypair` and `crypto::sign`, the `Jwk` class of
//!   `sd_jwt.h`, and the signature conversion of `crypto/ecdsa_utils.h`. No
//!   crate has them, and no real cryptography is written here.
//! - `content/browser/webid/delegation/http_message_signature.h` and `.cc`,
//!   which use the signer of `jwt_signer`.
//!
//! ## Tests not ported
//!
//! - `content/browser/service_worker/service_worker_synthetic_response_data_pipe_connector_unittest.cc`
//!   is ported: its 7 tests, with a fake pipe in the test module.
//! - `content/browser/webid/delegation/jwt_signer_unittest.cc`: all 20 tests,
//!   which sign and verify with real keys.
//! - `content/browser/webid/delegation/http_message_signature_unittest.cc`:
//!   `CreatesSignatureHeaders`.
//!
//! The unit tests of the other covered files are ported: those of
//! `physics_model_unittest.cc` (10 tests), `scroll_velocity_tracker_unittest.cc`
//! (5 tests) and `synchronous_task_graph_runner_unittest.cc` (its typed tests of
//! `cc/test/task_graph_runner_test_template.h`, 5 tests). The two files of
//! `content/child` and `content/renderer` have their tests ported as well, as
//! `host_receiver_batcher` (3 tests) and `client_navigation_throttler` (4 tests).
//!
//! ## Differences from the C++
//!
//! - `physics_model`: the arithmetic is `f32`, as in C++. `std::min` and
//!   `std::max` keep the C++ result for NaN (see `cpp_min` and `cpp_max`).
//!   `DLOG` is left out. The `NOTREACHED()` cases panic.
//! - `sms_queue`: subscribers are held as `Weak` references, because the C++
//!   holds raw pointers. A subscriber that has been dropped is treated as
//!   removed. `notify_failure` returns false when no live subscriber is left.
//! - `host_receiver_batcher`: the batcher is for one thread. The C++ is
//!   thread-safe and uses a lock. The receiver type is a parameter, in place of
//!   `mojo::GenericPendingReceiver`, and the histogram goes to
//!   `chromium_base::metrics::Histograms`.
//! - `client_navigation_throttler`: `defer_navigations()` returns a
//!   `DeferNavigationsHandle`, which is a `base::ScopedClosureRunner`. The
//!   navigations run with no borrow held. Navigations added while they run are
//!   dropped by the final clear, as in C++.
//! - `synchronous_task_graph_runner`: the work queue is in a `RefCell`, and no
//!   borrow is held while a task runs. `wait_for_tasks_to_finish_running`
//!   returns when no task can run. The C++ only checks this with `DCHECK`, and
//!   would loop forever in a release build.
//! - `scroll_velocity_tracker`: `base::circular_deque` is a `VecDeque`.
//! - Logging and tracing (`LOG`, `DLOG`, `TRACE_EVENT`) are left out.
//! - `service_worker_synthetic_response_data_pipe_connector`: the drainer and
//!   the `SimpleWatcher` are the traits `PipeConsumer` and `PipeWatcher`. The
//!   host calls `on_readable` when the source is readable, and
//!   `on_write_available` when the watcher fires. The watcher must not call
//!   back synchronously. `on_finished` is posted to the `TaskQueue`.
//!   `DataPipeConsumer` and `DataPipeProducer` of `chromium-mojom` implement
//!   the pipe traits, but no watcher exists for them yet.
//! - `WebContentsView` and `LayerTreeFrameSinkClient` are traits. Their types of
//!   other slices are associated types or parameters.
//!
pub mod browser_controls_offset_manager_client;
pub mod browser_controls_snap_hint;
pub mod client_navigation_throttler;
pub mod host_receiver_batcher;
pub mod layer_tree_frame_sink_client;
pub mod managed_memory_policy;
pub mod physics_model;
pub mod scroll_velocity_tracker;
pub mod service_worker_synthetic_response_data_pipe_connector;
pub mod sms_queue;
pub mod synchronous_task_graph_runner;
pub mod web_contents_view;
