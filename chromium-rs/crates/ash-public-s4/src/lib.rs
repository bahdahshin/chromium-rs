// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/public/cpp`, `ash/constants`,
//! `ash/glanceables`, `ash/utility` and `ash/hud_display`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `ash/public/cpp/update_types.h` as [`update_types`]
//! - `ash/public/cpp/wallpaper/wallpaper_types.h` and `.cc` as [`wallpaper_types`]
//! - `ash/public/cpp/wallpaper/google_photos_wallpaper_params.h` and `.cc` as
//!   [`google_photos_wallpaper_params`]
//! - `ash/public/cpp/wallpaper/online_wallpaper_variant.h` and `.cc` as
//!   [`online_wallpaper_variant`]
//! - `ash/public/cpp/wallpaper/online_wallpaper_params.h` and `.cc` as
//!   [`online_wallpaper_params`]
//! - `ash/public/cpp/wallpaper/sea_pen_image.h` and `.cc` as [`sea_pen_image`]
//! - `ash/public/cpp/wallpaper/wallpaper_info.h` and `.cc` as [`wallpaper_info`]
//! - `ash/public/cpp/wallpaper/wallpaper_controller.h` and `.cc` as
//!   [`wallpaper_controller`]
//! - `ash/public/cpp/wallpaper/wallpaper_controller_client.h` as
//!   [`wallpaper_controller_client`]
//! - `ash/glanceables/classroom/glanceables_classroom_types.h` and `.cc` as
//!   [`glanceables_classroom_types`]
//! - `ash/constants/ash_constants.h` as [`ash_constants`]
//! - `ash/constants/generative_ai_country_restrictions.h` and `.cc` as
//!   [`generative_ai_country_restrictions`]
//! - `ash/constants/quick_settings_catalogs.h` as [`quick_settings_catalogs`]
//! - `ash/utility/persistent_proto.h` and `.cc` as [`persistent_proto`]
//! - `ash/hud_display/cpu_stats.h` and `.cc` as [`cpu_stats`]
//! - `ash/hud_display/data_source.h` and `.cc` as [`data_source`]
//!
//! The messages of `ash/webui/personalization_app/proto/backdrop_wallpaper.proto`
//! that these files use are in [`backdrop_wallpaper`], written from the `.proto`
//! file. The `WallpaperControllerObserver` and `WallpaperDriveFsDelegate`
//! interfaces, which are declared in other headers of the tree, are in
//! [`wallpaper_controller`].
//!
//! ## Not ported
//!
//! Nothing in the listed files is left out. Three things are written in a
//! different place:
//!
//! - `ash/public/cpp/wallpaper/wallpaper_controller_observer.h` and
//!   `wallpaper_drivefs_delegate.h` are declared in [`wallpaper_controller`]
//!   as the traits `WallpaperControllerObserver` and `WallpaperDriveFsDelegate`.
//!   The DriveFS delegate takes the image callback of
//!   `ash/public/cpp/image_downloader.h` as a plain `Box<dyn FnOnce(&ImageSkia)>`.
//! - `base::i18n::TimeFormatHTTP`, used by `glanceables_classroom_types.cc`, is
//!   written in that file for the English names that RFC 7231 fixes, in UTC. The
//!   ICU formatter of `base/i18n` is not in any crate.
//! - `ash/hud_display/data_source.cc` reads the memory figures through
//!   [`ash_constants_s3::memory_status::MemoryStatusSource`], which the caller
//!   supplies to [`data_source::DataSource::new`]. The C++ reads `/proc` itself.
//!
//! ## Tests not ported
//!
//! None. Every `TEST` of `ash/hud_display/cpu_stats_unittest.cc`,
//! `ash/public/cpp/wallpaper/wallpaper_info_unittest.cc` and
//! `ash/utility/persistent_proto_unittest.cc` is ported: see the `tests`
//! modules of [`cpu_stats`], [`wallpaper_info`] and [`persistent_proto`].
//!
//! ## Differences from the C++
//!
//! - [`wallpaper_controller::WallpaperController`] is a trait. Its `const` and
//!   non-`const` methods both take `&self`, because the controller is shared
//!   through `Rc`, and an implementation keeps its state in `RefCell` or `Cell`.
//!   The `Get()` singleton is [`wallpaper_controller::get_wallpaper_controller`].
//!   It takes the concrete type, and returns `None` for another type.
//! - `WallpaperController::DailyGooglePhotosIdCache` is an associated type. The
//!   `base::HashingLRUCacheSet<uint32_t>` of `base/containers` is not in any
//!   crate, and its LRU order belongs to the implementation.
//! - The callbacks of `WallpaperControllerClient` are `Box<dyn FnOnce>`. Its
//!   `GooglePhotosPhoto` is written here from the `.mojom` file, with the
//!   `mojo::StructPtr` as `Option<Box<_>>`, and `ash/webui` has no crate.
//! - [`wallpaper_info::WallpaperInfo::from_dict`] refuses a negative wallpaper
//!   type, as it refuses any value that is not a type. The C++ `DCHECK` fires for
//!   it in debug builds, and a release build would go on with the value.
//! - [`wallpaper_types::WallpaperLayout`] and [`wallpaper_types::WallpaperType`]
//!   are Rust enums. Their `int` values are kept with `as_i32` and `from_i32`.
//!   `WallpaperType::Count` is a variant, because the C++ default `WallpaperInfo`
//!   has that type.
//! - The member `type` is called `r#type`, since `type` is a keyword in Rust.
//! - [`persistent_proto::PersistentProto`] runs its file reads and writes on a
//!   worker thread, and its reports run on the [`chromium_base::task::TaskQueue`]
//!   that it was made with. Its `get()` is `with_value`, and `operator->` is
//!   `with` and `with_mut`, which panic before the message is read. Histograms go
//!   through a `Send` [`persistent_proto::HistogramRecorder`], because the
//!   chromium-base `Histograms` are not `Send`. The write delay is waited on the
//!   worker, so a write started after a queued write waits for that delay.
//!   Once the object is dropped, no reply and no queued write runs, as the C++
//!   weak pointers do; a write that was already posted still reaches the file.
//!   The `with` methods hold the lock while their closure runs, so the closure
//!   must not call other methods of the same object.
//! - `persistent_proto::PersistentProto::register_on_init` has no subscription
//!   handle. Like the C++ list, it never runs a callback that is registered after
//!   the read.
//! - [`cpu_stats::get_proc_stat_cpu`] reads `/proc/stat` on the calling thread.
//! - The registration of the controller that `WallpaperController::Get()`
//!   returns is per thread (a `thread_local`). The C++ `g_instance` is shared
//!   by the process.
//! - `WallpaperController::UpdateDailyRefreshWallpaper` has no default
//!   callback. The C++ default `base::DoNothing()` is passed by the caller as
//!   `Box::new(|_| {})`.
//! - `base::Time::Now()` is the system clock, read with `std::time`. chromium-base
//!   has no system clock.

pub mod ash_constants;
pub mod backdrop_wallpaper;
pub mod cpu_stats;
pub mod data_source;
pub mod generative_ai_country_restrictions;
pub mod glanceables_classroom_types;
pub mod google_photos_wallpaper_params;
pub mod online_wallpaper_params;
pub mod online_wallpaper_variant;
pub mod persistent_proto;
pub mod quick_settings_catalogs;
pub mod sea_pen_image;
pub mod update_types;
pub mod wallpaper_controller;
pub mod wallpaper_controller_client;
pub mod wallpaper_info;
pub mod wallpaper_types;
