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
//! - The two `.cc` files above are not in the slice file, so PORTED.tsv has no
//!   rows for their functions. Their functions are ported in the two modules,
//!   as the module documentation describes.
//! - `third_party/blink/public/platform/web_content_settings_client.h`
//! - `third_party/blink/public/platform/web_text_input_type.h`
//! - `third_party/blink/renderer/bindings/core/v8/serialization/serialization_tag.h`
//! - `third_party/blink/renderer/core/css/container_state.h`
//! - `third_party/blink/renderer/core/css/css_anchor_query_enums.h`
//! - `third_party/blink/renderer/core/css/invalidation/invalidation_flags.h` and `.cc`
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! - `page_state_serialization.cc`: every function is ported, except the Android
//!   ones: `EncodeResourceRequestBody`, `DecodeResourceRequestBody`,
//!   `DecodePageStateWithDeviceScaleFactorForTesting`, and the device scale factor
//!   that version 11 needs on Android. Those exist only in `#if BUILDFLAG(IS_ANDROID)`.
//! - `ExplodedFrameState::did_save_scroll_or_scale_state` is the presence of
//!   `view_state` in this crate. Its C++ default is `true`, and a default frame
//!   here has no view state. A frame without a view state decodes as not saved.
//!   In C++ such a frame keeps the default `true`, and its view fields are kept
//!   too, so the two differ for frames without a view state.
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
//! - `third_party/blink/common/unique_name/unique_name_helper_unittest.cc`: all
//!   its tests are ported. `Basic`, `Hashing`, `BasicGeneratedFramePath` and
//!   `GeneratedFramePathHashing` end with `VerifyPageStateForTargetUpdate`, which
//!   encodes a legacy version 24 page state and decodes it with the digest of the
//!   test. `UpdateName` is ported in full.
//! - `third_party/blink/common/user_agent/user_agent_metadata_unittest.cc`: all
//!   seven tests are ported. `MojoTraits` uses the mirror type and its conversions.
//! - `third_party/blink/common/page_state/page_state_serialization_unittest.cc`:
//!   43 tests are compiled, and `DumpExpectedPageStateForBackwardsCompat` is
//!   compiled only with `#if 0`. Ten of the 43 are ported in
//!   `page_state_serialization`, with the names in snake case: `InitiatorOriginAssign`,
//!   `BasicEmpty`, `BasicFrame`, `BasicFramePOST`, `BasicFrameSet`,
//!   `BasicFrameSetPOST`, `BadMessagesTest1`, `BadMessagesTest2`,
//!   `ScrollAnchorSelectorLengthLimited`, and `DeduplicateReferencedFiles`, which
//!   is `deduplicate_referenced_files` (version 26 and later) and
//!   `deduplicate_referenced_files_legacy` (version 25).
//!   The two fixtures `PopulatePageStateForBackwardsCompatTest` and
//!   `PopulateFrameStateForBackwardsCompatTest` are ported as
//!   `populate_page_state_for_backwards_compat` and
//!   `populate_frame_state_for_backwards_compat`.
//!   The other 33 are left out, for one reason: `LegacyEncodePageStateFrozen`
//!   and the 32 `BackwardsCompat_*` tests compare the encoding with the files
//!   `test_data/serialized_*.dat`, and those files are not in the source tree.
//!   No expected bytes are written in their place. The test
//!   `legacy_round_trip_of_the_version_25_state` checks the legacy layout of version
//!   25 by a round trip, without the bytes.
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
//!   crate sorts it and removes duplicates when it encodes a page state and when
//!   it decodes any version. Null entries sort first.
//! - `decode_page_state` has no digest argument. A version 11 to 25 encoding with
//!   a frame name of more than 80 bytes needs the digest to be rebuilt, so
//!   `decode_page_state` treats it as damaged (`None`).
//!   `decode_page_state_with_digest` takes the digest, and records the
//!   `SessionRestore.PageStateOldVersions` histogram. `decode_page_state` does not
//!   record it, because it has no histogram to write to.
//! - `decode_page_state` returns `None` for the URL-only form (`-1`), since C++
//!   `DecodePageState` returns false for it. `decode_page_state_for_testing` gives
//!   the state and the version. The URL is read with `url_parse_s1::gurl`, so it
//!   is canonicalised as in C++; bytes that are not UTF-8 are read with
//!   replacement characters before that.
//! - The empty input decodes to the empty state, as `DecodePageState` does.
//! - The legacy reader refuses a frame nested deeper than `MAX_DEPTH`. The C++
//!   reader has no limit, and would use the stack without one.
//! - The size of a count is checked with the size of the Rust type of its
//!   elements, where the C++ uses its own `sizeof`. The remaining-bytes check
//!   limits the count as well.
//! - `LegacyEncodePageStateForTesting` writes the same layout for every version,
//!   as the C++ writer does. Blob elements have no legacy form, and are not
//!   written.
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
//! - `PassInterface()` and `UpdateThisAndAllClones` clone the factories where the
//!   C++ moves them, because the base bundle of `third-party-blink-s3` has no
//!   pass-through. Each factory of the host gets one extra `Clone` call. See the
//!   module documentation of `tracked_child_url_loader_factory_bundle`.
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
