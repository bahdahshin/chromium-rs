// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of these C++ files. Each file pair has a module with the same base name.
//!
//! - `third_party/blink/public/mojom/authenticator_mojom_traits.h` and `.cc`
//!   (the traits are functions; the messages are encoded by `chromium-mojom`)
//! - `third_party/blink/public/common/metrics/document_update_reason.h`
//! - `third_party/blink/public/common/messaging/web_message_port.h` and
//!   `third_party/blink/common/messaging/web_message_port.cc` (module `web_message_port`)
//! - `third_party/blink/public/common/page/content_to_visible_time_request.h`
//!   and the traits of the request (module `content_to_visible_time_request`)
//! - `third_party/blink/public/common/performance/largest_contentful_paint_type.h`
//! - `third_party/blink/public/common/page_state/page_state.h` and
//!   `third_party/blink/common/page_state/page_state.cc` (module `page_state`)
//! - `third_party/blink/common/page_state/page_state_serialization.cc` (module
//!   `page_state_serialization`, for versions 26 and later)
//! - `third_party/blink/public/mojom/page_state/page_state.mojom` (module
//!   `page_state_mojom`: the types and the Mojo encoding of the message)
//! - `third_party/blink/public/common/scheduler/task_attribution_id.h`
//! - `third_party/blink/public/common/service_worker/service_worker_router_rule_mojom_traits.h`
//!   (module `service_worker_router_rule_mojom_traits`)
//! - `third_party/blink/public/common/switches.h`
//! - `third_party/blink/public/common/unique_name/unique_name_helper.h` and `.cc`
//!   (the `.cc` is not in this slice; its functions are in the same module)
//! - `third_party/blink/public/common/user_agent/user_agent_metadata.h` and `.cc`
//!   (the `.cc` is not in this slice; the Mojo traits are in `mojom_traits`)
//! - `third_party/blink/public/platform/child_url_loader_factory_bundle.h` and
//!   `third_party/blink/renderer/platform/loader/child_url_loader_factory_bundle.cc`
//!   (module `child_url_loader_factory_bundle`)
//! - `third_party/blink/public/platform/tracked_child_url_loader_factory_bundle.h` and
//!   `third_party/blink/renderer/platform/loader/tracked_child_url_loader_factory_bundle.cc`
//!   (module `tracked_child_url_loader_factory_bundle`)
//! - `third_party/blink/public/platform/web_content_settings_client.h`
//! - `third_party/blink/public/platform/web_text_input_type.h`
//! - `third_party/blink/renderer/bindings/core/v8/serialization/serialization_tag.h`
//! - `third_party/blink/renderer/core/css/container_state.h`
//! - `third_party/blink/renderer/core/css/css_anchor_query_enums.h`
//! - `third_party/blink/renderer/core/css/invalidation/invalidation_flags.h` and `.cc`
//!
//! ## State
//!
//! This crate has not been accepted, because some of its files and tests have
//! not been compared with the C++.
//!
//! ## Mojo encodings in this crate
//!
//! This crate has no Mojo wire codec for the mojom types that the C++ code
//! sends. Where a type has a mojom form, the crate has a mirror type and
//! conversion functions (`to_mojom` and `from_mojom`) that the round-trip
//! tests use. The one exception is `page_state_mojom`, which encodes the
//! `PageState` message itself, with the layout computed by the rules of
//! `mojo/public/tools/mojom/mojom/generate/pack.py`. That encoding is checked
//! only by its own round-trip and damage tests. No generated C++ output or
//! backwards-compatibility data file is in the source tree to compare it with.
//!
//! ## Not ported
//!
//! - `page_state_serialization.cc` for versions 11 to 25: the legacy pickle
//!   layouts, `LegacyEncodePageStateForTesting`, and the legacy frame reader with
//!   its unique name replacements. Decoding one of these versions returns `None`,
//!   as if the data were damaged. The legacy URL-only form (`-1`) is decoded, but
//!   the URL is kept as it is, without GURL canonicalization.
//! - `VerifyReferencedFilesInPageState` and the document-state parsing it uses
//!   (`RecursivelyAppendReferencedFiles`). Not ported.
//! - `ExplodedFrameState::did_save_scroll_or_scale_state`. It is not in the
//!   mojom, so it is not encoded, and this crate keeps no copy of it.
//! - The Android functions `EncodeResourceRequestBody`, `DecodeResourceRequestBody`
//!   and `DecodePageStateWithDeviceScaleFactorForTesting`.
//! - `kSuppressDebugUrlStackTraces` in `switches.h`, which is only for Windows.
//! - The `ScrollRestorationType` of `blink::mojom`, which is not in
//!   `chromium-mojom`. It is mirrored in `page_state_mojom` as a value with the
//!   same numbers.
//! - The service worker router rule types use `SafeUrlPattern<P>` from
//!   `third-party-blink-s1`, which is generic over the pattern type. Their
//!   `liburlpattern` parse is not used by the tests: the pattern `/test/*` is built
//!   from its literal parts, `"/test/"` and `"*"`, instead.
//!
//! ## Tests not ported
//!
//! - `third_party/blink/common/page/content_to_visible_time_request_unittest.cc`:
//!   all ten tests are ported. `MojoRoundTrip` and `MojoRoundTripWithoutBrowserDispatchTime`
//!   go through the in-crate mirror type and its conversions, not the wire codec.
//! - `third_party/blink/common/unique_name/unique_name_helper_unittest.cc`: the
//!   tests `Basic`, `Hashing`, `BasicGeneratedFramePath` and
//!   `GeneratedFramePathHashing` are ported without their last step,
//!   `VerifyPageStateForTargetUpdate`. That step encodes a legacy version 24 page
//!   state and decodes it again, which needs the legacy versions. `UpdateName`
//!   is ported in full.
//! - `third_party/blink/common/user_agent/user_agent_metadata_unittest.cc`: all
//!   seven tests are ported. `MojoTraits` uses the mirror type and its conversions.
//! - `third_party/blink/common/page_state/page_state_serialization_unittest.cc`:
//!   the tests `BasicEmpty`, `BasicFrame`, `BasicFramePOST`, `BasicFrameSet`,
//!   `BasicFrameSetPOST`, `InitiatorOriginAssign`, `BadMessagesTest1`,
//!   `BadMessagesTest2`, `ScrollAnchorSelectorLengthLimited` and the version 26
//!   part of `DeduplicateReferencedFiles` are ported in `page_state_serialization`.
//!   The `BackwardsCompat_*` and `LegacyEncodePageStateFrozen` tests need the files
//!   `test_data/serialized_*.dat`, which are not in the source tree, and the legacy
//!   layouts. The legacy part (versions below 26) of `DeduplicateReferencedFiles`
//!   needs the legacy layouts too. Not ported.
//! - `third_party/blink/common/service_worker/service_worker_router_rule_mojom_traits_unittest.cc`:
//!   its tests are ported with the round-trip of the mirror types. The rule
//!   `/test/*` is built from its literal parts, as noted above.
//! - `third_party/blink/common/messaging/web_message_port_unittest.cc`: the tests
//!   run on the in-crate connector and codec, not on a Mojo message pipe.
//! - `content/browser/webauth/authenticator_mojom_traits_unittest.cc`: its five
//!   tests are ported in `authenticator_mojom_traits`. They convert each value
//!   to the mojom type and read it back. They do not run the Mojo wire codec.
//! - `third_party/blink/common/messaging/task_attribution_id_mojom_traits_unittest.cc`
//!   (two tests): `ValidIdsRoundTrip` and `InvalidIdsRejected` are ported in
//!   `task_attribution_id_mojom_traits`, with the mirror struct and no wire codec.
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
//! - `UserAgentMetadata` keeps its text fields as `String`. The brand, platform
//!   and version fields are sent as Structured Headers `BareItem::String` values
//!   (in `net-http-s1`), and those values are text, so the type is UTF-8 by
//!   construction. For that reason `demarshal` returns `None` for a stored
//!   string that is not UTF-8, where the C++ accepts any bytes. The field types
//!   must stay `String`, since the header serialisation takes `&str`.
//! - `UserAgentOverride::user_agent_only` takes the feature list explicitly,
//!   since `base::FeatureList` is global in C++.
//! - Names in the unique name helper are `String`. Frame names are text here.
//! - `ExplodedPageState::referenced_files` is a `base::flat_set` in C++, so the
//!   crate sorts it and removes duplicates when it encodes and decodes a version 26
//!   or later page state. Null entries sort first.
//! - `PageState::write_into_trace` takes a `TracedDictionary` trait in place of the
//!   perfetto `TracedValue`.
//! - `PageState` holds the encoded bytes as `Vec<u8>`, where the C++ uses
//!   `std::string`. Paths in the referenced files are converted from UTF-16 with
//!   replacement characters (`from_utf16_lossy`), where `FilePath::FromUTF16Unsafe`
//!   keeps the units as they are.
//! - `PageState::RemovePasswordData`, `RemoveScrollOffset` and `RemoveReferrer`
//!   keep the C++ behaviour: the password and scroll changes apply to the top
//!   frame only, and the referrer change applies to every frame.
//! - The child and tracked bundles are built on `URLLoaderFactoryBundle` of
//!   `third-party-blink-s3`, with inherent methods in place of the virtual
//!   overrides. The fetch-later factory is a trait, since `chromium-mojom` has no
//!   `FetchLaterLoaderFactory`. Every bundle runs on one `TaskQueue`, and the
//!   C++ `SequencedTaskRunner` posts are posts to that queue. The details are in
//!   the module documentation of `child_url_loader_factory_bundle` and
//!   `tracked_child_url_loader_factory_bundle`.
//! - Where the C++ code uses a CHECK on its input, the crate returns `None`
//!   (`encode_page_state` on a null referenced file).

pub mod authenticator_mojom_traits;
pub mod child_url_loader_factory_bundle;
pub mod container_state;
pub mod content_to_visible_time_request;
pub mod css_anchor_query_enums;
pub mod document_update_reason;
pub mod invalidation_flags;
pub mod largest_contentful_paint_type;
pub mod page_state;
pub mod page_state_mojom;
pub mod page_state_serialization;
pub mod serialization_tag;
pub mod service_worker_router_rule_mojom_traits;
pub mod switches;
pub mod task_attribution_id;
pub mod task_attribution_id_mojom_traits;
pub mod tracked_child_url_loader_factory_bundle;
pub mod unique_name_helper;
pub mod user_agent_metadata;
pub mod web_content_settings_client;
pub mod web_message_port;
pub mod web_text_input_type;
