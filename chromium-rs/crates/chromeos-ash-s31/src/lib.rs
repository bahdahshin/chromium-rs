// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `chromeos/ash/components/report/device_metrics/churn`,
//! `chromeos/ash/components/tether` and `remoting/protocol`, `remoting/host/setup`
//! that the slice lists.
//!
//! The modules are:
//! - `observation_impl` and `real_psm_client_manager`: the churn observation use
//!   case and its PSM client manager.
//! - `hotspot_usage_duration_tracker` and `keep_alive_operation`: the tether
//!   hotspot usage tracker and the keep-alive operation.
//! - `host_control_dispatcher` and `client_control_dispatcher`: the control
//!   channel dispatchers.
//! - `performance_tracker`, `port_allocator` and `webrtc_audio_sink_adapter`: the
//!   remoting performance counters, the ICE port allocator and the audio sink.
//! - `oauth_host_starter`: the OAuth host starter.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! - Logging. The `LOG`, `HOST_LOG` and `DCHECK` statements of the C++ are kept as
//!   comments, since the crates of this tree have no logging.
//! - Sequence checks (`DCHECK_CALLED_ON_VALID_SEQUENCE`). The objects are used on
//!   one thread.
//! - The webrtc classes that `PortAllocator` derives from (`BasicPortAllocator`,
//!   `BasicPortAllocatorSession`), with `Initialize()` and `SetPortRange()`. Their
//!   flags and port range are kept, and the rest belongs to webrtc.
//! - The webrtc types `AudioTrackInterface` and `MediaStreamInterface`. The
//!   `MediaStream` trait of `webrtc_audio_sink_adapter` replaces them.
//! - The UMA bucketing of `UMA_HISTOGRAM_CUSTOM_TIMES`, see below.
//!
//! ## Tests not ported
//! None. The three C++ unit tests of the slice are ported with the same inputs
//! and expected values: 10 in `observation_impl`, 3 in
//! `hotspot_usage_duration_tracker` and 3 in `keep_alive_operation`. The remoting
//! files have no unit tests in the slice.
//!
//! ## Differences from the C++
//! - Global state is passed in. The histograms, the feature list, the clock and the
//!   task queue are parameters, not globals. The keep-alive factory is a
//!   thread-local, as the C++ static is.
//! - Stubs and observers are `Rc<RefCell<dyn ...>>`, `Weak` or `Rc<dyn ...>`
//!   instead of raw pointers and `base::WeakPtr`. A callback that finds its owner
//!   gone does nothing, as a `WeakPtr` does.
//! - Hotspot usage: the sample is the duration in milliseconds, and the bucket
//!   limits of the metric are not applied.
//! - `CHECK`s of the C++ become error results or `None`. Unsupported input is
//!   dropped, as the C++ does with a warning. No code path panics.
//! - Control dispatchers: a message that arrives before the host stub is set waits
//!   for it. A message whose stub is not set is dropped.
//! - Port allocator: the flag values are this crate's own bits, not the webrtc
//!   `PORTALLOCATOR_*` values. The ICE config comes through [`port_allocator::IceConfigSource`].
//! - Audio sink: a buffer shorter than the frames it describes is dropped.
//! - OAuth host starter: the owner email from the OAuth tokens is passed to
//!   `on_new_host_registered()` when the parameters have no owner email. The host
//!   ID and PIN for the config hash are captured when the start begins, since
//!   `apply_config_values()` gets no base.

pub mod client_control_dispatcher;
pub mod host_control_dispatcher;
pub mod hotspot_usage_duration_tracker;
pub mod keep_alive_operation;
pub mod oauth_host_starter;
pub mod observation_impl;
pub mod performance_tracker;
pub mod port_allocator;
pub mod real_psm_client_manager;
pub mod webrtc_audio_sink_adapter;

#[cfg(test)]
mod test_support;
