// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the optimization guide `core` files of the delivery, filter,
//! hint and model execution folders.
//!
//! C++ files covered:
//!
//! - `components/optimization_guide/core/delivery/model_enums.h` as
//!   [`model_enums`]
//! - `components/optimization_guide/core/delivery/model_util.h` and
//!   `model_util.cc` as [`model_util`]
//! - `components/optimization_guide/core/delivery/model_info.h` and
//!   `model_info.cc` as [`model_info`]
//! - `components/optimization_guide/core/delivery/optimization_target_model_observer.h`
//!   as [`optimization_target_model_observer`]
//! - `components/optimization_guide/core/delivery/prediction_model_download_observer.h`
//!   as [`prediction_model_download_observer`]
//! - `components/optimization_guide/core/feature_registry/enterprise_policy_registry.h`
//!   and `.cc` as [`enterprise_policy_registry`]
//! - `components/optimization_guide/core/filters/bloom_filter.h` and `.cc` as
//!   [`bloom_filter`]
//! - `components/optimization_guide/core/filters/optimization_filter.h` and
//!   `.cc` as [`optimization_filter`]
//! - `components/optimization_guide/core/filters/optimization_hints_component_observer.h`
//!   as [`optimization_hints_component_observer`]
//! - `components/optimization_guide/core/filters/optimization_hints_component_update_listener.h`
//!   and `.cc` as [`optimization_hints_component_update_listener`]
//! - `components/optimization_guide/core/hints/insertion_ordered_set.h` as
//!   [`insertion_ordered_set`]
//! - `components/optimization_guide/core/hints/memory_hint.h` and `.cc` as
//!   [`memory_hint`]
//! - `components/optimization_guide/core/hints/tab_url_provider.h` as
//!   [`tab_url_provider`]
//! - `components/optimization_guide/core/hints/top_host_provider.h` as
//!   [`top_host_provider`]
//! - `components/optimization_guide/core/model_execution/on_device_model_execution_proto_status.h`
//!   as [`on_device_model_execution_proto_status`]
//! - `components/optimization_guide/core/model_execution/on_device_features.h`
//!   and `.cc` as [`on_device_features`]
//! - `components/optimization_guide/core/model_execution/on_device_model_validator.h`
//!   and `.cc` as [`on_device_model_validator`]
//! - `components/optimization_guide/core/model_execution/multimodal_message.h`
//!   and `.cc` as [`multimodal_message`]
//!
//! ## Not ported
//!
//! - `components/optimization_guide/core/model_execution/on_device_model_execution_proto_descriptors.h`
//!   declares protobuf reflection functions, such as `GetProtoValue` and
//!   `SetProtoField`. Its `.cc` is not in the source tree, and chromium-proto
//!   has no reflection by field tag. So none of these functions is ported.
//! - `components/optimization_guide/core/filters/optimization_hints_component_update_listener.h`
//!   declares the `GetInstance` singleton. It is the thread-local `STATE`.
//!
//! ## Tests not ported
//!
//! - `on_device_model_execution_proto_descriptors_unittest.cc`: it tests the
//!   functions that the header above declares. Their implementation file is
//!   not in the source tree, so the tests have no C++ behaviour to check the
//!   port against.
//! - `filters/optimization_filter_unittest.cc`, test
//!   `TestMatchesHashedBloomFilter`: it needs a SHA-256 `Primitives`
//!   implementation, which is BoringSSL and is not in the tree.
//! - `filters/optimization_filter_unittest.cc`, test
//!   `TestMatchesRegexpInvalid`: the pattern `test[` does not compile. This
//!   port takes only compiled patterns, so the skip happens in the caller.
//!
//! The regular expression tests of `optimization_filter_unittest.cc` use a
//! literal-text stand-in for `re2::RE2`. Their patterns are literal text, so
//! a substring search gives the same result as `RE2::PartialMatch`.
//!
//! ## Differences from the C++
//!
//! - `multimodal_message_unittest.cc` is ported in `multimodal_message`. Its
//!   tests run on a stand-in for the `ExampleForTesting` messages, which
//!   implements [`multimodal_message::MultimodalProto`] with the field tags of
//!   `example_for_testing.proto`. The stand-in covers the fields the tests use:
//!   scalars, nested messages, a repeated message and the `Media` message. The
//!   generated `example_for_testing` module is not in `chromium-proto`. The
//!   `SetUp` that skips in official builds is not ported, so the tests always
//!   run. The test helper for `CreateBlackSkBitmap` sets only the size of the
//!   bitmap. The tests check the width only, as the C++ tests do.
//! - `MultimodalMessage` is generic over the protobuf type `M` and the audio
//!   type `A`. The C++ `google::protobuf::MessageLite` and the descriptor
//!   functions are the trait `MultimodalProto`. Images are
//!   `third_party_api::skia::Bitmap`. `ml::AudioBuffer` has no port in the
//!   tree, so its type is `A`.
//! - The C++ raw references (`raw_ref`, `raw_ptr`) are Rust references with
//!   lifetimes. A view borrows the message it reads or edits. A child view
//!   takes its parent by value, so it keeps the borrow of the parent's message.
//! - `MultimodalMessage::Clone()` is `clone_message`, and `Merge` takes
//!   `&self`. The default message has no protobuf message, as in C++ its
//!   pointer is null. `read`, `edit`, `get_type_name` and `build_proto_message`
//!   panic on it. `clone_message` and `merge` handle it as the C++ does.
//! - The C++ checks (`CHECK`, `CHECK_EQ`, `CHECK_GE`, `CHECK_GT`) are
//!   `assert!` or `panic!`, and the methods that they guard have `# Panics`
//!   notes. A `ProtoField` with no tags panics in the methods that read its
//!   last tag.
//! - `get_multimodal_type` returns `MultimodalType::None` for a message that
//!   has no overlay, since such a message has no media data.
//! - `RepeatedMultimodalMessageEditView::Add(initial)` is
//!   `add_with_initial_message`, and `Set` is `set_string`, `set_image` and
//!   `set_audio`, as Rust has no overloads.
//! - The `Size()` and `Get(n)` of the repeated views take `usize`, since a
//!   negative index is not valid.
//!
//! - `base::FilePath` is `std::path::PathBuf`. A path that holds a string is
//!   a `&str` or a `PathBuf`. `FilePathToString` converts a path that is not
//!   UTF-8 with replacement characters, while the C++ keeps its bytes.
//! - `FilePath::BaseName` is matched on bytes, as the C++ does, so a final `.`
//!   or `..` is a base name here too.
//! - The C++ `base::CheckedObserver` base class is not ported. Observer lists
//!   are the caller's, except the hints component listener, which keeps its
//!   own list of `Rc<RefCell<dyn ...>>` observers.
//! - `OnDeviceModelValidator` takes the session as the trait
//!   [`on_device_model_validator::ValidationSession`]. The caller binds it to
//!   the `Session` pipe, and calls the `on_*` methods for the events of the
//!   `StreamingResponder` pipe and for disconnects. Events after the result
//!   are ignored. The tests use a scripted fake of the pipes in place of the
//!   fake on-device service, which echoes its input as the C++ fake does.
//! - `GetModelCacheKeyHash` takes the CityHash64 function as an argument,
//!   because CityHash is a third-party library. The tests pass an FNV-1a
//!   stand-in, so they check the serialization and the hex form only.
//! - `MurmurHash3` is `murmur_hash3_x64_128`, written in `bloom_filter`. Its
//!   output sets the bits of a Bloom filter, so the result must not change.
//! - `re2::RE2` is the `CompiledRegex` trait of `components-policy-s3`. The
//!   caller compiles the patterns and leaves out the ones that do not compile,
//!   which `RE2::ok()` skips in C++.
//! - The `OptimizationFilter` takes the SHA-256 `Primitives` as an
//!   `Option`. Without it, a SHA-256 filter matches no host.
//! - `GetStringNameForOptimizationTarget` returns `"Unknown"` for a value that
//!   the enum does not name. The C++ reaches `NOTREACHED()` for it.
//! - `NOTREACHED()` for a relative additional file path in
//!   `ModelInfo::CreateFromProto` is not checked. The path is kept as it is.
//! - `FeatureList` and `FeatureParam` values are read from a `FeatureList`
//!   passed to each function. The C++ reads the global `FeatureList`.
//! - The `GetValue` test of `enterprise_policy_registry_unittest.cc` registers
//!   the default on the `PrefRegistry` directly, not through
//!   `RegisterProfilePrefs`, because `PrefRegistrySimple` keeps its registry
//!   private. Its user store is a copy of the in-memory store of
//!   `components-prefs-s2`, which is private to that crate. The `Register`
//!   test covers `RegisterProfilePrefs`.
//! - The thread-local singletons (`EnterprisePolicyRegistry::GetInstance` and
//!   the hints component listener) hold one state per thread.

pub mod bloom_filter;
pub mod enterprise_policy_registry;
pub mod insertion_ordered_set;
pub mod memory_hint;
pub mod model_enums;
pub mod model_info;
pub mod model_util;
pub mod multimodal_message;
pub mod on_device_features;
pub mod on_device_model_execution_proto_status;
pub mod on_device_model_validator;
pub mod optimization_filter;
pub mod optimization_hints_component_observer;
pub mod optimization_hints_component_update_listener;
pub mod optimization_target_model_observer;
pub mod prediction_model_download_observer;
pub mod tab_url_provider;
pub mod top_host_provider;
