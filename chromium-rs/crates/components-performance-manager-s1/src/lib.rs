// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the files of Chromium that this slice covers:
//!
//! - `components/performance_manager/graph/node_inline_data.h`
//! - `components/performance_manager/graph/node_inline_data_impl.h`
//! - `components/performance_manager/decorators/process_priority_aggregator_data.{h,cc}`
//! - `components/performance_manager/public/graph/node_data_describer.h`, with
//!   `NodeDataDescriberDefaultImpl` from
//!   `components/performance_manager/graph/node_data_describer.cc`
//! - `components/performance_manager/public/resource_attribution/page_context.h`
//! - `components/performance_manager/public/resource_attribution/type_helpers.h`
//! - `components/guest_view/browser/guest_view_manager_delegate.{h,cc}`
//! - `components/guest_view/browser/slim_web_view/request_utils.{h,cc}`
//! - `components/guest_view/browser/slim_web_view/slim_web_view_constants.{h,cc}`
//! - `components/guest_view/common/guest_view_constants.{h,cc}`
//! - `components/regional_capabilities/enums.h`
//! - `components/regional_capabilities/regional_capabilities_metrics.{h,cc}`
//! - `components/supervised_user/core/browser/device_parental_controls.{h,cc}`
//! - `components/supervised_user/core/browser/fetcher_config.{h,cc}`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `GuestViewManagerDelegate` takes `guest_view::GuestViewBase` and
//!   `GuestViewManager` as empty traits, because those classes are not in this
//!   slice.
//!
//! ## Tests not ported
//!
//! None. All the tests of `node_inline_data_unittest.cc`,
//! `regional_capabilities_metrics_unittest.cc` and `fetcher_config_unittest.cc`
//! are ported.
//!
//! ## Differences from the C++
//!
//! - Histograms: the global `base::UmaHistogram*` functions record to a
//!   per-thread `chromium_base::metrics::Histograms`, returned by
//!   `regional_capabilities_metrics::histograms()`.
//! - `NodeInlineData`: the C++ list of permitted node types is not checked by
//!   the compiler. Each node holds a `NodeInlineDataStore`, which accepts any
//!   `NodeInlineData` type. The sparse and non-sparse storage differ only in
//!   memory layout, and the `SPARSE` constant keeps that choice.
//! - `NodeInlineData::create` takes the value to attach, not constructor
//!   arguments. The C++ tests that create a default-constructed value are
//!   ported with an empty value.
//! - `base::Process::Priority` is not in any crate, so
//!   `process_priority_aggregator_data::ProcessPriority` stands for it.
//! - `ProcessPriorityAggregatorData` always counts the lowest priority, and it
//!   is only read in debug builds, as the C++ does with `DCHECK_IS_ON()`.
//! - `FetcherConfig::service_path` and `AccessTokenConfig::mode` are
//!   `ServicePath` and `Option<Mode>`. Errors in `CHECK` are panics.
//! - `FetcherConfig` has no `PartialEq`: its `traffic_annotation` is a function
//!   pointer, and the C++ config has no equality either.
//! - The traffic annotation tags are ported in `fetcher_config::annotations`.
//!   The name of each annotation is hashed at compile time, as in C++.
//! - `PageContext` is generic over the web contents type `W` and the page node
//!   type `N`. `FromWebContents` takes the registry lookup as a closure.
//!   `ToString()` is `Display`.
//! - `type_helpers`: the variant helpers are written for a trait that each Rust
//!   enum implements. The C++ `const T` overloads are the same function.
//! - `OriginCheckParams` is generic over the URL pattern matcher type.
//! - `DeviceParentalControls` subscribers are a `CallbackList` that the
//!   implementor holds. `subscribe` and `notify_subscribers` need `Self: Sized`.
//! - `SearchEngineChoiceScreenConditions` has no `PrintTo`: it derives `Debug`.
//! - `NodeDataDescriberDefaultImpl` names the five node classes as type
//!   parameters, since the node classes are not in any crate. It returns an
//!   empty `Dict` for every node, as the C++ `.cc` does.

pub mod device_parental_controls;
pub mod fetcher_config;
pub mod guest_view_constants;
pub mod guest_view_manager_delegate;
pub mod node_data_describer;
pub mod node_inline_data;
pub mod node_inline_data_impl;
pub mod page_context;
pub mod process_priority_aggregator_data;
pub mod regional_capabilities_enums;
pub mod regional_capabilities_metrics;
pub mod request_utils;
pub mod slim_web_view_constants;
pub mod type_helpers;
