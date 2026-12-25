// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/lens`, and of the other
//! files that this slice holds.
//!
//! ## Files covered
//!
//! - `components/lens/lens_features.h` and `.cc`: [`lens_features`].
//! - `components/personal_context/core/context_memory_error.h` and `.cc`:
//!   [`context_memory_error`].
//! - `components/personal_context/core/personal_context_types.h` and `.cc`:
//!   [`personal_context_types`].
//! - `components/webrtc/thread_wrapper.h` and `.cc`: [`thread_wrapper`].
//! - `components/device_event_log/device_event_log.h` and `.cc`:
//!   [`device_event_log`].
//!
//! ## Not ported
//!
//! - `ThreadWrapper::Quit`, `Restart`, `GetDelay`, `Stop` and `Run` are
//!   `webrtc::Thread` overrides. The C++ code only calls `NOTREACHED()` in
//!   them. The port has them as methods that do nothing, except `get_delay`,
//!   which returns [`thread_wrapper::NotReached`].
//! - `DeviceEventLogImpl` (`device_event_log_impl.cc`) is not in this crate. The
//!   global log is any [`device_event_log::DeviceEventLogBackend`] that the
//!   caller passes to [`device_event_log::initialize`].
//! - Logging is not ported. When the device log is not initialized, an error
//!   entry is written to stderr, as `LOG(ERROR)` does, without its time
//!   prefix. Other entries go to `VLOG(1)` in C++, which is off by default, and
//!   are dropped here. Verbose logging (`--v=1`) is not supported.
//! - `webrtc::Thread`, `webrtc::SocketServer`, `webrtc::Location`,
//!   `blink::CoalescedTasks`, `blink::TimerBasedTickProvider` and
//!   `base::SingleThreadTaskRunner` are traits here, and the caller supplies
//!   them: [`thread_wrapper::WebrtcThreadBase`],
//!   [`thread_wrapper::SocketServer`], [`thread_wrapper::CoalescedTasks`],
//!   [`thread_wrapper::TickProvider`] and [`thread_wrapper::SingleThreadTaskRunner`].
//!   Source locations are not kept.
//! - `base::TimeDeltaFromString()` is not in `chromium-base`, so it is written
//!   in [`lens_features`]. Nanoseconds are zero, because `TimeDelta` has
//!   microsecond precision.
//! - `net::HttpStatusCode` is not ported. [`context_memory_error`] uses the
//!   numeric status codes it needs.
//! - `base::CurrentThread::DestructionObserver` is not ported. The message
//!   loop calls [`thread_wrapper::ThreadWrapper::will_destroy_current_message_loop`].
//! - `GOOGLE_CHROME_BRANDING` is off, as in Chromium builds. So
//!   `kLensSearchProtectedPage` is disabled by default.
//! - Floating point parameters use Rust's parser, which also accepts `inf`
//!   and `NaN`. The C++ parser may not.
//!
//! ## Tests not ported
//!
//! - `components/webrtc/thread_wrapper_unittest.cc`: `BlockingCallToOtherThread`
//!   needs a second `base::Thread`. The `MetronomeLikeTaskQueueTest` and
//!   `TaskQueueTest` suites are the `webrtc` and `blink` test harnesses, which
//!   are not ported. The other tests (`PostTask`, `PostDelayedTask` with the
//!   same delays, and `BlockingCallSameThread`) are in [`thread_wrapper`],
//!   which runs them on one thread.
//!
//! ## Differences from the C++
//!
//! - Feature state is read from a `chromium_base::feature::FeatureList` that
//!   every accessor takes, not from a global. A `base::FeatureParam<T>` is a
//!   [`lens_features::FeatureParam`] and `Get()` takes that list.
//! - `base::expected<const T, E>` is `Result<T, E>`.
//! - `ContextMemoryError::transient()` is `false` for `kUnknown`, where C++
//!   calls `NOTREACHED()`.
//! - `DeviceEventLogInstance::stream()` is a `String`. The macros take a format
//!   string: `NET_LOG(EVENT) << x` is `network_log!(Event, "{}", x)`.
//! - `Initialize()` returns `false` when the log is already initialized, where
//!   C++ `CHECK`s. `GetCountByLevelForTesting()` returns 0 when it is not
//!   initialized, where C++ dereferences null.
//! - `SystemErrorCodeToString()` takes the text from the standard library
//!   (`strerror` on Linux) and drops the ` (os error N)` suffix that it adds.
//! - `ScopedDeviceLogIfSlow` reads the clock once, so the message and the
//!   level use the same time.
//! - The `ThreadWrapper` constructor is inside `wrap_task_runner`. Tasks hold
//!   weak references to the wrapper, so it is an `Rc`, not a `unique_ptr`.
//!   Latency samplers hold weak references too.
//! - The global state (`thread_local!`) is per thread, as the port runs one
//!   event loop per thread.

pub mod context_memory_error;
pub mod device_event_log;
pub mod lens_features;
pub mod personal_context_types;
pub mod thread_wrapper;
