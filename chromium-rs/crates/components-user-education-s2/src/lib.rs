// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of slice `components-user-education-s2`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/ukm/bitset.h` and `bitset.cc`: module `ukm_bitset`.
//! - `components/one_time_tokens/core/common/one_time_token_features.h` and
//!   `.cc`: module `one_time_token_features`. The default state is the Linux
//!   and ChromeOS one (enabled).
//! - `components/user_education/common/user_education_metadata.h` and `.cc`:
//!   module `user_education_metadata`. `FeatureSet` keeps one entry per feature
//!   name instead of a flat set of pointers.
//! - `components/user_education/common/help_bubble/help_bubble.h` and `.cc`:
//!   module `help_bubble`. `HelpBubble` is a trait, and its base-class state is
//!   `HelpBubbleBase`.
//! - `components/user_education/common/help_bubble/custom_help_bubble.h` and
//!   `.cc`: module `custom_help_bubble`.
//! - `components/user_education/webui/whats_new_storage_service.h`: module
//!   `whats_new_storage_service`, a trait.
//! - `components/user_education/webui/whats_new_registry.h` and `.cc`: module
//!   `whats_new_registry`.
//! - `components/one_time_tokens/core/browser/one_time_token_backend_notification.h`
//!   and `.cc`: module `one_time_token_backend_notification`.
//! - `components/one_time_tokens/core/browser/one_time_token_log_sink.h` and
//!   `.cc`: module `one_time_token_log_sink`.
//! - `components/notebooks/internal/notebooks_traffic_annotations.h` and `.cc`:
//!   module `notebooks_traffic_annotations`. The annotation texts are kept as
//!   data.
//! - `components/history_clusters/core/cluster_metrics_utils.h` and `.cc`:
//!   module `cluster_metrics_utils`.
//! - `components/history_clusters/core/history_clusters_types.h` and `.cc`:
//!   module `history_clusters_types`.
//! - `components/contextual_tasks/public/contextual_task.h` and `.cc`: module
//!   `contextual_task`.
//! - `components/ukm/app_source_url_recorder.h` and `.cc`: module
//!   `app_source_url_recorder`.
//! - `components/feedback/redaction_tool/url_canon_internal.h` and `.cc`:
//!   module `redaction_url_canon_internal`. The character table is the C++
//!   table, written out from the `.cc` file.
//!
//! Two modules are not C++ files of this slice. `browser_command` holds the
//! `browser_command.mojom.Command` enum, which no crate has. `once_callback_list`
//! holds `base::OnceCallbackList` and `base::CallbackListSubscription`, which
//! `chromium-base` does not have for one-time callbacks.
//!
//! ## Not ported
//!
//! Nothing in the files above is left out. Only C++ features that have no
//! meaning in Rust are not written: `friend` declarations, and the `ui::SafeCastable`
//! base class of `HelpBubble`. A bubble that needs casts implements
//! `SafeCastable` itself.
//!
//! ## Tests not ported
//!
//! None. All C++ unit tests of the files above are ported:
//!
//! - `components/user_education/webui/whats_new_registry_unittest.cc`: 14 tests,
//!   in `whats_new_registry`.
//! - `components/user_education/webui/whats_new_registry_feature_param_unittest.cc`:
//!   5 tests, in `whats_new_registry`.
//! - `components/contextual_tasks/public/contextual_task_unittest.cc`: 9 tests,
//!   in `contextual_task`.
//! - `components/ukm/app_source_url_recorder_test.cc`: 2 tests, in
//!   `app_source_url_recorder`. They use a recorder that records the URLs, in
//!   place of `ukm::TestAutoSetUkmRecorder`.
//!
//! The C++ files `help_bubble`, `custom_help_bubble`, the notebooks, token and
//! history files have no unit test of their own.
//!
//! ## Differences from the C++
//!
//! - The C++ global `base::FeatureList` is a parameter. Methods that check a
//!   feature take `&FeatureList`.
//! - `WhatsNewRegistry`: the methods that change stored data take `&mut self`,
//!   because the registry owns its storage service. Stored entries that are
//!   not strings are skipped.
//! - `HelpBubble`: closing callbacks receive `&dyn HelpBubble` and the reason.
//!   `get_weak_ptr` returns a pointer that reports whether the bubble still
//!   exists. The bubble's owner holds the bubble itself. Dropping a
//!   `ScopedNotifyOnClosed` that holds callbacks runs them; so does assigning
//!   over it, which the C++ move assignment does not.
//! - `CustomHelpBubble` holds a `Weak` of an `Rc<CustomHelpBubbleUi>`.
//! - `OneTimeTokenBackendNotification::new` takes a `Clock` for the current
//!   time, since `chromium-base` has no system clock.
//! - `ScopedFilterClusterMetricsRecorder` records into a `Histograms` that the
//!   caller passes in, not into global UMA.
//! - `LOG_OTT` is the macro `log_ott!`. `Voidify` is not needed in Rust.
//! - `AppSourceUrlRecorder`: the recorder of the thread is
//!   `services_network_s8::metrics::public::cpp::ukm_recorder::get()`, which
//!   returns `None` when no recorder is set. `DLOG(FATAL)` is a `debug_assert!`.
//! - `ContextualTask`: the field `type` is `thread_type`. The two `UrlResource`
//!   constructors are `UrlResource::new` and `UrlResource::with_url_id`.
//! - `QueryClustersFilterParams` and the other structs have a `Default` that
//!   gives the C++ default values.
//! - The redaction tool `_itoa_s` and `_strtoui64` are `itoa_s` and `strtoui64`.
//!   `strtoui64` returns the value and the number of bytes used, instead of
//!   `endptr`.
//! - `BrowserCommand` omits the values that the `.mojom` file marks as
//!   deprecated (15, 18 and 20).

pub mod app_source_url_recorder;
pub mod browser_command;
pub mod cluster_metrics_utils;
pub mod contextual_task;
pub mod custom_help_bubble;
pub mod help_bubble;
pub mod history_clusters_types;
pub mod notebooks_traffic_annotations;
pub mod once_callback_list;
pub mod one_time_token_backend_notification;
pub mod one_time_token_features;
pub mod one_time_token_log_sink;
pub mod redaction_url_canon_internal;
pub mod ukm_bitset;
pub mod user_education_metadata;
pub mod whats_new_registry;
pub mod whats_new_storage_service;
