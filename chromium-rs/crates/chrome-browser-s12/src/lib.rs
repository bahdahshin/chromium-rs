// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `chrome/browser/ash`: the ARC file system
//! watcher utilities, the ARC tracing model, the child account time limit
//! override and persisted app info, the Chromebox for Meetings Artemis
//! features, log file and persistent db, and the editor consent enums.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chrome/browser/ash/arc/file_system_watcher/arc_file_system_watcher_util.{h,cc}`,
//!   in [`arc_file_system_watcher_util`].
//! - `chrome/browser/ash/arc/tracing/arc_tracing_model.{h,cc}`, in
//!   [`arc_tracing_model`].
//! - `chrome/browser/ash/child_accounts/time_limit_override.{h,cc}`, in
//!   [`time_limit_override`].
//! - `chrome/browser/ash/child_accounts/time_limits/persisted_app_info.{h,cc}`,
//!   in [`persisted_app_info`].
//! - `chrome/browser/ash/chromebox_for_meetings/artemis/artemis_features.{h,cc}`,
//!   in [`artemis_features`].
//! - `chrome/browser/ash/chromebox_for_meetings/artemis/log_file.{h,cc}`, in
//!   [`log_file`].
//! - `chrome/browser/ash/chromebox_for_meetings/artemis/persistent_db.{h,cc}`,
//!   in [`persistent_db`].
//! - `chrome/browser/ash/input_method/editor_consent_enums.h`, in
//!   [`editor_consent_enums`].
//!
//! ## Not ported
//!
//! No C++ function of these files is left out.
//!
//! The classes that the tracing model uses from other files are ported in
//! their own crates:
//! `ArcTracingEvent` in `chrome-browser-s2`, `ArcTracingEventMatcher` in
//! `chrome-browser-s11`, `ArcSystemModel`, `ArcCpuEvent` and `ArcValueEvent` in
//! `chrome-browser-s2` and `chrome-browser-s1`. `AppId`, `AppState`, `ActiveTime`
//! and the app-info helpers are in `chrome-browser-s3`.
//!
//! ## Tests not ported
//!
//! - `arc_tracing_model_unittest.cc`, `TopLevel`, `TimeMinMax` and
//!   `AsynchronousSystemEvents`: they read the trace files `trace.dat.gz`,
//!   `trace_time.dat` and `trace_async_events.json` under
//!   `chrome/test/data/arc_overview_tracing`, which are not in the source tree.
//!   `TopLevel` also builds an `ArcTracingGraphicsModel`, see below.
//! - `arc_tracing_model_unittest.cc`, `FrameDisplayed` and
//!   `GraphicsModelLoadSerialize`: they test `ArcTracingGraphicsModel` and
//!   `PresentFramesTracer`, whose implementation files
//!   `arc_tracing_graphics_model.cc` and `present_frames_tracer.cc` are in no
//!   slice. `GraphicsModelLoadSerialize` also reads `gm_good.json`, which is not
//!   in the source tree.
//!
//! The other tests are ported: the three tests of
//! `arc_file_system_watcher_util_unittest.cc`, the eight of
//! `arc_tracing_model_unittest.cc` that need no file and no graphics model
//! (the event tests in it use `ArcTracingEvent` and `ArcTracingEventMatcher`
//! from other crates), and the three of `persisted_app_info_unittest.cc`.
//!
//! ## Differences from the C++
//!
//! - `base::FilePath` is [`storage_browser_s1::file_path::FilePath`], which
//!   keeps the bytes. `FilePath::Extension()` is ported in
//!   [`arc_file_system_watcher_util`], as that crate does not have it.
//! - `base::Time::Now()` in the persisted app info tests is a fixed time.
//! - `base::AppState` read from a dictionary: a stored int that is not one of
//!   the values of `AppState` is not an app state, so the entry is rejected.
//! - `GetDict()` and `GetInt()` of `base::Value` CHECK the type in C++. Here an
//!   entry of another type is invalid and is skipped, or the whole override is
//!   rejected when its duration is not an int.
//! - `LogFile` models `std::ifstream` with its `eofbit`, `failbit` and `badbit`.
//!   The `ScopedBlockingCall` and the `LOG` and `VLOG` calls are left out.
//! - `PersistentDb` is a stub in C++, and it is a stub here: it returns the
//!   default value, stores nothing and has size 0. The singleton is per thread.
//!   The sequence checker is left out.
//! - `InitializeForTesting` takes the database by value, so the singleton owns
//!   it. `ShutdownForTesting` drops it. In C++ the caller owns the pointer.
//! - `PersistentDb::Get()` is `with_db`: the singleton is not borrowed while the
//!   closure runs, so the closure may call `is_initialized` or `shutdown`. A
//!   call of `with_db` from inside the closure panics.
//! - The sorts of the tracing model are stable sorts. Events that compare equal
//!   keep their input order. `std::sort` does not say which order they get.
//! - The schedwakeup format flags are static in C++, for the whole process.
//!   Here each [`arc_tracing_model::ArcTracingModel`] has its own flags.
//! - Text of the systrace and of the trace JSON that is kept as a name or an id
//!   is converted with `from_utf8_lossy`. The bytes that the C++ keeps in its
//!   `std::string` are not changed otherwise.
//! - `ArcTracingModel::set_min_max_time` and `ArcTracingModel::select` panic
//!   on the same inputs as the C++ `CHECK`s do, and are documented that way.
//! - A systrace line that is not finished by a newline is not read, as in the
//!   C++.
//! - `sscanf` with `%u` and `%d` is written out as a small scanner that has the
//!   same results for the formats used.
//! - The phase letters (`B`, `E`, `X`, `I`, `C`, `M`, `S`, `T`, `F`) are those
//!   of the Trace Event Format. Their macros are in a Perfetto header that is
//!   not in the source tree, so they were not compared with it.
//! - An event that is still open at the end of the systrace gets the distance
//!   to the last open event of its thread as its duration. The Rust computes
//!   that in `u64` and gives 0 where the distance would be negative. The C++
//!   computes it in `double`.
//! - `EXPECT_NE(nullptr, event.GetDictionary())` in `Event` and `EventId2` has
//!   no counterpart: an `ArcTracingEvent` always holds its dictionary.

pub mod arc_file_system_watcher_util;
pub mod arc_tracing_model;
pub mod artemis_features;
pub mod editor_consent_enums;
pub mod log_file;
pub mod persisted_app_info;
pub mod persistent_db;
pub mod time_limit_override;
