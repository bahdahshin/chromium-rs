// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the delivery and model execution configs of Chromium's optimization
//! guide.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/optimization_guide/core/delivery/model_provider_registry.h`
//!   and `.cc`: [`model_provider_registry`]
//! - `components/optimization_guide/core/model_execution/configs/manifest_builder.h`
//!   and `.cc`: [`manifest_builder`]
//! - `components/optimization_guide/core/model_execution/configs/substitution_builder.h`
//!   and `.cc`: [`substitution_builder`]
//! - `components/optimization_guide/core/model_execution/configs/string_substitution_builder.h`
//!   and `.cc`: [`string_substitution_builder`]
//! - `components/optimization_guide/core/model_execution/configs/summarize_solution_config.h`
//!   and `.cc`: [`summarize_solution_config`]
//! - `components/optimization_guide/core/model_execution/manifest_broker/manifest_monitor.h`
//!   and `.cc`: [`manifest_monitor`], except the parts below
//!
//! ## Not ported
//!
//! - `CreateLoadTaskRunner` and `ManifestMonitor::RaiseLoadPriority` in
//!   `manifest_monitor.cc`. They set the priority of a task runner, and the
//!   `chromium-base` task queue has no priorities. The monitor loads the
//!   manifest on the [`chromium_base::task::TaskQueue`] that it is given.
//! - `TRACE_EVENT` calls, which are for tracing only.
//! - The `BUILDFLAG(CHROME_FOR_TESTING)` branch of `CreateLoadTaskRunner`,
//!   for the reason above.
//!
//! ## Tests not ported
//!
//! The C++ test file `summarize_solution_config_unittest.cc` has one test,
//! `SummarizeSolutionConfigTest.AndroidUsesAICoreSettings`. It is ported as
//! `summarize_solution_config::tests::android_uses_ai_core_settings`. The
//! other C++ test files that use these classes, such as
//! `manifest_broker/manifest_broker_state_unittest.cc`, are not in this
//! slice.
//!
//! ## Differences from the C++
//!
//! - Global state is passed in. [`model_provider_registry::ModelProviderRegistry::new`]
//!   takes the histograms, which the C++ records to through the global UMA
//!   functions, and the task queue, which the C++ gets from
//!   `SingleThreadTaskRunner::GetCurrentDefault()`.
//!   [`manifest_monitor::ManifestMonitor::new`] takes the feature list, the
//!   Chrome version, the histograms and the load task queue.
//! - Pointers that the C++ holds without owning are handles here. The delegate
//!   of [`manifest_monitor::ManifestMonitor`] must be `'static`, because the
//!   callbacks that the monitor gives to the delegate and to the performance
//!   classifier hold the monitor weakly and must be `'static`.
//! - Observers are held as `Rc<RefCell<dyn OptimizationTargetModelObserver>>`.
//!   Observers are called with the registry's state not borrowed. An observer
//!   that calls back into the registry during its own notification panics,
//!   because its `RefCell` is still borrowed.
//! - Getters that return a pointer in C++ return a `Ref` guard here, such as
//!   [`model_provider_registry::ModelProviderRegistry::get_model`]. The
//!   registry is borrowed while the guard is alive.
//! - `CHECK` failures are `assert!`s with a `# Panics` note in the function.
//!   `DCHECK` is `debug_assert!`.
//! - The C++ overloads of `Add`, `Else`, `If` and `StringArg` are separate
//!   methods or traits, named for what they add.
//! - Where C++ leaves a proto field unset, the Rust field is `None`, or the
//!   empty default of a `String` field.
//! - `base::ToString(DeviceCategory)` is the `Display` of
//!   `components_optimization_guide_s4::manifest::DeviceCategory`. The UTF-8
//!   conversion of a path, `AsUTF8Unsafe`, is a lossy conversion here.

pub mod manifest_builder;
pub mod manifest_monitor;
pub mod model_provider_registry;
pub mod string_substitution_builder;
pub mod substitution_builder;
pub mod summarize_solution_config;
