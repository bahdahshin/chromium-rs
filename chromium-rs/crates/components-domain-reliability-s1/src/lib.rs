// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `components/domain_reliability`, in part.
//!
//! ## C++ files covered
//!
//! - `beacon.h`, `beacon.cc`
//! - `clear_mode.h`
//! - `config.h`, `config.cc`
//! - `context_manager.h`, `context_manager.cc`
//! - `dispatcher.h`, `dispatcher.cc`
//! - `monitor.h`, `monitor.cc`
//! - `context.h`, `scheduler.h`, `uploader.h`, `util.h`: interfaces only. Their
//!   classes and functions are implemented in files that are not in this slice.
//!
//! ## Not ported
//!
//! - `util.cc`, `uploader.cc`, `scheduler.cc`, `context.cc`,
//!   `quic_error_mapping.cc` and `google_configs.cc` are not in this slice. The
//!   functions that the covered files call from them are in the trait
//!   `support::Support`, and the caller supplies them.
//! - `DomainReliabilityScheduler` (scheduler.h, scheduler.cc). Only its `Params`
//!   are ported.
//! - `DomainReliabilityContext` (context.h, context.cc). It is the trait
//!   `context::DomainReliabilityContext`, and the caller supplies the contexts
//!   through `context::ContextFactory`. `kMaxUploadDepthToSchedule` and
//!   `kMaxQueuedBeacons` are defined in context.cc.
//! - `DomainReliabilityUploader::Create` and `GetURLRequestUploadDepth`
//!   (uploader.h, uploader.cc). The caller passes the uploader to the monitor,
//!   and `Support::url_request_upload_depth` gives the depth.
//! - `ActualTime` and `MockableTime::AsTickClock` (util.h, util.cc).
//!   `base::TickClock` has no counterpart in `chromium-base`.
//! - `DomainReliabilityConfig::RegisterJSONConverter`. `JSONValueConverter` is
//!   not ported: `config::Config::from_json` converts the fields itself.
//! - The monitor constructor that takes a `net::URLRequestContext` and creates
//!   the uploader and `ActualTime`. The Rust constructor takes both.
//! - `DomainReliabilityClearMode::MAX_CLEAR_MODE`, a count of the enum values.
//! - Reading a `net::URLRequest`: `monitor::RequestView` gives the fields that
//!   the monitor needs, and the URL request type of another slice implements it.
//!
//! ## Tests not ported
//!
//! - `util_unittest.cc` tests `MockTime` and its timers, which are in
//!   `test_util.cc`. That file is not in this slice. `uploader_unittest.cc` and
//!   `scheduler_unittest.cc` test functions of `uploader.cc` and `scheduler.cc`,
//!   which are not in this slice either.
//! - `context_unittest.cc` tests `context.cc`, which is not in this slice.
//! - `monitor_unittest.cc` needs a context implementation, `test_util.h` and a
//!   URL request, none of which are in this slice.
//!
//! The C++ tests that are ported: `config_unittest.cc` (`IsValid`, `FromJSON`)
//! and `dispatcher_unittest.cc` (`Create`, `TaskDoesntRunEarly`,
//! `TaskRunsWhenEligible`, `TaskRunsAtDeadline`). The mock time and the test
//! callback of `test_util.h` are written in the tests of `dispatcher.rs`.
//!
//! The tests of `context_manager.rs` (routing of beacons), of `dispatcher.rs`
//! (a negative maximum delay), of `config.rs` (rejected JSON) and of
//! `monitor.rs` (`RequestInfo::should_report_request`) have no C++ test in this
//! slice. Their expected values are read from the C++ code.
//!
//! ## Differences from the C++
//!
//! - The dispatcher, the context manager and the monitor share state through
//!   `Rc` handles. The C++ shares raw pointers.
//! - A `base::OnceCallback` is a `Box<dyn FnOnce>`, and a `base::RepeatingCallback`
//!   is an `Rc<dyn Fn>`.
//! - The constructors of the context manager and the monitor take the `Support`
//!   and the context factory. The C++ gets them from other files.
//! - `RequestInfo::new` and `DomainReliabilityDispatcher::new` take their
//!   dependencies as arguments. The C++ reads them from the request or the time
//!   source it is given.
//! - The dispatcher numbers its tasks. Eligible tasks run in the order that they
//!   were scheduled. The C++ runs them in the order of their addresses.
//! - Dropping a `Timer` stops it, as dropping a `base::OneShotTimer` does.
//! - Beacon outcomes are recorded to a per-thread `Histograms` sink, which
//!   `beacon::histograms()` returns. `Beacon::default()` has zero and empty
//!   values where the C++ leaves fields indeterminate.
//! - `static_cast<int>` of a millisecond count wraps, as in C++.
//! - `ContextManager::add_context_for_config` returns `None` when no uploader
//!   has been set. The C++ would use a null uploader.
//! - The upload isolation info is made only when both origins of the request's
//!   isolation info are set. The C++ dereferences both.
//! - `DomainReliabilityConfig` is returned by value, not as a `unique_ptr`.
//! - The monitor does not keep the `scheduler_params_` member, which the C++
//!   never reads.
//! - Hosts are used as map keys with `String::from_utf8_lossy`. Canonical hosts
//!   are ASCII.
//! - A task that is gone when its timer fires is skipped. A `CHECK` in the C++
//!   `RunAndDeleteTask` panics here.

pub mod beacon;
pub mod clear_mode;
pub mod config;
pub mod context;
pub mod context_manager;
pub mod dispatcher;
pub mod monitor;
pub mod scheduler;
pub mod support;
pub mod uploader;
pub mod util;
