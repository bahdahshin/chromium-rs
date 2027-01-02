// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `gpu/ipc/common`, `gpu/config`, `cc/debug`
//! and `cc/input` (slice `gpu-ipc-s1`).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `gpu/ipc/common/capabilities_mojom_traits.h` and `.cc`:
//!   `capabilities_mojom_traits`. The `Read` functions of `Capabilities`,
//!   `ShaderPrecision`, `PerStagePrecisions` and `GLCapabilities`.
//! - `gpu/ipc/common/gpu_preferences_mojom_traits.h`:
//!   `gpu_preferences_mojom_traits`. The five `EnumTraits` with their
//!   `ToMojom` and `FromMojom`, the `Read` of `GpuPreferences` and the getters
//!   of `GpuPreferences`, including `message_pump_type`.
//! - `gpu/config/device_perf_info.h` and `.cc`: `device_perf_info`.
//! - `gpu/config/skia_limits.h` and `.cc`: `skia_limits`.
//! - `cc/debug/debug_colors.h` and `.cc`: `debug_colors`.
//! - `cc/input/main_thread_scrolling_reason.h` and `.cc`:
//!   `main_thread_scrolling_reason`, with the `PrintTo` functions of
//!   `cc/test/test_types.cc` that the header declares.
//! - `cc/input/touch_action.h`: `touch_action`.
//!
//! Each module has the same name as its C++ file pair.
//!
//! ## Not ported
//!
//! - The generated `gpu.mojom.GpuPreferencesDataView` and its serializer. No
//!   crate has them. The `Read` is written against the trait
//!   `GpuPreferencesDataView`, which has the calls that the C++ `Read` makes.
//! - The mojo `EnumTraits` of `mojo_base.mojom.MessagePumpType`
//!   (`mojo/public/cpp/base/message_pump_type_mojom_traits.cc`) are not in this
//!   slice. Their two conversions are written in `gpu_preferences_mojom_traits`,
//!   so that the `Read` can use them.
//! - The Windows fields of `DevicePerfInfo` (`system_commit_limit_mb`,
//!   `d3d11_feature_level`, `has_discrete_gpu`). They exist only when
//!   `BUILDFLAG(IS_WIN)` is set. The Windows-only `D3D_FEATURE_LEVEL` type is not
//!   in any crate.
//! - The include of `services/viz/public/cpp/compositing/shared_image_format_mojom_traits.h`
//!   in `capabilities_mojom_traits.h`. The traits of this file do not use it.
//! - The `#include`s, `GPU_IPC_COMMON_EXPORT`, `GPU_CONFIG_EXPORT`, `CC_DEBUG_EXPORT`
//!   and `CC_EXPORT` macros, and the `mojo` namespace of the traits. The mojom
//!   serializer is not in this crate.
//! - `base::MessagePumpType` of `base/message_loop/message_pump_type.h` is
//!   ported in `gpu_preferences_mojom_traits` as `MessagePumpType`, for the
//!   Linux and ChromeOS values (`JAVA` and `NS_RUNLOOP` are left out). It belongs
//!   in `chromium-base` once another crate needs it.
//! - The `IS_OZONE` field `message_pump_type` is always read: the definition of
//!   `USE_OZONE` is not in the source tree, so the port does not check it against
//!   a build. `gpu-config-s1` has no field of that name in `GpuPreferences`, so
//!   `gpu_preferences_read` writes the value to its `out_message_pump_type`
//!   argument, and the getter `message_pump_type` takes that value.
//!
//! ## Tests not ported
//!
//! - None. `cc/input/main_thread_scrolling_reason_unittest.cc` has one test,
//!   `MainThreadScrollingReasonTest.AsText`, and it is in
//!   `main_thread_scrolling_reason`.
//! - `gpu/ipc/common/mojom_traits_unittest.cc` has `StructTraitsTest.GpuPreferences`,
//!   which tests this header. It is in `gpu_preferences_mojom_traits`, with
//!   the same three fields. The C++ test sends the preferences through a mojo
//!   service. The Rust test uses a fake data view in its place, because no crate
//!   has the serializer. The other tests of that file test other headers.
//!
//! ## Differences from the C++
//!
//! - `gpu::mojom` enums: the generated `gpu.mojom` types of
//!   `gpu/ipc/common/gpu_preferences.mojom` are not in `chromium-mojom`, so the
//!   `mojom` module of `gpu_preferences_mojom_traits` holds their values with the
//!   mojom names.
//! - `StructTraits<CapabilitiesDataView, Capabilities>::Read` and the other
//!   `Read` functions take the decoded mojom value and return `Option`. The C++
//!   failure of the DRM map read cannot happen with a decoded `BTreeMap`, so the
//!   functions return `Some`. `egl_image_external_essl3` is not in the mojom
//!   struct and keeps its default value, as in the C++.
//! - The getters of the `Capabilities` traits are the public fields of the Rust
//!   structs. The getters of `GpuPreferences` are functions that return its fields.
//! - `gpu_program_cache_size` is a `usize` in `gpu-config-s1`, where the C++ field
//!   is a `uint32_t`. `gpu_preferences_read` converts the `u32` from the data view,
//!   and the getter `gpu_program_cache_size` returns the `usize`.
//! - `DevicePerfInfo` is a `static Mutex<Option<..>>`. `GetLock()` is
//!   `lock_device_perf_info`, which reads a poisoned lock like `base::AutoLock`.
//! - `skia_limits`: the C++ functions read the global feature list and
//!   `base::SysInfo`. The Rust functions take a `&FeatureList` and the
//!   `SystemInfo` trait. Out-parameters are returned as tuples.
//! - `main_thread_scrolling_reason`: `base::EnumSet` and the
//!   `base::trace_event::TracedValue` are local types, `EnumSet` and
//!   `TracedValue`, with the calls that this slice makes. The three overloads of
//!   `AsText` and `AddToTracedValue` have the suffixes `_repaint`, `_hit_test`
//!   and `_other`. `AsText` does not build JSON: the names are joined with
//!   `", "`, which is what the C++ cut-out gives for these strings.
//! - `MainThreadScrollingReason` and `DebugColors` are uninhabited enums,
//!   because the C++ deletes their constructors.
//! - `touch_action_to_string` returns `None` for a value that is not one of the
//!   64 names after the two internal bits are removed. The C++ reaches
//!   `NOTREACHED()` there, which ends the process.
//! - `debug_colors`: the colours of `SkColors::kYellow`, `kRed`, `kGreen` and
//!   `kCyan` are written with their Skia values, `(1, 1, 0, 1)`, `(1, 0, 0, 1)`,
//!   `(0, 1, 0, 1)` and `(0, 1, 1, 1)`. The Skia headers are not in the source
//!   tree, so these four values are not compared with them.
//! - `skia_limits`: `SysInfo::AmountOfTotalPhysicalMemory().InMiB()` is the
//!   whole number of mebibytes of the byte count.

pub mod capabilities_mojom_traits;
pub mod debug_colors;
pub mod device_perf_info;
pub mod gpu_preferences_mojom_traits;
pub mod main_thread_scrolling_reason;
pub mod skia_limits;
pub mod touch_action;
