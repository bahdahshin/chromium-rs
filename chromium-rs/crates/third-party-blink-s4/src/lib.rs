// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files. Each file pair has a module with the same base name.
//!
//! - `third_party/blink/public/mojom/authenticator_mojom_traits.h` and `.cc`
//!   (the traits are functions; the messages are encoded by `chromium-mojom`)
//! - `third_party/blink/public/common/metrics/document_update_reason.h`
//! - `third_party/blink/public/common/page/content_to_visible_time_request.h`
//! - `third_party/blink/public/common/performance/largest_contentful_paint_type.h`
//! - `third_party/blink/public/common/scheduler/task_attribution_id.h`
//! - `third_party/blink/public/common/switches.h`
//! - `third_party/blink/public/common/unique_name/unique_name_helper.h` and `.cc`
//!   (the `.cc` is not in this slice; its functions are in the same module)
//! - `third_party/blink/public/common/user_agent/user_agent_metadata.h` and `.cc`
//!   (the `.cc` is not in this slice)
//! - `third_party/blink/public/platform/web_content_settings_client.h`
//! - `third_party/blink/public/platform/web_text_input_type.h`
//! - `third_party/blink/renderer/bindings/core/v8/serialization/serialization_tag.h`
//! - `third_party/blink/renderer/core/css/container_state.h`
//! - `third_party/blink/renderer/core/css/css_anchor_query_enums.h`
//! - `third_party/blink/renderer/core/css/invalidation/invalidation_flags.h` and `.cc`
//!
//! ## State
//!
//! This crate has not been accepted, because the page state, the web message
//! port and the traits of the service worker router rules are not ported.
//!
//! ## Not ported
//!
//! - `third_party/blink/public/common/messaging/web_message_port.h`: only the
//!   state accessors are in the header. The class needs the Mojo connector and
//!   the message pipe, and its out-of-line functions are in
//!   `third_party/blink/common/messaging/web_message_port.cc`, which is in the
//!   source tree and not in this slice. Not ported yet.
//! - `third_party/blink/public/common/page_state/page_state.h`: its functions
//!   are in `third_party/blink/common/page_state/page_state.cc` and the
//!   encoding is in `page_state_serialization.cc`. Both are in the source tree
//!   and not in this slice. Not ported yet.
//! - `third_party/blink/public/common/service_worker/service_worker_router_rule_mojom_traits.h`:
//!   the ServiceWorkerRouter mojom types are not in `chromium-mojom`. Not ported yet.
//! - `third_party/blink/public/platform/child_url_loader_factory_bundle.h` and
//!   `tracked_child_url_loader_factory_bundle.h`: they need the pending
//!   URLLoaderFactory bundle and the network URLLoaderFactory remotes. Not
//!   ported yet.
//! - `kSuppressDebugUrlStackTraces` in `switches.h`, which is only for Windows.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/common/page/content_to_visible_time_request_unittest.cc`:
//!   `MojoRoundTrip` and `MojoRoundTripWithoutBrowserDispatchTime` are not
//!   ported. They go through `record_content_to_visible_time_request_mojom_traits.cc`,
//!   which is not in this slice, and `chromium-mojom` has no
//!   `RecordContentToVisibleTimeRequest` type. The other eight tests are ported
//!   with the same inputs and expected values.
//! - `third_party/blink/common/unique_name/unique_name_helper_unittest.cc`: the
//!   tests `Basic`, `Hashing`, `BasicGeneratedFramePath` and
//!   `GeneratedFramePathHashing` are ported without their last step, which
//!   round-trips the names through PageState (`VerifyPageStateForTargetUpdate`).
//!   That step needs `page_state_serialization`, which is not ported yet.
//!   `UpdateName` is ported in full.
//! - `third_party/blink/common/user_agent/user_agent_metadata_unittest.cc`: the
//!   test `MojoTraits` is not ported. It goes through `user_agent_mojom_traits.h`,
//!   which is not in this slice, and the Mojo codec. The other six are ported.
//! - `third_party/blink/common/page_state/page_state_serialization_unittest.cc`
//!   and `third_party/blink/common/service_worker/service_worker_router_rule_mojom_traits_unittest.cc`
//!   are not ported, since their classes are not ported.
//! - `content/browser/webauth/authenticator_mojom_traits_unittest.cc`: its five
//!   tests are ported in `authenticator_mojom_traits`. They convert each value
//!   to the mojom type and read it back. They do not run the Mojo wire codec,
//!   which is not part of this crate.
//!
//! - `third_party/blink/common/messaging/web_message_port_unittest.cc` (two
//!   tests): not ported, since `web_message_port.h` is not ported.
//! - `third_party/blink/common/messaging/task_attribution_id_mojom_traits_unittest.cc`
//!   (two tests): they test `task_attribution_id_mojom_traits.h`, which is not
//!   in this slice.
//!
//! The other files of the slice have no unit tests in the source tree.
//!

//! ## Differences from the C++
//!
//! - `LargestContentfulPaintType` and the flag sets are newtypes over `u32`,
//!   since a C++ enum class used as flags can hold any combination of bits.
//! - The constants of `switches.h` take their values from `switches.cc`.
//! - `RecordContentToVisibleTimeRequest` keeps the order of the events when it
//!   extracts them. The C++ `std::partition` does not keep the order.
//! - The unique name helper takes the digest (SHA-256) and the random source as
//!   parameters, and `generate_name_for_new_child_frame` needs no global state.
//!   The flag for stable names for tests is per thread.
//! - `UserAgentMetadata::demarshal` returns `None` for a stored string that is
//!   not UTF-8. The C++ accepts any bytes.
//! - `UserAgentOverride::user_agent_only` takes the feature list explicitly,
//!   since `base::FeatureList` is global in C++.
//! - Names in the unique name helper are `String`. Frame names are text here.

pub mod authenticator_mojom_traits;
pub mod container_state;
pub mod content_to_visible_time_request;
pub mod css_anchor_query_enums;
pub mod document_update_reason;
pub mod invalidation_flags;
pub mod largest_contentful_paint_type;
pub mod serialization_tag;
pub mod switches;
pub mod task_attribution_id;
pub mod unique_name_helper;
pub mod user_agent_metadata;
pub mod web_content_settings_client;
pub mod web_text_input_type;
