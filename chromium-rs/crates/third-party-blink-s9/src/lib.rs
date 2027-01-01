// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's Blink renderer: `public/web`,
//! `renderer/core`, `renderer/modules` and `renderer/platform`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `third_party/blink/public/web/web_embedded_worker.h`:
//!   [`web_embedded_worker`].
//! - `third_party/blink/public/web/web_view_observer.h`: [`web_view_observer`].
//! - `third_party/blink/renderer/build/linux/prefix.h`: no code, as it only
//!   has the includes of the precompiled header.
//! - `third_party/blink/renderer/core/frame/frame_lifecycle.h` and `.cc`:
//!   [`frame_lifecycle`].
//! - `third_party/blink/renderer/core/style/text_decoration_skip_spaces.h`:
//!   [`text_decoration_skip_spaces`].
//! - `third_party/blink/renderer/modules/xr/average_timer.h` and `.cc`:
//!   [`average_timer`].
//! - `third_party/blink/renderer/platform/bindings/origin_trial_features.h`
//!   and `.cc`: [`origin_trial_features`].
//! - `third_party/blink/renderer/platform/peerconnection/rtc_video_decoder_fallback_recorder.h`
//!   and `.cc`: [`rtc_video_decoder_fallback_recorder`].
//! - `third_party/blink/renderer/platform/scheduler/common/auto_advancing_virtual_time_domain.h`
//!   and `.cc`: [`auto_advancing_virtual_time_domain`].
//! - `third_party/blink/renderer/platform/scheduler/common/process_state.h`
//!   and `.cc`: [`process_state`].
//! - `third_party/blink/renderer/platform/scheduler/main_thread/performance_helper.h`
//!   and `.cc`: [`performance_helper`].
//!
//! `base/task/common/lazy_now.h` is not in a slice. Its class, [`lazy_now`],
//! is ported here because the performance helper needs it.
//!
//! ## Not ported
//!
//! - `WebEmbeddedWorker::Create` is declared in `web_embedded_worker.h`, and
//!   defined in `web_embedded_worker_impl.cc` (360 lines), which is in no
//!   slice. It returns that implementation class, which is not ported here,
//!   so `Create` is not ported.
//! - `WebViewImpl`, the view that observers attach to, is in no crate. It is
//!   the trait `web_view_observer::ObservedWebView`. The registration of an
//!   observer is `web_view_observer::WebViewObservation`, which holds the
//!   constructor, `GetWebView`, `Observe` and `WebViewDestroyed` of
//!   `web_view_observer.cc`. The destructor of the C++ class removes the
//!   observer from the view's list; the Rust one cannot, because the observer's
//!   `Rc` is gone by then, so the list keeps an expired `Weak`, which is skipped.
//! - `AutoAdvancingVirtualTimeDomain` and the sequence manager: the sequence
//!   manager is in no crate. The traits of `third-party-blink-s5` stand for it.
//!   Its `NotifyPolicyChanged` has no trait call, so it does nothing here: the
//!   sequence manager asks the domain for the next wake-up itself.
//! - The tracing of the scheduler classes, and the thread checks of the
//!   domain are not ported.
//!
//! ## Tests not ported
//!
//! All 11 tests of the two C++ test files are ported. `web_view_observer.h`
//! has no C++ test; its registration has six tests of its own. The tests of
//! `auto_advancing_virtual_time_domain_unittest.cc` use a fake sequence
//! manager in the test code, because the C++ sequence manager and its
//! `NonMainThreadSchedulerHelper` are in no crate. The fake runs the tasks
//! in the same order as the sequence manager for these inputs. The tests of
//! `performance_helper_unittest.cc` use a mock callback that checks the
//! calls in order, and `base::SimpleTestTickClock` is a test clock here.
//!
//! ## Differences from the C++
//!
//! - `RecordRTCVideoDecoderFallbackReason` takes the `Histograms` recorder
//!   of `chromium-base` as its first argument, because the process histograms
//!   are not in any crate.
//! - `TextDecorationSkipSpaces` is a newtype over `u32`, not an enum, because
//!   its operators make values that the enum does not name.
//! - `PerformanceHelper::Params::callback` is an `Option` of a boxed closure.
//!   Configuring without a callback is a panic, as the C++ `CHECK` is.
//! - `ProcessState` is a `static` with an atomic field. `origin_trial_features`
//!   keeps its function pointer in a `Mutex`.
//! - The mojom interface bases (`WorkerContentSettingsProxy`, `CacheStorage`,
//!   `BrowserInterfaceBroker`, `ReportingObserver`,
//!   `ServiceWorkerInstalledScriptsManager` and its host) are empty enums
//!   here, because the generated bindings of them are in no crate.
//!   `ScriptState` and `OriginTrialFeature` are stand-ins as well.
//! - `AverageTimer` reads the clock through
//!   `ProcessTimeOverrideCoordinator::current_ticks`, which is the process
//!   clock. `TimeTicks::Now()` has no counterpart in `chromium-base`.
//!   `PerformanceHelper` reads the clock only through [`lazy_now::LazyNow`].
//! - `AverageTimer` counts with a wrapping `i32`.
//!

pub mod auto_advancing_virtual_time_domain;
pub mod average_timer;
pub mod frame_lifecycle;
pub mod lazy_now;
pub mod origin_trial_features;
pub mod performance_helper;
pub mod process_state;
pub mod rtc_video_decoder_fallback_recorder;
pub mod text_decoration_skip_spaces;
pub mod web_embedded_worker;
pub mod web_view_observer;
