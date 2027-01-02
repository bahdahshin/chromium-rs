// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files of Chromium's `chrome/browser` (slice 22).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files ported
//!
//! - `chrome/browser/accessibility/phrase_segmentation/dependency_parser_model_loader.{h,cc}`
//! - `chrome/browser/actor/ui/states/actor_task_nudge_state.h`
//! - `chrome/browser/ai/decision_model_prompt_builder.{h,cc}`
//! - `chrome/browser/ash/app_list/arc/arc_app_icon_descriptor.{h,cc}`
//! - `chrome/browser/ash/app_mode/kiosk_app_data_base.{h,cc}`
//! - `chrome/browser/ash/app_mode/kiosk_app_icon_loader.{h,cc}`
//! - `chrome/browser/ash/app_mode/kiosk_app_level_logs_saver.{h,cc}`
//! - `chrome/browser/ash/app_mode/kiosk_launch_state.{h,cc}`
//! - `chrome/browser/ash/arc/input_overlay/touch_id_manager.{h,cc}`
//! - `chrome/browser/ash/arc/print_spooler/arc_print_spooler_util.{h,cc}`
//! - `chrome/browser/ash/arc/tracing/arc_graphics_jank_detector.{h,cc}`
//! - `chrome/browser/ash/child_accounts/time_limits/app_time_limits_allowlist_policy_wrapper.{h,cc}`
//! - `chrome/browser/ash/customization/customization_wallpaper_downloader.{h,cc}`
//! - `chrome/browser/ash/extensions/file_manager/file_system_provider_metrics_util.h`
//! - `chrome/browser/ash/fileapi/copy_from_fd.{h,cc}`
//! - `chrome/browser/ash/fileapi/recent_file.{h,cc}`
//! - `chrome/browser/ash/fusebox/fusebox_errno.{h,cc}`
//! - `chrome/browser/ash/growth/metrics.{h,cc}`
//! - `chrome/browser/ash/growth/ui_action_performer.{h,cc}`
//!
//! ## Not ported
//!
//! No C++ file of this crate is left without a Rust port.
//!
//! ## Tests not ported
//!
//! The unit tests of the files above are ported, in the module of each file:
//! `kiosk_app_level_logs_saver_unittest.cc` (4 tests), `copy_from_fd_unittest.cc`
//! (1 test), and the tests of `fusebox_errno`, `touch_id_manager`,
//! `arc_graphics_jank_detector` and `decision_model_prompt_builder`.
//! `arc_app_icon_descriptor` and `kiosk_launch_state` have no C++ unit tests.
//! `copy_from_fd` has one more test, for missing arguments, that is written from
//! the C++ code.
//!
//! These browser tests are not ported, because each one needs a full browser:
//! - `dependency_parser_model_loader_browsertest.cc`: 7 `IN_PROC_BROWSER_TEST_F`
//!   tests of `DependencyParserModelLoaderBrowserTest` and
//!   `DependencyParserModelLoaderDisabledBrowserTest`. They start the
//!   `InProcessBrowserTest` class (`chrome/test/base/in_process_browser_test.cc`),
//!   which is in no slice, with the Optimization Guide of a profile.
//! - `customization_wallpaper_downloader_browsertest.cc`: 2 `IN_PROC_BROWSER_TEST_F`
//!   tests of `CustomizationWallpaperDownloaderBrowserTest`. They start the same
//!   browser class, the ash wallpaper controller and an `EmbeddedTestServer`
//!   (`net/test/embedded_test_server/`), which are in no slice.
//!
//! ## Differences from the C++
//!
//! - `ArcGraphicsJankDetector` takes its callback as a `Fn(Time)` closure. Its
//!   clock is the system time, as `base::Time::Now()` is.
//! - `TouchIdManager::GetInstance()` is a `thread_local` singleton, used through
//!   `TouchIdManager::with_instance`. Each thread has its own IDs.
//! - `UiActionPerformer` is the observer part of the C++ class. The C++ base
//!   `growth::ActionPerformer` has no overrides in the port; subclasses implement
//!   `run` and `action_type`, and hold an `UiActionPerformer` to notify observers.
//!   `UiActionPerformer::Observer` is the trait `UiActionPerformerObserver`.
//! - `ActorTaskNudgeState::Text::MultipleTasksNeedAttention` is deprecated. The
//!   port of `ToString` panics for it, as the C++ `NOTREACHED` does;
//!   `debug_assert_ne!` fails first in debug builds.
//! - The crash key of `kiosk_launch_state` is a `CrashKeyString` with 32 bytes.
//! - The errno values in `fusebox_errno` are the Linux values of
//!   `asm-generic/errno-base.h` and `errno.h`.
//! - `ArcAppIconDescriptor::new` keeps the C++ `CHECK`s as `assert!`s.
//! - `growth::metrics`: the three `Record...` functions record the sparse UMA
//!   histogram through `chromeos_ash_s8::uma`. The `Growth_Ui_*` structured
//!   event is the enum `GrowthUiEvent`, sent to a `StructuredMetricsClient`
//!   trait, because the generated event classes are in no crate. The feature list
//!   is a parameter, in place of the global `FeatureList`. `CAMPAIGNS_LOG` is not
//!   ported.
//! - The thread-pool calls (`base::ThreadPool::PostTaskAndReply`, `PostTask`) run
//!   on a new background thread through the `background` module. The reply runs
//!   on the task queue that the caller gives, in place of the current thread.
//! - `CHECK_CURRENTLY_ON(BrowserThread::UI)` is not ported in the files that
//!   have it: their objects hold `Rc` values and are not `Send`, so they stay on
//!   the thread that made them. `DCHECK_CALLED_ON_VALID_SEQUENCE` is not ported
//!   either.
//! - `KioskAppDataBase` takes the Local State as `&PrefService` with a lifetime,
//!   and its protected C++ members are public methods. `DecodeIcon` and `SaveIcon`
//!   take the queue and the PNG backend as parameters. An icon path that is not
//!   UTF-8 is not written to Local State, since its values are text. For the app
//!   ids `.` and `..` the icon gets no path.
//! - `KioskAppLevelLogsSaver::new` uses a logger that drops the messages, since
//!   `SYSLOG` is logging and is not ported. `syslog_level_for` gives the level
//!   that C++ picks.
//! - `CustomizationWallpaperDownloader` is an object that holds its state in an
//!   `Rc`; the timer is a delayed task of the queue, and the retry is cancelled
//!   when the downloader is dropped. Its `CHECK_IS_TEST` is `cfg!(test)`.
//! - `CopyFromFileDescriptor` takes the task queue of the copy, and `Option` for
//!   the descriptor and the writer, which are `None` where C++ has an invalid
//!   `ScopedFD` or a null `unique_ptr`. Reads run on a duplicate of the
//!   descriptor, which shares its file position.
//! - `DependencyParserModelLoader` is shared through `Rc<RefCell<...>>`. Its
//!   observer is a separate object that holds a `Weak` to the loader. The file
//!   is loaded on a background thread. The unloaded file is closed on the
//!   loader's queue. `is_model_available` stays true after an unload, as the
//!   C++ `std::optional` does.

pub mod actor_task_nudge_state;
pub mod app_time_limits_allowlist_policy_wrapper;
pub mod arc_app_icon_descriptor;
pub mod arc_graphics_jank_detector;
pub mod arc_print_spooler_util;
pub mod background;
pub mod copy_from_fd;
pub mod customization_wallpaper_downloader;
pub mod decision_model_prompt_builder;
pub mod dependency_parser_model_loader;
pub mod file_system_provider_metrics_util;
pub mod fusebox_errno;
pub mod growth_metrics;
pub mod kiosk_app_data_base;
pub mod kiosk_app_icon_loader;
pub mod kiosk_app_level_logs_saver;
pub mod kiosk_launch_state;
pub mod recent_file;
pub mod touch_id_manager;
pub mod ui_action_performer;
